//! Where a stretch over meshes begins and ends.

use f4_forms::{Link, navigation::Navigation};
use glam::{Vec3, Vec3Swizzles};

use super::{Gap, Job, PathBuilder, Stop};
use crate::{
    Location, MeshKey, Reach, TriangleAt,
    meshes::{EdgeAt, NO_TRIANGLE, center, is_deleted, surface},
    plane,
};

/// Whether an edge is where the walker comes onto the meshes, or where it leaves them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Passing {
    In,
    Out,
}

/// How far above somebody an edge can be that they step onto.
const STEP_UP: f32 = 64.0;
/// How far below somebody an edge can be that they step onto.
const STEP_DOWN: f32 = 180.0;

impl Job<'_> {
    /// The place on a mesh where a stretch begins.
    pub(super) fn first_place(&mut self, number: usize) -> Result<Location, Gap> {
        let builder = self.builder;
        // Only from a stop beside the meshes one comes over an edge, and not from the mesh before.
        if let Some(before) = number.checked_sub(1).map(|before| self.path.stops[before])
            && before.is_exact
            && let Some(place) = self.passage(self.path.stops[number], before, Passing::In)
        {
            return Ok(place);
        }
        let stop = &mut self.path.stops[number];
        if !stop.is_exact {
            self.complain("Could not find a valid start triangle for the search");
            return Err(Gap::NoWay);
        }
        if !builder.find_mesh(stop, &builder.reach()) {
            return Err(Gap::NoWay);
        }
        let on_mesh = builder.place_of(stop).filter(|place| builder.can_be_at(place.at));
        if on_mesh.is_none() {
            self.warn("Start node isn't on the navmesh");
        }
        let stop = &mut self.path.stops[number];
        // The original would now look for a way over the ground to the closest edge. That needs the world around it.
        on_mesh.or_else(|| builder.place_further_down(stop)).ok_or(Gap::NoWay)
    }

    /// The place on a mesh where a stretch ends.
    pub(super) fn last_place(&mut self, number: usize, is_incomplete: bool) -> Result<Location, Gap> {
        let builder = self.builder;
        let is_last_loaded = self.path.loaded.as_ref().is_some_and(|loaded| number >= *loaded.end());
        if let Some(&next) = self.path.stops.get(number + 1) {
            let stop = self.path.stops[number];
            let leaves = if is_last_loaded { stop.door.is_none() } else { next.is_exact };
            if leaves && let Some(place) = self.passage(stop, next, Passing::Out) {
                let stop = &mut self.path.stops[number];
                (stop.position, stop.triangle, stop.is_exact) = (place.position, Some(place.at.triangle()), false);
                return Ok(place);
            }
        }
        let stop = &mut self.path.stops[number];
        if !(stop.is_exact || is_incomplete) {
            self.complain("Could not find a valid goal triangle for the search");
            return Err(Gap::NoWay);
        }
        if !builder.find_mesh(stop, &builder.reach()) {
            return Err(Gap::NoWay);
        }
        let on_mesh = builder.place_of(stop);
        if on_mesh.is_none() {
            self.warn("Goal location is not on the navmesh");
        }
        let stop = &mut self.path.stops[number];
        let place = on_mesh.or_else(|| builder.place_further_down(stop));
        place.or_else(|| builder.closest_edge(stop)).ok_or(Gap::NoWay)
    }

    /// The place on the mesh of a stop where the way from or to another stop passes its border.
    fn passage(&mut self, stop: Stop, other: Stop, passing: Passing) -> Option<Location> {
        let builder = self.builder;
        let is_loaded = stop.mesh.is_some_and(|mesh| builder.meshes.key(mesh).is_some());
        let looks_for_portals = !stop.is_exact && is_loaded;
        if looks_for_portals && passing == Passing::Out {
            self.say_portals(&stop, &other);
        }
        let place = builder.passage(&stop, &other, passing);
        if looks_for_portals && place.is_some() {
            self.say("Found valid portal");
        }
        place
    }
}

impl PathBuilder<'_> {
    fn place_of(&self, stop: &Stop) -> Option<Location> {
        Some(Location { at: self.triangle_of(stop)?, position: stop.position })
    }

    fn can_be_at(&self, at: TriangleAt) -> bool {
        self.walker.moves.can_be_on(self.meshes.surface(at))
    }

    /// The triangle below a stop that the walker can stand on, even if it is further down than usual.
    fn place_further_down(&self, stop: &mut Stop) -> Option<Location> {
        self.find_mesh(stop, &Reach::USUAL);
        self.place_of(stop).filter(|place| self.can_be_at(place.at))
    }

    /// The place on the mesh of a stop where the way from or to another stop passes its border.
    fn passage(&self, stop: &Stop, other: &Stop, passing: Passing) -> Option<Location> {
        /// How much the ends of the edge count for the place, and the middle of the triangle.
        const END: f32 = 0.45;
        const MIDDLE: f32 = 0.1;
        let (link, info) = (stop.mesh?, self.map.info(stop.mesh?)?);
        let key = self.meshes.key(link)?;
        if !stop.is_exact {
            let at = self.exit_to(key, other.mesh?)?;
            return Some(Location { at, position: self.meshes.center(at) });
        }
        let distance = (other.position - Vec3::from_array(info.position)).length() * 2.0;
        let edge = self.open_edge(key, other.position, distance, passing)?;
        let [start, end] = self.meshes.ends(edge);
        let position = (start + end) * END + self.meshes.center(edge.at) * MIDDLE;
        Some(Location { at: edge.at, position })
    }

    /// The last triangle of a mesh from which one gets to another mesh.
    fn exit_to(&self, key: MeshKey, other: Link<Navigation>) -> Option<TriangleAt> {
        /// Somebody with this radius does not go where it is narrow. Other parts of the original ask a setting.
        const LARGE: f32 = 150.0;
        let mesh = self.meshes.mesh(key);
        let leads_there = |&triangle: &u16| {
            let triangle = &mesh.triangles[usize::from(triangle)];
            let is_narrow = surface(triangle).contains(crate::Surface::NOT_FOR_LARGE);
            let links = (0..3).filter(|edge| triangle.flags & 1 << edge != 0);
            let mut meshes = links.filter_map(|edge| mesh.links.get(usize::from(triangle.neighbors[edge]))?.mesh);
            !(is_deleted(triangle) || is_narrow && self.walker.radius > LARGE) && meshes.any(|mesh| mesh.id == other.id)
        };
        (0..=u16::MAX).take(mesh.triangles.len()).rfind(leads_there).map(|triangle| TriangleAt { mesh: key, triangle })
    }

    /// An edge of a mesh with nothing beside it that is close to a position.
    fn open_edge(&self, key: MeshKey, position: Vec3, distance: f32, passing: Passing) -> Option<EdgeAt> {
        let heights = match passing {
            Passing::In => position.z - STEP_DOWN..position.z + STEP_UP,
            Passing::Out => position.z - STEP_UP..position.z + STEP_DOWN,
        };
        let (mut closest, mut least) = (None, f32::MAX);
        for (number, triangle) in (0..=u16::MAX).zip(&self.meshes.mesh(key).triangles) {
            for edge in (0..3).filter(|&edge| triangle.neighbors[edge] == NO_TRIANGLE) {
                let edge = EdgeAt { at: TriangleAt { mesh: key, triangle: number }, edge };
                let [start, end] = self.meshes.ends(edge);
                let middle = (start + end) * 0.5;
                let offset = middle - position;
                let level = offset.x * offset.x + offset.y * offset.y;
                let height = offset.z * offset.z;
                let is_within_step = middle.z > heights.start && middle.z < heights.end;
                // The original compares the distance on the level with one that counts heights too.
                if level < least && (is_within_step || level + height <= distance * distance - height) {
                    (closest, least) = (Some(edge), level + height);
                }
            }
        }
        closest
    }

    /// The closest place at an edge that the walker cannot cross.
    fn closest_edge(&self, stop: &Stop) -> Option<Location> {
        let farthest = self.settings.closest_edges;
        let meshes = self.map.meshes_near(self.meshes, stop.position, stop.place, farthest);
        let distance = |place: &Location| (stop.position - place.position).xy().length_squared();
        let places = self.closest_edges(stop.position, &meshes, farthest).into_iter();
        places.reduce(|best, next| if distance(&next) < distance(&best) { next } else { best })
    }

    /// The closest places at edges that the walker cannot cross, up to some distance as on a map. Those that are about
    /// as high as the position come first.
    ///
    /// # Panics
    ///
    /// If one of the meshes is no longer loaded.
    pub fn closest_edges(&self, position: Vec3, meshes: &[MeshKey], farthest: f32) -> Vec<Location> {
        /// Only so many edges count.
        const MOST: usize = 10;
        /// How far inside its triangle the place is, as part of the way from the edge to the middle.
        const INSIDE: f32 = 0.1;
        struct Edge {
            place: Location,
            is_steep: bool,
            distance: f32,
        }
        let mut edges = Vec::new();
        for &key in meshes {
            let mesh = self.meshes.mesh(key);
            for (number, triangle) in (0..=u16::MAX).zip(&mesh.triangles) {
                let at = TriangleAt { mesh: key, triangle: number };
                if is_deleted(triangle) || !self.can_be_at(at) {
                    continue;
                }
                for edge in (0..3).map(|edge| EdgeAt { at, edge }) {
                    if self.meshes.other_side(edge).is_some_and(|other| self.can_be_at(other.at)) {
                        continue;
                    }
                    let closest = plane::closest_on_segment(position, self.meshes.ends(edge));
                    let offset = position - closest;
                    let distance = offset.xy().length_squared();
                    if distance < farthest * farthest {
                        let position = closest + (center(mesh, number) - closest) * INSIDE;
                        let is_steep = offset.z <= -STEP_UP || offset.z >= STEP_DOWN;
                        edges.push(Edge { place: Location { at, position }, is_steep, distance });
                    }
                }
            }
        }
        edges.sort_by(|a, b| a.is_steep.cmp(&b.is_steep).then(a.distance.total_cmp(&b.distance)));
        edges.into_iter().take(MOST).map(|edge| edge.place).collect()
    }
}
