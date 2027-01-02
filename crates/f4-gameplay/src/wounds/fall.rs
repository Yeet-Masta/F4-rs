//! How a body lies down and goes with its bones. [`Falls`](f4_ai::movement::body::fall::Falls) says what a fall costs.

use f4_core::maths;
use glam::Vec3;

/// How fast parts of a ragdoll move, in meters per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// The head, if it has a body of its own in physics.
    pub head: f32,
    /// The first part of the body that physics knows.
    pub root: f32,
}

impl Motion {
    /// Whether somebody lies still enough to get up. In water, more counts as still.
    pub fn is_rest(&self, is_in_water: bool) -> bool {
        /// Squares of speeds.
        const STILL: f32 = 0.025;
        const STILL_IN_WATER: f32 = 0.15;

        let fastest = (self.head * self.head).max(self.root * self.root);
        fastest < if is_in_water { STILL_IN_WATER } else { STILL }
    }
}

/// Turns the way that the bones have gone in a frame by the angle of somebody, so that it holds in the world.
///
/// It turns against the clock as seen from above, while headings go with it, as in the original.
pub fn turn_movement(way: Vec3, angle: f32) -> Vec3 {
    maths::rotation::from_axis(Vec3::NEG_Z, angle) * way
}
