//! Parts that hold three directions at once.

use glam::{Mat3, Quat, Vec3};

use super::{Pair, parts::Ties};
use crate::engine::solver::{End, Mover, Pace, Speed};

/// Where two motions are at the beginning of a step.
#[derive(Clone, Copy, Debug)]
pub struct Ends([(Vec3, Quat); 2]);

/// Where a motion will be.
#[derive(Clone, Copy, Debug)]
pub struct Later {
    pub center: Vec3,
    /// How its axes are turned.
    pub turned: Quat,
    /// The same as a matrix.
    pub axes: Mat3,
}

impl Ends {
    pub fn new(ties: &Ties) -> Self {
        Self(ties.ends.map(|End { center, axes, .. }| (center, Quat::from_mat3(&axes))))
    }

    /// Where both are at the end of this round if nothing else pushes them.
    pub fn after(&self, pair: &Pair, before: &[Speed; 2], pace: &Pace) -> [Later; 2] {
        // Of the rounds before, only a part is in the sum of all speeds.
        let missing = pace.part.recip() - 1.0;
        [0, 1].map(|at| {
            let (center, axes) = self.0[at];
            let velocity = pair[at].velocity + before[at].velocity * missing;
            let spin = (pair[at].spin + before[at].spin * missing) * (pace.round * 0.5);
            let turned = (axes * Quat::from_vec4(spin.extend(1.0))).normalize();
            Later { center: center + velocity * pace.round, turned, axes: Mat3::from_quat(turned) }
        })
    }
}

/// Keeps a point of one body at a point of the other.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    ends: Ends,
    /// The points, from the centers of their bodies, along the axes of these.
    arms: [Vec3; 2],
    /// How hard it pushed so far.
    pub impulse: Vec3,
}

impl Ball {
    pub fn new(ties: &Ties) -> Self {
        Self { ends: Ends::new(ties), arms: ties.arms(), impulse: Vec3::ZERO }
    }

    /// Pushes both so that the points are together at the end of the round.
    pub fn solve(&mut self, pair: &mut Pair, before: &[Speed; 2], pace: &Pace) {
        let later = self.ends.after(pair, before, pace);
        let arms = [0, 1].map(|at| later[at].axes * self.arms[at]);
        let apart = (arms[1] - arms[0]) + (later[1].center - later[0].center);
        let turns = [0, 1].map(|at| {
            let turn = |direction| later[at].axes.transpose() * arms[at].cross(direction);
            Mat3::from_cols(turn(Vec3::X), turn(Vec3::Y), turn(Vec3::Z))
        });
        let [first, second] = pair;
        let moved = Mat3::from_diagonal(Vec3::splat(first.inverse_mass + second.inverse_mass));
        let impulse = against(apart * pace.push_back, give(&turns, [first, second]) + moved);
        first.velocity += impulse * first.inverse_mass;
        second.velocity -= impulse * second.inverse_mass;
        first.spin += turns[0] * impulse * first.inverse_inertia;
        second.spin -= turns[1] * impulse * second.inverse_inertia;
        self.impulse += impulse;
    }
}

/// Keeps both bodies turned alike.
#[derive(Clone, Copy, Debug)]
pub struct Weld {
    ends: Ends,
    /// How the frame of the joint is turned in each, seen from the axes of their mass.
    frames: [Quat; 2],
    /// How hard it turned them so far.
    pub impulse: Vec3,
}

impl Weld {
    pub fn new(ties: &Ties) -> Self {
        let frame = |at: usize| Quat::from_mat3(&(ties.ends[at].axes.transpose() * ties.frames[at].rotation));
        Self { ends: Ends::new(ties), frames: [0, 1].map(frame), impulse: Vec3::ZERO }
    }

    /// Turns both so that their frames are the same at the end of the round.
    pub fn solve(&mut self, pair: &mut Pair, before: &[Speed; 2], pace: &Pace) {
        let later = self.ends.after(pair, before, pace);
        let [one, other] = [0, 1].map(|at| later[at].turned * self.frames[at]);
        let apart = one.conjugate() * other;
        let error = apart.xyz();
        // How much the quaternion between both changes if one of them turns.
        let cross = Mat3::from_cols(error.cross(Vec3::X), error.cross(Vec3::Y), error.cross(Vec3::Z));
        let upright = Mat3::from_diagonal(Vec3::splat(apart.w));
        let turns = [
            Mat3::from_quat(self.frames[0]) * (upright + cross) * -0.5,
            Mat3::from_quat(self.frames[1]) * (upright - cross) * 0.5,
        ];
        let [first, second] = pair;
        let impulse = against(error * -pace.push_back, give(&turns, [first, second]));
        first.spin += turns[0] * impulse * first.inverse_inertia;
        second.spin += turns[1] * impulse * second.inverse_inertia;
        self.impulse += impulse;
    }
}

/// How much pushes of 1 in each of three directions turn both bodies, in each of these directions. `turns` has for each
/// body how they turn it around its own axes.
fn give(turns: &[Mat3; 2], movers: [&Mover; 2]) -> Mat3 {
    let [first, second] = [0, 1].map(|at| {
        let scaled = Mat3::from_diagonal(movers[at].inverse_inertia) * turns[at];
        turns[at].transpose() * scaled
    });
    first + second
}

/// How hard to push to change the speed by so much, or not at all if nothing gives way.
fn against(speed: Vec3, give: Mat3) -> Vec3 {
    // What is heavy gives way so little that the determinant would be too small for 32 bits.
    let scale = give.x_axis.x.recip().clamp(1.0, 1e18);
    let give = give * scale;
    if give.determinant().abs() <= f32::MIN_POSITIVE { Vec3::ZERO } else { give.inverse() * speed * scale }
}
