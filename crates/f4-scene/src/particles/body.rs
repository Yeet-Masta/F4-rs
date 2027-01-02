//! The skin of people and creatures as a place where particles come from, such as fire on somebody who burns.

use std::sync::Arc;

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::shape::{TriShape, VertexLayout, VertexPart};
use glam::Vec3;
use half::f16;

use super::emit::{Choice, anywhere};
use crate::mesh::Part;

/// The shapes of somebody, or of a thing, from which particles of magic can come.
///
/// What is the same in each picture is here, and [`BodyPose`] has the rest.
#[derive(Clone, Debug)]
pub struct Body {
    shapes: Vec<Shape>,
    /// Which shape to take.
    choice: Choice<usize>,
}

/// Where a [`Body`] is now.
#[derive(Clone, Debug, Default)]
pub struct BodyPose {
    /// Where its root is.
    pub root: Transform,
    /// The places of its shapes, in their order.
    pub shapes: Vec<ShapePose>,
}

/// Where a shape of a [`Body`] is now.
#[derive(Clone, Debug, Default)]
pub struct ShapePose {
    /// Its place, if it has no bones.
    pub place: Transform,
    /// The places that bones give to what they move, as in [`Part::bones`]. Empty if there are no bones.
    pub bones: Vec<Transform>,
}

#[derive(Clone, Debug)]
struct Shape {
    corners: Vec<Corner>,
    triangles: Choice<[u16; 3]>,
}

#[derive(Clone, Copy, Debug)]
struct Corner {
    position: Vec3,
    /// Where the surface faces.
    normal: Vec3,
    /// The bones that move it, and how much.
    bones: [(u8, f32); 4],
}

impl Body {
    /// From parts of a mesh, and how large it is in the world. Those without places or directions for their corners make
    /// no particles.
    ///
    /// Larger triangles make more particles, by how large they are before bones move them.
    pub fn new(parts: &[Part<'_>], scale: f32) -> Self {
        let shape = |part: &Part<'_>| Shape::new(part.shape, part.place.in_mesh().scale * scale);
        let shapes: Vec<_> = parts.iter().map(shape).collect();
        let choice = Choice::new(shapes.iter().enumerate().map(|(index, shape)| (shape.triangles.weight, index)));
        Self { shapes, choice }
    }

    /// Factor for how many particles there are and for how large they are, for effects that go by the size of the body.
    pub fn amount(&self) -> f32 {
        /// A surface of this size, in square units, counts as 1. Triangles count twice, as the original forgets to halve
        /// the area of each.
        const PART_OF_SURFACE: f32 = 0.000_04;
        (self.choice.weight * PART_OF_SURFACE).powf(0.33333)
    }
}

impl Shape {
    fn new(shape: &TriShape, scale: f32) -> Self {
        let corners = corners(shape).unwrap_or_default();
        let size = |&triangle: &[u16; 3]| {
            let [a, b, c] = triangle.map(|corner| corners.get(usize::from(corner)).map(|corner| corner.position));
            let (a, b, c) = (a?, b?, c?);
            Some(((b - a).cross(c - a).length() * scale, triangle))
        };
        let triangles = Choice::new(shape.triangles.iter().filter_map(size));
        Self { corners, triangles }
    }
}

/// Reads the corners of a shape, if they have what particles need.
fn corners(shape: &TriShape) -> Option<Vec<Corner>> {
    let layout = shape.geometry.layout;
    let (position, normal) = (layout.offset(VertexPart::Position)?, layout.offset(VertexPart::Normal)?);
    let bones = layout.offset(VertexPart::Bones);
    shape
        .vertices
        .chunks_exact(layout.size().max(1))
        .map(|vertex| {
            Some(Corner {
                position: position_in(vertex.get(position..)?, layout)?,
                normal: Vec3::from_array(vertex.get(normal..)?.first_chunk::<3>()?.map(direction)),
                bones: bones.map_or(Some([(0, 0.0); 4]), |at| bones_in(vertex.get(at..)?))?,
            })
        })
        .collect()
}

fn position_in(bytes: &[u8], layout: VertexLayout) -> Option<Vec3> {
    let number = |index: usize| {
        if layout.has_full_precision() {
            Some(f32::from_le_bytes(*bytes.get(index * 4..)?.first_chunk()?))
        } else {
            half_in(bytes, index)
        }
    };
    Some(Vec3::new(number(0)?, number(1)?, number(2)?))
}

/// A part of a direction, which is stored in a byte.
fn direction(byte: u8) -> f32 {
    f32::from(byte) * (2.0 / 255.0) - 1.0
}

/// Three weights and then four numbers of bones, as the last weight is what the others leave.
fn bones_in(bytes: &[u8]) -> Option<[(u8, f32); 4]> {
    const NUMBERS: usize = 8;
    let &[a, b, c, d] = bytes.get(NUMBERS..)?.first_chunk()?;
    let (first, second, third) = (half_in(bytes, 0)?, half_in(bytes, 1)?, half_in(bytes, 2)?);
    Some([(a, first), (b, second), (c, third), (d, 1.0 - (first + second + third))])
}

fn half_in(bytes: &[u8], index: usize) -> Option<f32> {
    Some(f16::from_le_bytes(*bytes.get(index * 2..)?.first_chunk()?).to_f32())
}

impl Corner {
    /// Where its bones have it. Those after one that does not count do not count either.
    fn moved(&self, bones: &[Transform]) -> Vec3 {
        let counting = self.bones.iter().take_while(|(_, weight)| *weight != 0.0);
        let moved =
            counting.filter_map(|&(bone, weight)| Some(bones.get(usize::from(bone))?.point(self.position) * weight));
        moved.sum()
    }
}

/// Where the particles of one emitter come from on a [`Body`].
#[derive(Clone, Debug)]
pub struct BodySurface {
    /// The body.
    pub body: Arc<Body>,
    /// Where it is now.
    pub pose: Arc<BodyPose>,
    /// From the world to the space of the particles.
    pub to_particles: Transform,
    /// Whether particles fly off at a right angle to the surface.
    pub along_normals: bool,
}

impl BodySurface {
    /// Where a particle starts, and how fast, if it is to have this speed.
    ///
    /// The original does not turn the directions of a skin with the bones, so they are those from before bones move it.
    pub fn start(&self, velocity: Vec3, random: &mut Random) -> Option<(Vec3, Vec3)> {
        let index = self.body.choice.pick(random)?;
        let (shape, pose) = (&self.body.shapes[index], self.pose.shapes.get(index)?);
        let triangle = shape.triangles.pick(random)?;
        let [a, b, c] = triangle.map(|corner| shape.corners.get(usize::from(corner)));
        let corners = [a?, b?, c?];
        let normal = corners.iter().map(|corner| corner.normal).sum::<Vec3>().normalize_or_zero();
        let (places, normal) = if pose.bones.is_empty() {
            (corners.map(|corner| pose.place.point(corner.position)), pose.place.rotation * normal)
        } else {
            (corners.map(|corner| corner.moved(&pose.bones)), normal)
        };
        let velocity = if self.along_normals { normal * velocity.length() } else { velocity };
        let position = anywhere(places, random);
        Some((self.to_particles.point(position), self.to_particles.rotation * velocity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vertex with half floats for its place, a byte for each part of its direction, and its bones.
    fn vertex(place: [f32; 3], weights: [f32; 3], bones: [u8; 4]) -> Vec<u8> {
        let half = |number: f32| f16::from_f32(number).to_le_bytes();
        let mut bytes = place.map(half).concat();
        bytes.extend([0, 0, 255, 0]);
        bytes.extend(weights.map(half).concat());
        bytes.extend([0, 0]);
        bytes.extend(bones);
        bytes
    }

    #[test]
    fn corners_follow_their_bones() {
        let bytes = vertex([1.0, 2.0, 3.0], [0.5, 0.25, 0.0], [1, 0, 1, 0]);
        let bones = bones_in(&bytes[10..]).unwrap();
        assert_eq!(bones, [(1, 0.5), (0, 0.25), (1, 0.0), (0, 0.25)]);
        let layout = VertexLayout { bits: 0 };
        let corner = Corner { position: position_in(&bytes, layout).unwrap(), normal: Vec3::Z, bones };
        let moved_by = |x: f32| Transform { translation: Vec3::X * x, ..Transform::IDENTITY };
        // The last one does not count, as it comes after one that does not: 0.5 * (1 + 20) + 0.25 * (1 + 100).
        let moved = corner.moved(&[moved_by(100.0), moved_by(20.0)]);
        assert_eq!(moved, Vec3::new(35.75, 1.5, 2.25));
        assert_eq!([0, 255].map(direction), [-1.0, 1.0]);
    }

    #[test]
    fn large_bodies_have_more_particles() {
        let amount = |weight: f32| {
            let body = Body { shapes: Vec::new(), choice: Choice::new([(weight, 0)]) };
            body.amount()
        };
        assert!((amount(25_000.0) - 1.0).abs() < 1e-4);
        assert!((amount(200_000.0) - 2.0).abs() < 1e-3);
    }
}
