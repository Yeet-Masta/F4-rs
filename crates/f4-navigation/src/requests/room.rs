//! Room for somebody between the edges of the meshes, and between others.

use f4_core::maths::Sphere;
use f4_forms::{Link, navigation::Navigation, navmesh::Place};
use glam::Vec3;

use crate::{
    Hazard, Location, PathBuilder, Reach, Stop, Surface,
    avoid::cost_at,
    line::{is_on_way, is_open},
    locate::around,
    meshes::{EdgeAt, MeshKey, TriangleAt, is_deleted},
    open::{Open, Step},
    search::number,
};

/// A search for the closest place with room.
#[derive(Clone, Copy, Debug)]
pub struct Room<'a> {
    /// Where somebody would like to be.
    pub from: Vec3,
    /// The cell around that.
    pub place: Place,
    /// The place is at most so far away, in game units.
    pub within: f32,
    /// How much room there has to be all around it.
    pub radius: f32,
    /// Where it is not, such as around others.
    pub hazards: &'a [Hazard],
    /// Whether it can be in water.
    pub in_water: bool,
}

impl PathBuilder<'_> {
    /// Finds a place with enough room, going from triangle to triangle. That is where somebody wants to be, or the middle
    /// of a triangle. Doors and ledges are not in the way. Gives nothing if nobody can stand where it begins.
    pub fn room(&self, wanted: &Room<'_>) -> Option<Location> {
        let mut start = Stop::at(wanted.from, wanted.place);
        self.find_mesh(&mut start, &Reach::USUAL);
        let at = self.triangle_of(&start)?;
        let mut open = Open::new(wanted.within);
        open.start(number(self.meshes, at), Location { at, position: wanted.from }, 0.0);
        let found = open.find(
            |place| self.is_roomy(place, wanted),
            |open, current, steps| {
                let node = open.node(current);
                for link in node.place.at.edges() {
                    let Some(EdgeAt { at, .. }) = self.meshes.other_side(link) else { continue };
                    let place = Location { at, position: self.meshes.center(at) };
                    let rest = (place.position - wanted.from).length();
                    if self.walker.moves.can_be_on(self.meshes.surface(at)) && rest < wanted.within {
                        let cost = node.cost + (place.position - node.place.position).length();
                        steps.push(Step { key: number(self.meshes, at), place, link, cost, rest });
                    }
                }
            },
        )?;
        found.places.last().copied().filter(|_| found.is_complete)
    }

    fn is_roomy(&self, place: &Location, wanted: &Room<'_>) -> bool {
        let is_dry = || !self.meshes.surface(place.at).contains(Surface::WATER);
        cost_at(wanted.hazards, place.position) <= 0.0
            && (wanted.in_water || is_dry())
            && self.has_room(place, wanted.radius, wanted.in_water)
    }

    /// Whether no edge of the meshes that the walker cannot cross is closer to a place than so far. If they do not go in
    /// water, or out of it, its edge counts as well.
    pub(super) fn has_room(&self, place: &Location, radius: f32, in_water: bool) -> bool {
        let body = Sphere { center: place.position, radius };
        let mut near = Vec::new();
        self.add_connected(Link::new(self.meshes.id(place.at.mesh())), &body, &mut near);
        near.into_iter().all(|mesh| !self.is_edge_near(mesh, &body, in_water))
    }

    /// Adds a mesh, and all to which one gets from there without leaving the square around a body. Only loaded ones
    /// count, and those to which they lead.
    fn add_connected(&self, mesh: Link<Navigation>, body: &Sphere, found: &mut Vec<MeshKey>) {
        let (Some(info), Some(key)) = (self.map.info(mesh), self.meshes.key(mesh)) else { return };
        if found.contains(&key) {
            return;
        }
        found.push(key);
        for next in info.neighbors.iter().chain(&info.preferred_neighbors).copied().flatten() {
            if self.is_mesh_near(next, body) {
                self.add_connected(next, body, found);
            }
        }
    }

    /// Whether a mesh comes into the square around a body, by its rough shape, or by all of it if it has none.
    fn is_mesh_near(&self, mesh: Link<Navigation>, body: &Sphere) -> bool {
        let border = self.map.info(mesh).and_then(|info| info.border.as_ref()).map(|border| border.corners);
        let whole = || self.meshes.key(mesh).map(|key| &self.meshes.mesh(key).grid).map(|grid| [grid.min, grid.max]);
        border.or_else(whole).is_some_and(|[min, max]| {
            (0..2).all(|axis| {
                let middle = body.center[axis];
                max[axis] > middle - body.radius && min[axis] < middle + body.radius
            })
        })
    }

    fn is_edge_near(&self, key: MeshKey, body: &Sphere, in_water: bool) -> bool {
        /// A box that is so much larger has all of the circle, and more.
        const DIAGONAL: f32 = std::f32::consts::SQRT_2;
        let meshes = self.meshes;
        let is_shore = |edge: EdgeAt| {
            let other = meshes.other_side(edge).map(|other| meshes.surface(other.at));
            other.is_some_and(|other| (other ^ meshes.surface(edge.at)).contains(Surface::WATER))
        };
        let triangles = around(&meshes.mesh(key).grid, body.center, body.radius * DIAGONAL);
        let present = triangles.into_iter().map(|triangle| TriangleAt { mesh: key, triangle });
        present.filter(|&at| !is_deleted(meshes.triangle(at))).flat_map(TriangleAt::edges).any(|edge| {
            (is_open(meshes, edge, self.walker.moves) || (!in_water && is_shore(edge)))
                && is_on_way(body, meshes.ends(edge))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        HazardKind, Map, Meshes, PathSettings, Walker,
        test_floor::Floor,
        test_world::{TestWorld, info, map, outside},
    };

    fn world(surface: impl Fn(u16, u16) -> Surface) -> (Map, Meshes) {
        let mut meshes = Meshes::default();
        Floor::new(5, 1).with_surfaces(surface).add(&mut meshes, 0x800);
        (map([info(0x800, outside(), 250.0, &[0x801])]), meshes)
    }

    #[test]
    fn the_closest_place_with_room_counts() {
        let (map, meshes) = world(|x, _| if x == 2 { Surface::WATER } else { Surface::empty() });
        let (settings, walker, world) = (PathSettings::default(), Walker::default(), TestWorld::default());
        let builder =
            PathBuilder { map: &map, meshes: &meshes, surroundings: &world, settings: &settings, walker: &walker };
        let free = Room {
            from: Vec3::new(50.0, 50.0, 0.0),
            place: outside(),
            within: 512.0,
            radius: 30.0,
            hazards: &[],
            in_water: true,
        };
        let place = |wanted: Room<'_>| builder.room(&wanted).map(|found| found.position);
        // They stay where they are if that is good.
        assert_eq!(place(free), Some(free.from));
        // The middles of triangles are a third of a square from its sides. Those of the next square are 84.98 and 117.85
        // away.
        let other = Hazard { position: free.from, radius: 110.0, cost: 30.0, kind: HazardKind::Sphere };
        let beside = place(Room { hazards: &[other], ..free }).unwrap();
        assert!((beside - Vec3::new(166.67, 33.33, 0.0)).length() < 0.1, "{beside}");
        // Nobody has more room than the floor is wide, and nobody finds a place that is too far away.
        assert_eq!(place(Room { radius: 51.0, ..free }), None);
        assert_eq!(place(Room { hazards: &[other], within: 100.0, ..free }), None);
        // Who is beside the meshes cannot begin.
        assert_eq!(place(Room { from: Vec3::new(50.0, 50.0, 900.0), ..free }), None);
        // The shore is as good as a wall for who stays dry, and the water itself is no place.
        let dry = Room { from: Vec3::new(190.0, 50.0, 0.0), in_water: false, ..free };
        let found = place(dry).unwrap();
        assert!(found.x <= 170.0 || found.x >= 330.0, "{found}");
        let in_water = Room { from: Vec3::new(250.0, 50.0, 0.0), ..free };
        assert_eq!(place(in_water), Some(in_water.from));
        assert_ne!(place(Room { in_water: false, ..in_water }), Some(in_water.from));
    }
}
