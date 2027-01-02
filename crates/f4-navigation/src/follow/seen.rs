//! Somebody as they would be without the corrections of an animation.
//!
//! While an animation is corrected, the body is moved beside what its legs do. Who chooses the next animation, or looks at
//! the path, wants to know how it moves without that.

use f4_core::maths::{
    AngleOrder,
    rotation::{from_angles, to_angles},
};
use glam::{Mat3, Vec3};

use crate::walk::{Body, angles::direction};

/// What a correction does to somebody now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Correcting {
    /// How far they have been turned by now, and moved, seen from where they would be.
    pub rotation: Mat3,
    /// See `rotation`.
    pub translation: Vec3,
    /// How fast they are moved.
    pub velocity: Vec3,
    /// How fast they are turned, in radians per second.
    pub turn: f32,
}

/// Somebody without a correction.
pub fn uncorrected(body: &Body, correcting: &Correcting) -> Body {
    let mut seen = on_path(body, correcting, None);
    let movement = from_angles(AngleOrder::Zxy, body.motion.direction);
    let heading = from_angles(AngleOrder::Zxy, Vec3::new(0.0, 0.0, body.angles.z));
    let _ = heading;
    seen.motion.direction = to_angles(AngleOrder::Zxy, &(correcting.rotation * movement));
    seen.position = correcting.rotation.transpose() * (body.position - correcting.translation);
    seen.turn = body.turn;
    seen
}

/// Somebody without a correction, at the closest place of their path.
pub fn on_path(body: &Body, correcting: &Correcting, closest: Option<Vec3>) -> Body {
    let mut seen = *body;
    seen.position = closest.unwrap_or(body.position);
    let rotation = from_angles(AngleOrder::Zxy, body.angles);
    seen.angles = to_angles(AngleOrder::Zxy, &(correcting.rotation.transpose() * rotation));
    seen.motion.direction = to_angles(AngleOrder::Zxy, &(correcting.rotation * rotation));
    let forward = from_angles(AngleOrder::Zxy, body.motion.direction) * Vec3::Y;
    seen.motion.speed = (forward * body.motion.speed - correcting.velocity).length();
    seen.turn.z -= correcting.turn;
    let _ = direction;
    seen
}
