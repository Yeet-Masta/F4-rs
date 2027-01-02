//! Questions about places on land.

use f4_core::maths::Sphere;
use glam::{Vec2, Vec3};

use super::Ground;

/// Whether a point lies within an area, or on its border. `point` counts from the middle of a square of land.
pub fn is_within(square: [i32; 2], point: Vec2, [least, greatest]: [Vec2; 2]) -> bool {
    const SIDE: i32 = 4096;
    const TO_MIDDLE: f32 = 2048.0;
    let corner = square.map(|place| place.wrapping_mul(SIDE) as f32);
    let place = Vec2::from(corner) + TO_MIDDLE + point;
    place.cmpge(least).all() && place.cmple(greatest).all()
}

/// The quarters of a land that a sphere touches, by their places. The sphere counts from the same point as the corners
/// of the quarters.
pub fn touched<'a>(grounds: &'a [Ground], sphere: Sphere) -> impl Iterator<Item = (usize, &'a Ground)> {
    grounds.iter().enumerate().filter(move |(_, ground)| sphere.meets(Vec3::ZERO, ground.bound, Vec3::ZERO, 0.0))
}
