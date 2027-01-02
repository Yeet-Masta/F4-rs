//! Somebody as they would be without the corrections of an animation.
//!
//! While an animation is corrected, the body is moved beside what its legs do. Who chooses the next animation, or looks at
//! the path, wants to know how it moves without that.

use f4_core::maths::{
    AngleOrder,
    rotation::{from_angles, to_angles},
};
use glam::{Mat3, Vec3};

use crate::walk::Body;

/// What a correction does to somebody now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Correcting {
    /// How far they have been turned by now, as angles about each axis.
    pub angles: Vec3,
    /// How far they have been moved, seen from where they would be.
    pub translation: Vec3,
    /// How fast they are moved.
    pub velocity: Vec3,
    /// How fast they are turned, in radians per second.
    pub turn: f32,
}

impl Correcting {
    /// How far somebody has been turned to the side.
    fn level(&self) -> Mat3 {
        from_angles(AngleOrder::Zxy, Vec3::new(0.0, 0.0, self.angles.z))
    }
}

/// Somebody without a correction. That is who chooses an animation.
pub fn uncorrected(body: &Body, correcting: &Correcting) -> Body {
    let mut seen = without_turn(body, correcting);
    seen.position = correcting.level().transpose() * (body.position - correcting.translation);
    let movement = from_angles(AngleOrder::Zxy, body.motion.direction);
    seen.motion.direction = to_angles(AngleOrder::Zxy, &(correcting.level() * movement));
    seen
}

/// Somebody without a correction, at the closest place of their path if there is one. That is who follows it.
///
/// They seem to move where their body points, and not where they go.
pub fn on_path(body: &Body, correcting: &Correcting, closest: Option<Vec3>) -> Body {
    let mut seen = without_turn(body, correcting);
    seen.position = closest.unwrap_or(body.position);
    let rotation = from_angles(AngleOrder::Zxy, body.angles);
    seen.motion.direction = to_angles(AngleOrder::Zxy, &(correcting.level() * rotation));
    seen.turn.z -= correcting.turn;
    seen
}

/// Somebody who stands and moves as without a correction.
fn without_turn(body: &Body, correcting: &Correcting) -> Body {
    let mut seen = *body;
    let rotation = from_angles(AngleOrder::Zxy, body.angles);
    let turned = from_angles(AngleOrder::Zxy, correcting.angles);
    seen.angles = to_angles(AngleOrder::Zxy, &(turned.transpose() * rotation));
    let way = from_angles(AngleOrder::Zxy, body.motion.direction) * Vec3::Y;
    seen.motion.speed = (way * body.motion.speed - correcting.velocity).length();
    seen
}
