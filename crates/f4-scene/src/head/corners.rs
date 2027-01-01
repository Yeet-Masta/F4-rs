//! Where the corners of a shape are, and which bones move them.

use f4_formats::nif::shape::{TriShape, VertexPart};
use glam::Vec3;
use half::f16;

/// The bones that move a corner, by their place in the list of the shape, and how much each of them does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Weights {
    pub bones: [u8; 4],
    pub parts: [f32; 4],
}

impl Weights {
    /// The size in a file.
    pub const SIZE: usize = 12;

    /// Takes four half floats and the numbers of four bones.
    ///
    /// The original does not look at the last part, but takes what the others leave.
    pub fn read(bytes: &[u8; Self::SIZE]) -> Self {
        let [x, y, z] = [0, 2, 4].map(|at| half(bytes, at));
        Self { bones: [bytes[8], bytes[9], bytes[10], bytes[11]], parts: [x, y, z, 1.0 - (x + y + z)] }
    }
}

fn half(bytes: &[u8], at: usize) -> f32 {
    f16::from_le_bytes([bytes[at], bytes[at + 1]]).to_f32()
}

/// Where the corners are. Nothing if their places are not half floats, which those of heads always are.
pub(super) fn positions(shape: &TriShape) -> Option<Vec<Vec3>> {
    let (size, at) = place(shape)?;
    Some(
        shape
            .vertices
            .chunks_exact(size)
            .map(|corner| Vec3::from_array([0, 2, 4].map(|n| half(corner, at + n))))
            .collect(),
    )
}

/// Moves the corners. Those behind the end of `positions` stay.
pub(super) fn set_positions(shape: &mut TriShape, positions: &[Vec3]) {
    let Some((size, at)) = place(shape) else { return };
    for (corner, position) in shape.vertices.chunks_exact_mut(size).zip(positions) {
        for (number, bytes) in position.to_array().into_iter().zip(corner[at..].chunks_exact_mut(2)) {
            bytes.copy_from_slice(&f16::from_f32(number).to_le_bytes());
        }
    }
}

/// The bones of the corners, if bones move them.
pub(super) fn weights(shape: &TriShape) -> Option<Vec<Weights>> {
    let layout = shape.geometry.layout;
    let at = layout.offset(VertexPart::Bones)?;
    let corners = shape.vertices.chunks_exact(layout.size());
    corners.map(|corner| Some(Weights::read(corner.get(at..)?.first_chunk()?))).collect()
}

/// The size of a corner, and where in it its place is.
fn place(shape: &TriShape) -> Option<(usize, usize)> {
    let layout = shape.geometry.layout;
    let at =
        layout.offset(VertexPart::Position).filter(|at| !layout.has_full_precision() && at + 6 <= layout.size())?;
    Some((layout.size(), at))
}

/// The places as half floats, which the original keeps them as between its steps.
pub(super) fn rounded(positions: &[Vec3]) -> Vec<Vec3> {
    positions.iter().map(|position| Vec3::from_array(position.to_array().map(|x| f16::from_f32(x).to_f32()))).collect()
}
