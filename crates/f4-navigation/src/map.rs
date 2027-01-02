//! What is known of all meshes, also of those that are not loaded, and how they belong together.

mod route;

use std::collections::{HashMap, HashSet, VecDeque};

use f4_forms::{
    Link,
    form::FormId,
    navigation::{MeshInfo, Navigation, NavigationMap},
    navmesh::Place,
};
use glam::Vec3;

pub use self::route::{MapRoute, MapSearch};
use crate::{
    border,
    locate::Reach,
    meshes::{MeshKey, Meshes},
    surroundings::Presence,
};

/// A cell, in a form that can be looked up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CellKey {
    Outside { world: FormId, x: i16, y: i16 },
    Inside(FormId),
}

impl CellKey {
    /// A mesh that belongs to an object is in no cell.
    fn of(place: Place) -> Option<Self> {
        match place {
            Place::World { world, x, y } => Some(Self::Outside { world: world.id, x, y }),
            Place::Cell(cell) => Some(Self::Inside(cell?.id)),
        }
    }
}

/// Whether one can get from one place to the other without a door: in the same world, or in the same cell inside.
pub(crate) fn is_same_space(first: Place, second: Place) -> bool {
    match (first, second) {
        (Place::World { world: first, .. }, Place::World { world: second, .. }) => first == second,
        (Place::Cell(first), Place::Cell(second)) => first == second,
        (Place::World { .. }, Place::Cell(_)) | (Place::Cell(_), Place::World { .. }) => false,
    }
}

/// The width of a cell outside.
pub(crate) const CELL_WIDTH: f32 = 4096.0;

/// The place around a position that is in the same space as another place.
pub(crate) fn place_around(position: Vec3, space: Place) -> Place {
    match space {
        Place::World { world, .. } => {
            let [x, y] = [position.x, position.y].map(|side| (side / CELL_WIDTH).floor() as i16);
            Place::World { world, x, y }
        }
        Place::Cell(_) => space,
    }
}

/// The mesh that somebody is on, and maybe the triangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    /// The mesh. It does not have to be loaded.
    pub mesh: Link<Navigation>,
    /// The place of the triangle, if the mesh is loaded and they stand on one of its triangles.
    pub triangle: Option<u16>,
}

/// The map of all meshes, as the plugins have it.
#[derive(Clone, Debug, Default)]
pub struct Map {
    meshes: HashMap<Link<Navigation>, MeshInfo>,
    by_cell: HashMap<CellKey, Vec<Link<Navigation>>>,
    roads: Roads,
}

/// Ways between meshes with roads, which somebody has worked out before.
#[derive(Clone, Debug, Default)]
struct Roads {
    /// The number of each mesh at which they begin and end.
    ends: HashMap<Link<Navigation>, usize>,
    /// How many numbers there are.
    count: usize,
    /// The ways from the first one to all others, then those from the second one, and so on.
    ways: Vec<Vec<Link<Navigation>>>,
}

impl Roads {
    fn new(ends: impl IntoIterator<Item = (Link<Navigation>, u32)>, ways: Vec<Vec<Link<Navigation>>>) -> Self {
        let ends = ends.into_iter().map(|(mesh, number)| (mesh, number as usize)).collect();
        Self { ends, count: ways.len().isqrt(), ways }
    }

    fn way(&self, from: Link<Navigation>, to: Link<Navigation>) -> Option<&[Link<Navigation>]> {
        let [from, to] = [self.ends.get(&from)?, self.ends.get(&to)?];
        let place = from.checked_mul(self.count)?.checked_add(*to)?;
        self.ways.get(place).map(Vec::as_slice).filter(|way| !way.is_empty())
    }
}

/// A flag of meshes at which ways along roads begin and end.
const IS_ROAD_END: u8 = 1 << 6;

impl Map {
    /// Takes what the plugins say. Meshes that are nowhere, or that nothing leads to or from, are left out.
    ///
    /// The meshes of a cell are in the order of their numbers. In the original it depends on a hash table, and decides
    /// only between two meshes that somebody is on at once.
    pub fn new(map: NavigationMap) -> Self {
        let NavigationMap { mut meshes, paths, path_places, .. } = map;
        meshes.retain(|_, info| is_usable(info));
        let mut by_cell: HashMap<_, Vec<_>> = HashMap::new();
        for (&mesh, info) in &meshes {
            if let Some(cell) = info.place.and_then(CellKey::of) {
                by_cell.entry(cell).or_default().push(mesh);
            }
        }
        Self { meshes: meshes.into_iter().collect(), by_cell, roads: Roads::new(path_places, paths) }
    }

    /// What is known about a mesh.
    pub fn info(&self, mesh: Link<Navigation>) -> Option<&MeshInfo> {
        self.meshes.get(&mesh)
    }

    /// The meshes in a cell.
    pub fn meshes_in(&self, place: Place) -> &[Link<Navigation>] {
        CellKey::of(place).and_then(|cell| self.by_cell.get(&cell)).map_or(&[], Vec::as_slice)
    }

    /// The meshes around a mesh that are known, and whether each is beside a [preferred](crate::Surface::PREFERRED)
    /// part of it, such as a road.
    fn neighbors(&self, info: &MeshInfo) -> impl Iterator<Item = (Link<Navigation>, &MeshInfo, bool)> {
        let ordinary = info.neighbors.iter().map(|mesh| (mesh, false));
        let preferred = info.preferred_neighbors.iter().map(|mesh| (mesh, true));
        ordinary.chain(preferred).filter_map(|(mesh, is_preferred)| {
            let mesh = (*mesh)?;
            Some((mesh, self.info(mesh)?, is_preferred))
        })
    }

    /// The mesh that somebody in a cell is on.
    ///
    /// In a cell that is there, this is the one with the closest triangle below them, or else
    /// the closest one. Otherwise, the rough shapes of the meshes have to do.
    pub fn stand(
        &self,
        meshes: &Meshes,
        position: Vec3,
        place: Place,
        presence: Presence,
        reach: &Reach,
    ) -> Option<Stand> {
        let candidates = self.meshes_in(place);
        let below = |mesh| Some(meshes.triangle_below(meshes.key(mesh)?, position, reach)?.0.triangle());
        if let &[only] = candidates {
            return Some(Stand { mesh: only, triangle: below(only) });
        }
        if presence != Presence::Away {
            let loaded: Vec<_> = candidates.iter().filter_map(|&mesh| meshes.key(mesh)).collect();
            let on_triangle = meshes.triangle_below_any(&loaded, position, reach).map(|at| (at, Some(at.triangle())));
            let closest = || meshes.closest_place(&loaded, position, reach).map(|place| (place.at, None));
            let (at, triangle) = on_triangle.or_else(closest)?;
            return Some(Stand { mesh: Link::new(meshes.id(at.mesh())), triangle });
        }
        if let Some(mesh) = candidates.iter().copied().find(|&mesh| self.is_within(mesh, position)) {
            return Some(Stand { mesh, triangle: below(mesh) });
        }
        let mesh = self.closest_border(candidates, position).or_else(|| {
            // Nothing is known of where these are, but one can get to others from them.
            candidates.iter().copied().rfind(|&mesh| {
                self.info(mesh).is_some_and(|info| info.border.is_none() && info.flags & Self::IS_LEFT_OUT == 0)
            })
        })?;
        Some(Stand { mesh, triangle: None })
    }

    /// A flag of meshes that are not taken into account. What sets it is not known yet.
    const IS_LEFT_OUT: u8 = 1 << 7;

    fn is_within(&self, mesh: Link<Navigation>, position: Vec3) -> bool {
        let border = self.info(mesh).and_then(|info| info.border.as_ref());
        border.is_some_and(|border| border::contains(border, position))
    }

    /// The mesh whose rough shape is closest, if it is not too far away.
    fn closest_border(&self, candidates: &[Link<Navigation>], position: Vec3) -> Option<Link<Navigation>> {
        const FARTHEST: f32 = 128.0;
        let (mut closest, mut least) = (None, FARTHEST * FARTHEST);
        for &mesh in candidates {
            let Some(border) = self.info(mesh).and_then(|info| info.border.as_ref()) else { continue };
            let distance = border::distance_squared(border, position);
            if distance < least {
                (closest, least) = (Some(mesh), distance);
            }
        }
        closest
    }

    /// The mesh around a position, by the rough shapes of the meshes only.
    ///
    /// If that does not say it, it is the first mesh of the cell, provided that one can get from there to all others.
    pub fn mesh_around(&self, position: Vec3, place: Place) -> Option<Link<Navigation>> {
        let all = self.meshes_in(place);
        if let &[only] = all {
            return Some(only);
        }
        // Where several shapes overlap, it matters in which order they are tried: after the first one, the original
        // goes on with the last.
        let mut left = all.to_vec();
        let mut number = 0;
        while let Some(&mesh) = left.get(number) {
            match self.info(mesh).and_then(|info| info.border.as_ref()) {
                None => number += 1,
                Some(border) if border::contains(border, position) => return Some(mesh),
                Some(_) => {
                    left.swap_remove(number);
                }
            }
        }
        match left[..] {
            [only] => Some(only),
            _ => all.first().copied().filter(|&first| self.leads_to_all(first, all)),
        }
    }

    /// Whether one can get from the first mesh to all others without leaving them.
    fn leads_to_all(&self, first: Link<Navigation>, all: &[Link<Navigation>]) -> bool {
        let mut seen = HashSet::from([first]);
        let mut waiting = vec![first];
        while let Some(info) = waiting.pop().map(|mesh| self.info(mesh)) {
            let neighbors = info.into_iter().flat_map(|info| self.neighbors(info));
            waiting.extend(neighbors.map(|(mesh, ..)| mesh).filter(|mesh| all.contains(mesh) && seen.insert(*mesh)));
        }
        seen.len() == all.len()
    }

    /// The loaded meshes that come close to a position: those of the cells around it, and their neighbors.
    pub(crate) fn meshes_near(&self, meshes: &Meshes, position: Vec3, place: Place, distance: f32) -> Vec<MeshKey> {
        let [min, max] = [position - distance, position + distance];
        let overlap = |axis: usize, from: f32, to: f32| to > min[axis] && from < max[axis];
        let places = match place {
            Place::Cell(_) => vec![place],
            Place::World { world, x, y } => {
                let cells = (-1..=1).flat_map(|east| (-1..=1).map(move |north| (east, north)));
                let cells = cells.map(|(east, north)| [x.wrapping_add(east), y.wrapping_add(north)]);
                let corner = |place: i16| f32::from(place) * CELL_WIDTH;
                let is_near = |place: &[i16; 2]| {
                    (0..2).all(|axis| overlap(axis, corner(place[axis]), corner(place[axis]) + CELL_WIDTH))
                };
                cells.filter(is_near).map(|[x, y]| Place::World { world, x, y }).collect()
            }
        };
        let in_cells = places.into_iter().flat_map(|place| self.meshes_in(place));
        let mut found: Vec<_> = in_cells.filter_map(|&mesh| Some((meshes.key(mesh)?, mesh))).collect();
        let mut number = 0;
        while let Some(&(_, mesh)) = found.get(number) {
            number += 1;
            let Some(info) = self.info(mesh) else { continue };
            for (mesh, info, _) in self.neighbors(info) {
                let Some(key) = meshes.key(mesh).filter(|&key| found.iter().all(|&(other, _)| other != key)) else {
                    continue;
                };
                let grid = &meshes.mesh(key).grid;
                let is_near = (0..2).all(|axis| overlap(axis, grid.min[axis], grid.max[axis]));
                if is_near && info.place.is_some_and(|other| is_same_space(other, place)) {
                    found.push((key, mesh));
                }
            }
        }
        found.into_iter().map(|(key, _)| key).collect()
    }

    /// The meshes that one gets to from a mesh along roads, up to some distance from a position. It comes first itself.
    pub fn along_roads(&self, start: Link<Navigation>, center: Vec3, distance: f32) -> Vec<Link<Navigation>> {
        let mut found = vec![start];
        let Some(first) = self.info(start) else { return found };
        // The original asks the first mesh, and not the one that it is at, from which number on neighbors are
        // preferred ones.
        let ordinary = first.neighbors.len();
        let mut waiting = VecDeque::from([first]);
        while let Some(info) = waiting.pop_front() {
            let neighbors = info.neighbors.iter().chain(&info.preferred_neighbors).skip(ordinary);
            for (mesh, info) in neighbors.filter_map(|mesh| Some(((*mesh)?, self.info((*mesh)?)?))) {
                let way = Vec3::from_array(info.position) - center;
                if way.length_squared() <= distance * distance && !found.contains(&mesh) {
                    found.push(mesh);
                    waiting.push_back(info);
                }
            }
        }
        found
    }
}

fn has_connections(info: &MeshInfo) -> bool {
    !(info.neighbors.is_empty() && info.preferred_neighbors.is_empty() && info.doors.is_empty())
}

fn is_usable(info: &MeshInfo) -> bool {
    /// No mesh is as high or as low as this. Some are made up, and get such a height.
    const FARTHEST: f32 = 1e14;
    info.position[2].abs() <= FARTHEST && info.place.and_then(CellKey::of).is_some() && has_connections(info)
}

#[cfg(test)]
mod tests {
    use f4_forms::navigation::Border;

    use super::*;
    use crate::{
        test_floor::Floor,
        test_world::{info, inside, map, mesh, outside},
    };

    #[test]
    fn rough_shapes_say_who_stands_where_far_away() {
        // Each is a triangle that fills half of a square with sides of 250.
        let with_border = |number, x: f32, neighbor| {
            let (mesh, mut info) = info(number, outside(), x, &[neighbor]);
            let corners = [[x, 0.0, 0.0], [x + 250.0, 250.0, 1.0]];
            let vertices = vec![[0, 0, 0], [250, 0, 0], [250, 250, 0]];
            info.border = Some(Border { corners, triangles: vec![[0, 1, 2]], vertices });
            (mesh, info)
        };
        let map = map([with_border(0x800, 0.0, 0x801), with_border(0x801, 1000.0, 0x800)]);
        let stand = |x, y| {
            let position = Vec3::new(x, y, 0.0);
            let stand = map.stand(&Meshes::default(), position, outside(), Presence::Away, &Reach::USUAL);
            stand.map(|stand| (stand.mesh, stand.triangle))
        };
        assert_eq!(stand(200.0, 50.0), Some((mesh(0x800), None)));
        assert_eq!(stand(1200.0, 50.0), Some((mesh(0x801), None)));
        // A hundred beside the second one, and too far from both.
        assert_eq!(stand(1350.0, 50.0), Some((mesh(0x801), None)));
        assert_eq!(stand(625.0, 50.0), None);
    }

    #[test]
    fn without_any_shape_it_is_the_last_mesh_that_counts() {
        let first = info(0x800, outside(), 0.0, &[0x801]);
        let mut second = info(0x801, outside(), 0.0, &[0x800]);
        let stand = |map: &Map| {
            let stand = map.stand(&Meshes::default(), Vec3::ZERO, outside(), Presence::Away, &Reach::USUAL);
            stand.map(|stand| stand.mesh)
        };
        assert_eq!(stand(&map([first.clone(), second.clone()])), Some(mesh(0x801)));
        second.1.flags |= Map::IS_LEFT_OUT;
        assert_eq!(stand(&map([first, second])), Some(mesh(0x800)));
    }

    #[test]
    fn meshes_near_a_border_of_cells_are_found_on_both_sides() {
        // One floor in each of two cells, which meet at y = 0.
        let Place::World { world, .. } = outside() else { panic!("a world") };
        let south = Place::World { world, x: 0, y: -1 };
        let mut meshes = Meshes::default();
        let keys = [0x800, 0x801].map(|number| Floor::new(1, 1).add(&mut meshes, number));
        let map = map([info(0x800, outside(), 0.0, &[0x900]), info(0x801, south, 0.0, &[0x900])]);
        let near = |y| map.meshes_near(&meshes, Vec3::new(50.0, y, 0.0), outside(), 20.0);
        assert_eq!((near(10.0).len(), near(50.0)), (2, vec![keys[0]]));
    }

    #[test]
    fn worlds_are_one_space_and_cells_are_not() {
        let other = Place::World { world: Link::new(FormId(0x3c)), x: 7, y: -3 };
        assert!(is_same_space(outside(), other) && is_same_space(inside(), inside()));
        assert!(!is_same_space(outside(), inside()) && !is_same_space(inside(), Place::Cell(None)));
        let position = Vec3::new(4096.0 * 7.5, -4096.0 * 2.5, 0.0);
        assert_eq!((place_around(position, outside()), place_around(position, inside())), (other, inside()));
    }

    #[test]
    fn meshes_that_lead_nowhere_are_left_out() {
        let map = map([
            info(0x800, outside(), 0.0, &[0x801]),
            info(0x801, outside(), 0.0, &[0x800]),
            info(0x802, outside(), 0.0, &[]),
        ]);
        assert_eq!(map.meshes_in(outside()), [mesh(0x800), mesh(0x801)]);
        assert!(map.info(mesh(0x802)).is_none() && map.meshes_in(inside()).is_empty());
    }
}
