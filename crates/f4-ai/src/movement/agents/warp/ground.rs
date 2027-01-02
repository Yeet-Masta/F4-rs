//! The meshes under somebody who warps.

use f4_forms::{Link, navigation::Navigation, navmesh::Place};
use f4_navigation::{Map, MeshKey, Meshes, Moves, Reach, Surroundings, TriangleAt};
use glam::{Vec3, Vec3Swizzles};

use super::Floor;

/// The meshes that are loaded, for [`Warp`](super::Warp).
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    /// All meshes.
    pub map: &'a Map,
    /// The loaded ones.
    pub meshes: &'a Meshes,
    /// Which cells are there.
    pub surroundings: &'a dyn Surroundings,
}

/// What somebody can stand on who moves like this.
fn reach(moves: Moves) -> Reach {
    Reach { down: 0.0, up: 64.0, moves: Some(moves), water: None }
}

impl Ground<'_> {
    fn triangle(&self, position: Vec3, place: Place, reach: &Reach) -> Option<TriangleAt> {
        let stand = self.map.stand(self.meshes, position, place, self.surroundings.presence(place), reach)?;
        self.meshes.triangle_at(self.meshes.key(stand.mesh)?, stand.triangle?)
    }

    fn corners(&self, at: TriangleAt) -> Option<[Vec3; 3]> {
        let mesh = self.meshes.get(at.mesh())?;
        let corners = mesh.triangles.get(usize::from(at.triangle()))?.vertices;
        Some(corners.map(|corner| Vec3::from_array(mesh.vertices[usize::from(corner)])))
    }

    fn keys(&self, place: Place) -> Vec<MeshKey> {
        let key = |&mesh: &Link<Navigation>| self.meshes.key(mesh);
        self.map.meshes_in(place).iter().filter_map(key).collect()
    }
}

impl Floor for Ground<'_> {
    fn is_on_mesh(&self, position: Vec3, place: Place, moves: Moves) -> bool {
        self.triangle(position, place, &reach(moves)).is_some()
    }

    fn height(&self, position: Vec3, place: Place, moves: Moves) -> Option<f32> {
        height_at(self.corners(self.triangle(position, place, &reach(moves))?)?, position)
    }

    fn middle(&self, position: Vec3, place: Place) -> Option<Vec3> {
        let any = Reach { down: f32::MAX, up: f32::MAX, moves: None, water: None };
        Some(self.meshes.center(self.triangle(position, place, &any)?))
    }

    fn closest(&self, position: Vec3, place: Place, moves: Moves) -> Option<Vec3> {
        Some(self.meshes.closest_place(&self.keys(place), position, &reach(moves))?.position)
    }
}

/// How high a triangle is at a position. Those that stand upright have no such height.
fn height_at([a, b, c]: [Vec3; 3], position: Vec3) -> Option<f32> {
    const LEAST_AREA: f32 = 0.01;
    let area = (b - a).xy().perp_dot((c - a).xy());
    if area.abs() <= LEAST_AREA {
        return None;
    }
    let [to_a, to_b, to_c] = [a, b, c].map(|corner| (corner - position).xy());
    let weights = [to_b.perp_dot(to_c), to_c.perp_dot(to_a), to_a.perp_dot(to_b)].map(|part| part * (1.0 / area));
    Some(weights[0] * a.z + weights[1] * b.z + weights[2] * c.z)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use f4_core::maths::Sphere;
    use f4_forms::{
        Any, FormId,
        navigation::{MeshInfo, NavigationMap},
        navmesh::{Grid, NavMesh, Triangle},
    };
    use f4_navigation::{Gateway, Passage, Presence};

    use super::*;

    /// A place where everything is there, and nothing in the way.
    #[derive(Debug)]
    struct Open;

    impl Surroundings for Open {
        fn presence(&self, _: Place) -> Presence {
            Presence::Attached
        }

        fn gateway(&self, _: Link<Any>) -> Option<Gateway> {
            None
        }

        fn passage(&self, _: Link<Any>) -> Passage {
            Passage::Open
        }

        fn obstacles(&self, _: Link<Navigation>) -> Vec<Sphere> {
            Vec::new()
        }

        fn water_height(&self, _: Vec3, _: Place) -> f32 {
            f32::MIN
        }
    }

    /// A single triangle that goes up to the north, and less to the east.
    fn slope() -> NavMesh {
        let none = [u16::MAX; 3];
        NavMesh {
            vertices: vec![[0.0; 3], [100.0, 0.0, 20.0], [0.0, 100.0, 50.0]],
            triangles: vec![Triangle { vertices: [0, 1, 2], neighbors: none, height: 100.0, ..Triangle::default() }],
            grid: Grid {
                size: 1,
                square: [100.0; 2],
                min: [0.0, 0.0, -500.0],
                max: [100.0, 100.0, 500.0],
                triangles: vec![vec![0]],
            },
            ..NavMesh::default()
        }
    }

    #[test]
    fn heights_are_those_of_the_mesh() {
        let (mesh, room) = (Link::new(FormId(0x900)), Place::Cell(Some(Link::new(FormId(0x800)))));
        let info = MeshInfo {
            flags: 0,
            position: [0.0; 3],
            preferred: 0.0,
            neighbors: vec![None],
            preferred_neighbors: Vec::new(),
            doors: Vec::new(),
            border: None,
            place: Some(room),
        };
        let map = Map::new(NavigationMap { meshes: [(mesh, info)].into(), ..NavigationMap::default() });
        let mut meshes = Meshes::default();
        meshes.insert(mesh, Arc::new(slope())).unwrap();
        let ground = Ground { map: &map, meshes: &meshes, surroundings: &Open };

        let at = |z| Vec3::new(10.0, 20.0, z);
        // The ground is at 12 there. Somebody can be 64 below it, or in the room above it.
        let heights = [-55.0, -50.0, 12.0, 111.0, 113.0].map(|z| ground.height(at(z), room, Moves::WALK));
        assert_eq!(heights.map(|height| height.map(f32::round)), [None, Some(12.0), Some(12.0), Some(12.0), None]);
        assert!(ground.is_on_mesh(at(12.0), room, Moves::WALK) && !ground.is_on_mesh(at(-55.0), room, Moves::WALK));
        let middle = ground.middle(at(-400.0), room).unwrap();
        assert!((middle - Vec3::new(100.0, 100.0, 70.0) / 3.0).abs().max_element() < 0.001, "{middle}");
        assert!((ground.closest(at(12.5), room, Moves::WALK).unwrap() - at(12.0)).abs().max_element() < 0.001);
        assert_eq!(ground.middle(at(0.0), Place::Cell(None)), None);
    }
}
