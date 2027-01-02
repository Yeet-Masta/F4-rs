//! The meshes that are loaded, and how their triangles lie beside each other.

use std::{collections::HashMap, sync::Arc};

use f4_forms::{
    Any, Link,
    form::FormId,
    navigation::Navigation,
    navmesh::{EdgeKind, NavMesh, Triangle},
};
use glam::Vec3;
use slotmap::{SlotMap, new_key_type};

use crate::{
    plane,
    ray::{self, Crossing},
    walker::Surface,
};

/// Stands for no triangle beside an edge.
pub(crate) const NO_TRIANGLE: u16 = 0xffff;
/// What the original multiplies the sum of three corners with. It is not quite a third.
const THIRD: f32 = 0.333_333;

new_key_type! {
    /// A mesh of [`Meshes`].
    pub struct MeshKey;
}

/// A triangle of a mesh that is loaded.
///
/// Functions that take one panic if its mesh is no longer there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TriangleAt {
    /// The mesh.
    pub(crate) mesh: MeshKey,
    /// The place of the triangle in the mesh.
    pub(crate) triangle: u16,
}

impl TriangleAt {
    /// The mesh that it is in.
    pub fn mesh(self) -> MeshKey {
        self.mesh
    }

    /// Its place in the mesh.
    pub fn triangle(self) -> u16 {
        self.triangle
    }

    /// Its three edges.
    pub fn edges(self) -> [EdgeAt; 3] {
        [0, 1, 2].map(|edge| EdgeAt { at: self, edge })
    }
}

/// An edge of a triangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EdgeAt {
    pub(crate) at: TriangleAt,
    /// From 0 to 2. Edge 0 goes from corner 0 to corner 1.
    pub(crate) edge: usize,
}

impl EdgeAt {
    /// The triangle that it belongs to.
    pub fn triangle(self) -> TriangleAt {
        self.at
    }

    /// Which of the three edges it is. The first goes from the first corner to the second.
    pub fn edge(self) -> usize {
        self.edge
    }
}

/// A place on a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    /// The triangle there.
    pub at: TriangleAt,
    /// The place in the world.
    pub position: Vec3,
}

/// Why a mesh cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BrokenMesh {
    /// A triangle has a corner that is not in the list.
    #[error("triangle {0} has a corner that the mesh does not have")]
    Corner(usize),
    /// An edge leads to another mesh, but the list does not say to which.
    #[error("triangle {0} has an edge that leads nowhere")]
    Link(usize),
    /// The grid has another number of squares than it says, or none.
    #[error("the grid has {0} squares and should have another number")]
    GridSize(usize),
    /// The grid names a triangle that there is not.
    #[error("the grid has triangle {0}, which the mesh does not have")]
    GridTriangle(u16),
}

#[derive(Debug)]
struct Loaded {
    id: FormId,
    mesh: Arc<NavMesh>,
}

/// The meshes that are loaded. Paths can lead from one to the other.
#[derive(Debug, Default)]
pub struct Meshes {
    meshes: SlotMap<MeshKey, Loaded>,
    by_form: HashMap<FormId, MeshKey>,
    /// The closed doors on each triangle that has some.
    closed_doors: HashMap<TriangleAt, Vec<Link<Any>>>,
}

impl Meshes {
    /// Adds a mesh. It replaces the one that the same form had before.
    ///
    /// # Errors
    ///
    /// If parts of the mesh refer to others that it does not have. The original would read beyond the end of its lists.
    pub fn insert(&mut self, form: Link<Navigation>, mesh: Arc<NavMesh>) -> Result<MeshKey, BrokenMesh> {
        check(&mesh)?;
        self.remove(form);
        let key = self.meshes.insert(Loaded { id: form.id, mesh });
        self.by_form.insert(form.id, key);
        Ok(key)
    }

    /// Takes a mesh away. Edges of others that lead to it count as closed from then on.
    pub fn remove(&mut self, form: Link<Navigation>) -> Option<Arc<NavMesh>> {
        let key = self.by_form.remove(&form.id)?;
        self.closed_doors.retain(|at, _| at.mesh != key);
        self.meshes.remove(key).map(|loaded| loaded.mesh)
    }

    /// The forms of all meshes that are loaded, with their keys.
    pub fn all(&self) -> impl Iterator<Item = (MeshKey, Link<Navigation>)> {
        self.meshes.iter().map(|(key, loaded)| (key, Link::new(loaded.id)))
    }

    /// The mesh of this form, if it is loaded.
    pub fn key(&self, form: Link<Navigation>) -> Option<MeshKey> {
        self.by_form.get(&form.id).copied()
    }

    /// The mesh itself, if it is loaded.
    pub fn get(&self, key: MeshKey) -> Option<&NavMesh> {
        self.meshes.get(key).map(|loaded| &*loaded.mesh)
    }

    /// A triangle by its place in a mesh, if there is one.
    pub fn triangle_at(&self, mesh: MeshKey, triangle: u16) -> Option<TriangleAt> {
        let triangles = &self.get(mesh)?.triangles;
        (usize::from(triangle) < triangles.len()).then_some(TriangleAt { mesh, triangle })
    }

    /// All triangles of a mesh. There are none if it is no longer loaded.
    pub fn triangles(&self, mesh: MeshKey) -> impl Iterator<Item = TriangleAt> + use<> {
        let count = self.get(mesh).map_or(0, |mesh| mesh.triangles.len());
        (0..=u16::MAX).take(count).map(move |triangle| TriangleAt { mesh, triangle })
    }

    /// The middle of a triangle.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn center(&self, at: TriangleAt) -> Vec3 {
        center(&self.meshes[at.mesh].mesh, at.triangle)
    }

    /// The number of the form that a mesh is in.
    ///
    /// # Panics
    ///
    /// If it is no longer loaded.
    pub fn id(&self, key: MeshKey) -> FormId {
        self.meshes[key].id
    }

    pub(crate) fn mesh(&self, key: MeshKey) -> &NavMesh {
        &self.meshes[key].mesh
    }

    pub(crate) fn triangle(&self, at: TriangleAt) -> &Triangle {
        &self.mesh(at.mesh).triangles[usize::from(at.triangle)]
    }

    /// What a triangle is like to walk on.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn surface(&self, at: TriangleAt) -> Surface {
        let surface = surface(self.triangle(at));
        if self.doors_on(at).is_empty() { surface } else { surface | Surface::CLOSED_DOOR }
    }

    /// Whether those who can dig get into the ground on a triangle, and out of it.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn is_soft(&self, at: TriangleAt) -> bool {
        const SOFT: u32 = 1 << 6;
        self.triangle(at).flags & SOFT != 0
    }

    /// The doors that are closed on a triangle.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn doors_on(&self, at: TriangleAt) -> &[Link<Any>] {
        self.closed_doors.get(&at).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn doors_on_mut(&mut self, at: TriangleAt) -> &mut Vec<Link<Any>> {
        self.closed_doors.entry(at).or_default()
    }

    pub(crate) fn retain_doors(&mut self, mut is_closed: impl FnMut(Link<Any>) -> bool) {
        self.closed_doors.retain(|_, doors| {
            doors.retain(|&door| is_closed(door));
            !doors.is_empty()
        });
    }

    pub(crate) fn corners(&self, at: TriangleAt) -> [Vec3; 3] {
        corners(self.mesh(at.mesh), at.triangle)
    }

    /// How high a triangle, or the plane through it, is at a position. Nothing if it stands upright.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn height_at(&self, at: TriangleAt, position: Vec3) -> Option<f32> {
        plane::height_at(self.corners(at), position)
    }

    /// Goes straight from a place on a mesh to a position, as far as there are edges that `can_cross` lets one cross.
    /// Gives the place there, or as an error the one where the way ends.
    ///
    /// # Errors
    ///
    /// If the way is not open.
    ///
    /// # Panics
    ///
    /// If the mesh is no longer loaded.
    pub fn go_straight(
        &self,
        start: Location,
        goal: Vec3,
        can_cross: impl FnMut(&Crossing) -> bool,
    ) -> Result<Location, Location> {
        ray::reach(self, start, goal, can_cross)
    }

    /// The edge through which one leaves a triangle straight towards a goal, and where. There is none if the goal is above
    /// or below the triangle.
    ///
    /// # Panics
    ///
    /// If the mesh is no longer loaded.
    pub fn exit(&self, start: Location, goal: Vec3) -> Option<(EdgeAt, Vec3)> {
        let (edge, position) = ray::exit(self.corners(start.at), start.position, goal)?;
        Some((start.at.edges()[edge], position))
    }

    /// Where a line crosses an edge, as seen from above.
    ///
    /// # Panics
    ///
    /// If the mesh is no longer loaded.
    pub fn crossing(&self, edge: EdgeAt, line: [Vec3; 2]) -> Option<Vec3> {
        plane::crossing(self.ends(edge), line)
    }

    /// Both ends of an edge.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn ends(&self, edge: EdgeAt) -> [Vec3; 2] {
        let corners = self.corners(edge.at);
        [corners[edge.edge], corners[(edge.edge + 1) % 3]]
    }

    /// The kind of an edge that leads to another mesh, or to a faraway place in the same one.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn edge_kind(&self, edge: EdgeAt) -> Option<EdgeKind> {
        let triangle = self.triangle(edge.at);
        let link = usize::from(triangle.neighbors[edge.edge]);
        is_link(triangle, edge.edge).then(|| self.mesh(edge.at.mesh).links.get(link)).flatten().map(|link| link.kind)
    }

    /// The same edge, seen from the triangle on the other side. An edge without one is closed.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn other_side(&self, edge: EdgeAt) -> Option<EdgeAt> {
        let mesh = self.mesh(edge.at.mesh);
        let triangle = self.triangle(edge.at);
        let neighbor = triangle.neighbors[edge.edge];
        if neighbor == NO_TRIANGLE {
            return None;
        }
        if is_link(triangle, edge.edge) {
            let link = mesh.links[usize::from(neighbor)];
            let at = self.triangle_at(*self.by_form.get(&link.mesh?.id)?, link.triangle)?;
            return Some(EdgeAt { at, edge: link.edge.map(usize::from).filter(|&edge| edge < 3)? });
        }
        let at = TriangleAt { mesh: edge.at.mesh, triangle: neighbor };
        let other = mesh.triangles.get(usize::from(neighbor))?;
        let edge = (0..3).find(|&side| !is_link(other, side) && other.neighbors[side] == edge.at.triangle)?;
        Some(EdgeAt { at, edge })
    }
}

/// Whether an edge has its neighbor in the list of links.
pub(crate) fn is_link(triangle: &Triangle, edge: usize) -> bool {
    triangle.flags & 1 << edge != 0
}

/// Whether the editor has deleted a triangle that is still in the list.
pub(crate) fn is_deleted(triangle: &Triangle) -> bool {
    const DELETED: u32 = 1 << 5;
    triangle.flags & DELETED != 0
}

pub(crate) fn surface(triangle: &Triangle) -> Surface {
    Surface::from_bits_retain(triangle.traversal)
}

pub(crate) fn corners(mesh: &NavMesh, triangle: u16) -> [Vec3; 3] {
    mesh.triangles[usize::from(triangle)].vertices.map(|vertex| mesh.vertices[usize::from(vertex)].into())
}

pub(crate) fn center(mesh: &NavMesh, triangle: u16) -> Vec3 {
    let [first, second, third] = corners(mesh, triangle);
    (first + second + third) * THIRD
}

fn check(mesh: &NavMesh) -> Result<(), BrokenMesh> {
    for (place, triangle) in mesh.triangles.iter().enumerate() {
        if triangle.vertices.iter().any(|&vertex| usize::from(vertex) >= mesh.vertices.len()) {
            return Err(BrokenMesh::Corner(place));
        }
        let leads_nowhere = |edge: usize| {
            let link = triangle.neighbors[edge];
            is_link(triangle, edge) && link != NO_TRIANGLE && usize::from(link) >= mesh.links.len()
        };
        if (0..3).any(leads_nowhere) {
            return Err(BrokenMesh::Link(place));
        }
    }
    let squares = mesh.grid.triangles.len();
    if squares == 0 || u32::try_from(squares).ok() != mesh.grid.size.checked_mul(mesh.grid.size) {
        return Err(BrokenMesh::GridSize(squares));
    }
    let is_missing = |&&triangle: &&u16| usize::from(triangle) >= mesh.triangles.len();
    mesh.grid
        .triangles
        .iter()
        .flatten()
        .find(is_missing)
        .map_or(Ok(()), |&triangle| Err(BrokenMesh::GridTriangle(triangle)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_floor::Floor;

    fn insert(change: impl FnOnce(&mut NavMesh)) -> Result<MeshKey, BrokenMesh> {
        let mut mesh = Floor::new(2, 1).with_exit_to(0x900).into_mesh();
        change(&mut mesh);
        Meshes::default().insert(Link::new(FormId(0x800)), Arc::new(mesh))
    }

    #[test]
    fn broken_meshes_are_refused() {
        assert!(insert(|_| {}).is_ok());
        assert_eq!(insert(|mesh| mesh.triangles[3].vertices[1] = 6), Err(BrokenMesh::Corner(3)));
        assert_eq!(insert(|mesh| mesh.links.clear()), Err(BrokenMesh::Link(2)));
        assert_eq!(insert(|mesh| mesh.grid.size = 2), Err(BrokenMesh::GridSize(1)));
        assert_eq!(
            insert(|mesh| (mesh.grid.size, mesh.grid.triangles) = (0, Vec::new())),
            Err(BrokenMesh::GridSize(0))
        );
        assert_eq!(insert(|mesh| mesh.grid.triangles[0].push(4)), Err(BrokenMesh::GridTriangle(4)));
    }

    #[test]
    fn edges_lead_to_meshes_while_they_are_loaded() {
        let [first, second] = [0x800, 0x900].map(|form| Link::new(FormId(form)));
        let mut meshes = Meshes::default();
        let mesh = Floor::new(2, 1).with_exit_to(0x900).add(&mut meshes, 0x800);
        let exit = EdgeAt { at: meshes.triangle_at(mesh, 2).unwrap(), edge: 1 };
        assert_eq!(meshes.other_side(exit), None);
        let other = Floor::new(1, 1).add(&mut meshes, 0x900);
        let entry = EdgeAt { at: TriangleAt { mesh: other, triangle: 1 }, edge: 2 };
        assert_eq!(meshes.other_side(exit), Some(entry));
        assert_eq!((meshes.edge_kind(exit), meshes.edge_kind(entry)), (Some(EdgeKind::Portal), None));
        // A mesh that is loaded again takes the place of the old one.
        let again = Floor::new(1, 1).add(&mut meshes, 0x900);
        assert_eq!((meshes.key(second), meshes.get(other)), (Some(again), None));
        assert!(meshes.remove(second).is_some() && meshes.remove(second).is_none());
        assert_eq!(meshes.other_side(exit), None);
        assert_eq!((meshes.key(first), meshes.triangle_at(mesh, 4)), (Some(mesh), None));
        // Both sides of an edge within a mesh.
        let inner = EdgeAt { at: TriangleAt { mesh, triangle: 0 }, edge: 1 };
        let other_side = EdgeAt { at: TriangleAt { mesh, triangle: 3 }, edge: 2 };
        assert_eq!((meshes.other_side(inner), meshes.other_side(other_side)), (Some(other_side), Some(inner)));
    }

    #[test]
    fn places_in_the_list_of_links_are_not_triangles() {
        // Triangle 2 has link 3 at one edge, and triangle 3 at the next.
        let mut mesh = Floor::new(2, 1).with_exit_to(0x900).into_mesh();
        mesh.links = vec![mesh.links[0]; 4];
        mesh.triangles[2].neighbors[1] = 3;
        let mut meshes = Meshes::default();
        let mesh = meshes.insert(Link::new(FormId(0x800)), Arc::new(mesh)).unwrap();
        let edge = |triangle, edge| EdgeAt { at: TriangleAt { mesh, triangle }, edge };
        assert_eq!(meshes.other_side(edge(3, 0)), Some(edge(2, 2)));
    }
}
