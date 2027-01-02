//! What both kinds of walkers are measured with.

use f4_core::random::Random;
use f4_physics::{Filter, Layers, METER, Shape};
use glam::{Quat, Vec3};

use crate::both::Sample;

/// What they collide with. All layers see each other here.
pub const FILTER: Filter = Filter { layer: Layers::CHARACTER, part: 0, group: 9999, is_linked: false, is_off: false };

/// Somebody of the size of a grown person, whose feet are at the origin.
pub fn person() -> Shape {
    let [low, high] = [0.35, 1.45].map(|height| Vec3::Z * height * METER);
    Shape::Capsule { ends: [low, high], radius: 0.35 * METER }
}

pub fn ball() -> Shape {
    Shape::Sphere { center: Vec3::Z * 0.4 * METER, radius: 0.4 * METER }
}

/// A place above the surface of a mesh that was turned, in meters.
pub fn above(sample: &Sample, rotation: Quat, random: &mut Random) -> Vec3 {
    let Shape::Mesh(mesh) = &*sample.ours.bodies[0].shape else { return Vec3::Z };
    if mesh.triangles.is_empty() {
        return Vec3::Z;
    }
    let triangle = mesh.triangles[random.below(mesh.triangles.len() as u32) as usize];
    let middle = triangle.corners.map(|corner| mesh.points[corner as usize]).iter().sum::<Vec3>() / 3.0;
    rotation * middle / METER + Vec3::Z * 0.5
}

/// The value that so many parts of all are below.
pub fn part(values: &mut [f32], part: f32) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get((values.len() as f32 * part) as usize).copied().unwrap_or(0.0)
}
