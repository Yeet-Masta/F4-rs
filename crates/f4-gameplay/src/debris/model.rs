//! Models of debris, as the solver needs them: only where they are solid.

use f4_core::maths::Transform;
use f4_formats::nif::{
    Link, Nif,
    shape::{TriShape, VertexPart},
};
use glam::Vec3;
use half::f16;

/// A model of debris, in its own space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// The corners of its triangles.
    pub points: Vec<Vec3>,
    /// The triangles.
    pub triangles: Vec<[u32; 3]>,
}

impl Model {
    /// All triangles of a mesh. Like the original, it does not care where the root of the mesh is.
    pub fn of(mesh: &Nif) -> Self {
        let mut model = Self::default();
        for &root in &mesh.roots {
            model.add(mesh, root, None, mesh.blocks.len());
        }
        model
    }

    /// Adds what hangs on a block. `parent` is nothing for the root. Files with mistakes can have nodes in themselves, so
    /// `deepest` says how many levels there can be below.
    fn add(&mut self, mesh: &Nif, link: Link, parent: Option<&Transform>, deepest: usize) {
        let Some((block, deepest)) = mesh.get(link).zip(deepest.checked_sub(1)) else { return };
        let Some(placed) = block.placed() else { return };
        let place = parent.map_or(Transform::IDENTITY, |parent| *parent * placed.transform);
        if let Some(shape) = block.shape() {
            self.add_shape(shape, &place);
        }
        for &child in block.node().iter().flat_map(|node| &node.children) {
            self.add(mesh, child, Some(&place), deepest);
        }
    }

    fn add_shape(&mut self, shape: &TriShape, place: &Transform) {
        let first = self.points.len() as u32;
        let count = self.points.len() + positions(shape).map(|point| self.points.push(place.point(point))).count();
        let triangles = shape.triangles.iter().map(|corners| corners.map(|corner| first + u32::from(corner)));
        self.triangles.extend(triangles.filter(|corners| corners.iter().all(|&corner| (corner as usize) < count)));
    }
}

/// The places of the corners of a shape.
fn positions(shape: &TriShape) -> impl Iterator<Item = Vec3> {
    let layout = shape.geometry.layout;
    let at = layout.offset(VertexPart::Position);
    // A shape without corners has no layout either.
    shape.vertices.chunks_exact(layout.size().max(1)).filter_map(move |corner| {
        let bytes = corner.get(at?..)?;
        let parts: [f32; 3] = if layout.has_full_precision() {
            bytes.as_chunks().0.first_chunk().map(|parts: &[[u8; 4]; 3]| parts.map(f32::from_le_bytes))?
        } else {
            bytes
                .as_chunks()
                .0
                .first_chunk()
                .map(|parts: &[[u8; 2]; 3]| parts.map(|it| f16::from_le_bytes(it).to_f32()))?
        };
        Some(Vec3::from_array(parts))
    })
}
