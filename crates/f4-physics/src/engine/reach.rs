//! Which cells a body can come into during a step.

use glam::Vec3;

use super::{
    body::{Body, Drift, Place},
    motion::Motion,
};
use crate::shape::Bounds;

/// How far around each body things are noticed, in meters. Two bodies share it.
pub const TOLERANCE: f32 = 0.05;

/// The box that a body can come into during a step, and the longest way of any of its points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// The box.
    pub bounds: Bounds,
    /// The way, in steps of [`Drift::reach`].
    pub way: u16,
}

/// Makes up for rounding.
const A_LITTLE_MORE: f32 = 1.01;

/// How far any point of a body can come in some seconds as it turns, with the margin of the body or a larger one.
pub fn way_by_turning(body: &Body, motion: &Motion, seconds: f32, margin: f32) -> f32 {
    // No point of it gets farther by turning than it is away from the center.
    let angle = (motion.spin.length() * A_LITTLE_MORE * seconds).min(1.0);
    angle * body.radius + body.margin.max(margin)
}

/// What a body can reach in some seconds with the speed of its motion.
///
/// `bounds_at` is the box around its shape at a place.
pub fn of_motion(body: &Body, motion: &Motion, seconds: f32, bounds_at: impl Fn(&Place) -> Bounds) -> Reach {
    /// From here on, a body has turned so much that its box is made from where it will be.
    const TURNED: u8 = 18;

    let margin = TOLERANCE * 0.5;
    let now = bounds_at(&body.place);
    let speed = (motion.velocity.length() * A_LITTLE_MORE).max(motion.expected_velocity.length());
    let by_turning = way_by_turning(body, motion, seconds, margin);
    let way = Drift::steps(by_turning + speed * seconds);

    let care = body.quality.care();
    if care.looks_at_next_place && !care.welds_neighbors && body.drift.turned > TURNED {
        let (center, axes) = motion.after(seconds, motion.velocity, motion.spin);
        let next = bounds_at(&body.place_at(center, axes));
        return Reach { bounds: now.with(next).grown(body.margin.max(margin)), way };
    }
    let ways = [Vec3::ZERO, motion.velocity * seconds, motion.expected_velocity * seconds];
    let ways = Bounds::around(ways).grown(by_turning);
    Reach { bounds: Bounds { min: now.min + ways.min, max: now.max + ways.max }, way }
}
