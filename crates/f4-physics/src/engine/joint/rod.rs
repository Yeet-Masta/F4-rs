//! Two points that are kept at a distance, as by a rod or a rope.

use glam::Vec3;

use super::{Pair, three::Ends};
use crate::engine::{
    joint::parts::Ties,
    solver::{Pace, Speed},
};

/// Keeps two points at a distance.
#[derive(Clone, Copy, Debug)]
pub struct Rod {
    ends: Ends,
    /// The points, from the centers of their bodies, along the axes of these.
    arms: [Vec3; 2],
    /// The smallest and the largest distance, in meters.
    lengths: (f32, f32),
    /// How hard it pushed so far.
    pub impulse: f32,
}

impl Rod {
    pub fn new(ties: &Ties, lengths: (f32, f32)) -> Self {
        Self { ends: Ends::new(ties), arms: ties.arms(), lengths, impulse: 0.0 }
    }

    /// Pushes both so that the distance is right at the end of the round.
    pub fn solve(&mut self, pair: &mut Pair, before: &[Speed; 2], pace: &Pace) {
        let [first, second] = self.ends.after(pair, before, pace);
        let arms = [first.axes * self.arms[0], second.axes * self.arms[1]];
        let apart = first.center + arms[0] - (second.center + arms[1]);
        let length = apart.length();
        let direction = if length > 0.0 { apart / length } else { Vec3::X };
        let (shortest, longest) = self.lengths;
        let missing = length.min(longest).max(shortest) - length;
        if missing == 0.0 {
            return;
        }
        let turns = arms.map(|arm| arm.cross(direction));
        let [one, other] = pair;
        // The original multiplies turns around the axes of the world with the inertia around those of the body, so a rod
        // at a long body pushes a little too hard or too softly.
        let give = turns[0] * turns[0] * one.inverse_inertia + turns[1] * turns[1] * other.inverse_inertia;
        let give = give.element_sum() + (one.inverse_mass + other.inverse_mass).max(f32::EPSILON * f32::EPSILON);
        let impulse = pace.push_back * missing / give * Pace::DAMPING;
        one.velocity += direction * (impulse * one.inverse_mass);
        other.velocity -= direction * (impulse * other.inverse_mass);
        one.spin += first.axes.transpose() * turns[0] * impulse * one.inverse_inertia;
        other.spin -= second.axes.transpose() * turns[1] * impulse * other.inverse_inertia;
        self.impulse += impulse;
    }
}
