//! What bones do to a mesh, worked out on the processor.
//!
//! The graphics card moves the corners of what is drawn. This is for what has to be known before or beside that: where
//! all of a mesh is, and where its corners are.

use f4_core::maths::{Sphere, Transform};
use f4_formats::nif::shape::{VertexLayout, VertexPart};
use glam::{Vec3, Vec4};
use half::f16;

/// How many bones can move a corner.
const MOST_BONES: usize = 4;

/// The sphere around everything that bones move, or nothing without bones. Each of them comes with the sphere around what
/// it moves, in its own space.
pub fn bound(bones: impl IntoIterator<Item = (Transform, Sphere)>) -> Option<Sphere> {
    bones.into_iter().map(|(bone, sphere)| sphere.transformed(&bone)).reduce(Sphere::merge)
}

/// Where the corners of a mesh are after bones have moved them. `bones` are the places that [`Pose`](crate::mesh::Pose)
/// has for them, and so in the world.
///
/// Nothing if corners do not say which bones move them, or name bones that are not there.
pub fn corners(layout: VertexLayout, vertices: &[u8], bones: &[Transform]) -> Option<Vec<Vec3>> {
    let (position, skin) = (layout.offset(VertexPart::Position)?, layout.offset(VertexPart::Bones)?);
    let corners = vertices.chunks_exact(layout.size().max(1)).map(|corner| {
        let position = if layout.has_full_precision() {
            let (numbers, _) = corner.get(position..)?.as_chunks();
            Vec3::from(numbers.first_chunk::<3>()?.map(f32::from_le_bytes))
        } else {
            halves(corner.get(position..)?)?.truncate()
        };
        let skin = corner.get(skin..)?;
        let numbers: &[u8; MOST_BONES] = skin.get(MOST_BONES * size_of::<f16>()..)?.first_chunk()?;
        moved(position, halves(skin)?, numbers, bones)
    });
    corners.collect()
}

/// Where a corner is that several bones move. The last factor does not count: it is what the others leave of 1.
fn moved(position: Vec3, factors: Vec4, numbers: &[u8; MOST_BONES], bones: &[Transform]) -> Option<Vec3> {
    let [first, second, third, _] = factors.to_array();
    let factors = [first, second, third, 1.0 - (first + second + third)];
    let parts = factors.into_iter().zip(numbers).filter(|&(factor, _)| factor > 0.0);
    parts.map(|(factor, &number)| Some(bones.get(usize::from(number))?.point(position) * factor)).sum()
}

/// Four numbers with 16 bits each.
fn halves(bytes: &[u8]) -> Option<Vec4> {
    let (numbers, _) = bytes.as_chunks();
    let numbers = numbers.first_chunk::<4>()?;
    Some(Vec4::from(numbers.map(|number| f16::from_le_bytes(number).to_f32())))
}
