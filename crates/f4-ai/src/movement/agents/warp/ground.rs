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
