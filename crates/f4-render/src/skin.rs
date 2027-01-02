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

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> Transform {
        Transform { translation: Vec3::X * x, ..Transform::IDENTITY }
    }

    #[test]
    fn spheres_move_with_their_bones() {
        let sphere = Sphere { center: Vec3::X, radius: 1.0 };
        let large = Transform { scale: 2.0, ..at(10.0) };
        assert_eq!(bound([(large, sphere)]), Some(Sphere { center: Vec3::X * 12.0, radius: 2.0 }));
        // From 0 on the left to 14 on the right.
        assert_eq!(bound([(large, sphere), (at(0.0), sphere)]), Some(Sphere { center: Vec3::X * 7.0, radius: 7.0 }));
        assert_eq!(bound([]), None);
    }

    /// A place, four factors and the numbers of four bones, of which the place has 16 or 32 bits for each number.
    fn corner(position: [f32; 4], factors: [f32; 4], bones: [u8; 4], is_precise: bool) -> (VertexLayout, Vec<u8>) {
        let half = |number: f32| f16::from_f32(number).to_le_bytes();
        let (place, size, more) = if is_precise {
            (position.map(f32::to_le_bytes).concat(), 4, 1 << 54)
        } else {
            (position.map(half).concat(), 2, 0)
        };
        let bits = (size + 3) | size << 28 | 1 << 44 | 1 << 50 | more;
        (VertexLayout { bits }, [&place[..], factors.map(half).as_flattened(), &bones].concat())
    }

    #[test]
    fn several_bones_share_a_corner() {
        let bones = [at(0.0), at(8.0), at(100.0)];
        for is_precise in [false, true] {
            let moved = |factors, numbers| {
                let (layout, bytes) = corner([1.0, 2.0, 3.0, 9.0], factors, numbers, is_precise);
                corners(layout, &bytes.repeat(2), &bones)
            };
            let expected = |x: f32| Some(vec![Vec3::new(x, 2.0, 3.0); 2]);
            assert_eq!(moved([1.0, 0.0, 0.0, 0.0], [1, 0, 0, 0]), expected(9.0));
            assert_eq!(moved([0.5, 0.25, 0.25, 0.0], [0, 1, 2, 0]), expected(1.0 + 2.0 + 25.0));
            // The last factor is what is left, whatever the file says.
            assert_eq!(moved([0.25, 0.25, 0.25, 0.75], [0, 0, 0, 1]), expected(1.0 + 2.0));
            // Bones without a part in it need not be there.
            assert_eq!(moved([1.0, 0.0, 0.0, 0.0], [0, 7, 7, 7]), expected(1.0));
            assert_eq!(moved([0.5, 0.5, 0.0, 0.0], [0, 7, 0, 0]), None);
        }
        assert_eq!(corners(VertexLayout { bits: 0 }, &[0; 16], &bones), None);
    }
}
