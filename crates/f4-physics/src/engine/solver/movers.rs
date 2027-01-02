//! How motions go on in the rounds of a step.

use glam::{Mat3, Vec3};
use slotmap::SlotMap;

use super::Pace;
use crate::{
    body::TopSpeed,
    engine::{MotionKey, motion::Motion, packed::cut, properties::Properties},
};

/// What the rounds of the solver change, for each motion that is awake.
///
/// What never moves shares the first one, which has no speed, and which nothing can push.
#[derive(Clone, Debug)]
pub struct Movers {
    movers: Vec<Mover>,
    ways: Vec<Way>,
    /// Where the motions of each cell begin.
    firsts: Vec<usize>,
}

/// How a motion moves in a round, and how easily it is pushed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mover {
    /// How fast it should go on in this round, together with its [way](Way) so far.
    pub velocity: Vec3,
    /// The same for how it turns, around its own axes.
    pub spin: Vec3,
    /// One divided by the mass.
    pub inverse_mass: f32,
    /// One divided by the inertia around each of its axes.
    pub inverse_inertia: Vec3,
}

/// What a motion has gone in the rounds before.
///
/// Only a [part](Pace::part) of the speed of each round counts. Contacts look at the sum of all rounds and not at the
/// speed of one, so what one round left too deep is made up for by the next.
#[derive(Clone, Copy, Debug)]
struct Way {
    velocity: Vec3,
    spin: Vec3,
    /// What gravity adds to its velocity in each round.
    fall: Vec3,
    /// How fast it may turn so that no side of it is missed.
    fastest_turn: f32,
    properties: Properties,
}

/// A motion as contacts see it at the beginning of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    /// Its center.
    pub center: Vec3,
    /// How its axes are turned.
    pub axes: Mat3,
    /// How it really moved in the last step.
    pub last_velocity: Vec3,
    /// The same for how it turned, around its own axes.
    pub last_spin: Vec3,
    /// How fast it goes on.
    pub velocity: Vec3,
    /// The same for how it turns.
    pub spin: Vec3,
    /// One divided by the mass.
    pub inverse_mass: f32,
    /// One divided by the inertia around each of its axes.
    pub inverse_inertia: Vec3,
    /// Whether it never moves.
    pub is_fixed: bool,
}

impl End {
    /// What never moves. The origin of the world is its center.
    pub const FIXED: Self = Self {
        center: Vec3::ZERO,
        axes: Mat3::IDENTITY,
        last_velocity: Vec3::ZERO,
        last_spin: Vec3::ZERO,
        velocity: Vec3::ZERO,
        spin: Vec3::ZERO,
        inverse_mass: 0.0,
        inverse_inertia: Vec3::ZERO,
        is_fixed: true,
    };

    /// What moves a body. Without a motion, it never moves.
    pub fn new(motion: Option<&Motion>) -> Self {
        motion.map_or(Self::FIXED, |motion| Self {
            center: motion.center,
            axes: Mat3::from_quat(motion.axes),
            last_velocity: motion.last_velocity,
            last_spin: motion.last_spin,
            velocity: motion.velocity,
            spin: motion.spin,
            inverse_mass: motion.inverse_mass,
            inverse_inertia: motion.inverse_inertia,
            is_fixed: false,
        })
    }

    /// A direction of the world along its axes. What never moves has none, as nothing turns it.
    pub fn along(&self, direction: Vec3) -> Vec3 {
        if self.is_fixed { Vec3::ZERO } else { self.axes.transpose_mul_vec3(direction) }
    }

    /// How fast a point of it moved in the last step because it turned.
    pub fn last_speed_by_turning(&self, point: Vec3) -> Vec3 {
        (self.axes * self.last_spin).cross(point - self.center)
    }
}

impl Movers {
    /// Takes all motions that are awake, by their cells. Gravity pulls at them for the first round.
    pub fn new(cells: &[Vec<MotionKey>], motions: &SlotMap<MotionKey, Motion>, gravity: Vec3, pace: &Pace) -> Self {
        let still = Way {
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            fall: Vec3::ZERO,
            fastest_turn: 0.0,
            properties: Properties::KEYFRAMED,
        };
        let mut all =
            Self { movers: vec![Mover::default()], ways: vec![still], firsts: Vec::with_capacity(cells.len()) };
        for cell in cells {
            all.firsts.push(all.movers.len());
            for motion in cell.iter().map(|key| motions.get(*key)) {
                let Some(motion) = motion else {
                    // Nothing in a cell is gone, but each has to keep its place.
                    all.movers.push(Mover::default());
                    all.ways.push(still);
                    continue;
                };
                let fall = gravity * pace.round * motion.properties.gravity;
                all.movers.push(Mover {
                    velocity: motion.velocity + fall,
                    spin: motion.spin,
                    inverse_mass: motion.inverse_mass,
                    inverse_inertia: motion.inverse_inertia,
                });
                let fastest_turn = cut(motion.largest_turn * pace.steps_a_second);
                all.ways.push(Way { fall, fastest_turn, properties: motion.properties, ..still });
            }
        }
        all
    }

    /// The place of a motion here. What never moves or rests has the first one.
    pub fn place_of(&self, motion: Option<&Motion>) -> usize {
        let place = motion.and_then(|motion| Some(self.firsts.get(usize::from(motion.cell))? + motion.place?));
        place.unwrap_or(0)
    }

    /// Two that something pushes apart or together, by their places.
    pub fn pair(&self, places: [usize; 2]) -> [Mover; 2] {
        places.map(|place| self.movers[place])
    }

    /// Puts both back after they were pushed.
    pub fn set_pair(&mut self, places: [usize; 2], movers: [Mover; 2]) {
        for (place, mover) in places.into_iter().zip(movers) {
            self.movers[place] = mover;
        }
    }

    /// Ends a round that is not the last one: everything goes on a little, and falls for the next round.
    pub(super) fn go_on(&mut self, pace: &Pace) {
        for (mover, way) in self.movers.iter_mut().zip(&mut self.ways).skip(1) {
            let top = way.properties.top_speed;
            let velocity = way.calmed(mover.velocity - way.velocity, pace);
            let velocity = clamped(velocity, top.linear);
            let spin = clamped(mover.spin - way.spin, top.angular.min(way.fastest_turn));
            way.velocity += velocity * pace.part;
            way.spin += spin * pace.part;
            mover.velocity = way.velocity + velocity + way.fall;
            mover.spin = spin + way.spin;
        }
    }

    /// Ends the last round: the motion goes as far as all rounds together let it, and keeps the speed of the last one.
    pub(super) fn finish(&self, motion: &mut Motion, pace: &Pace) {
        let place = self.place_of(Some(motion));
        let (mover, way) = (&self.movers[place], &self.ways[place]);
        let TopSpeed { linear: top, angular: top_turn } = way.properties.top_speed;

        let spin = mover.spin - way.spin;
        let turning = spin.length();
        // What may not turn as fast as it would is slowed down as a whole.
        let slowed = if turning > top_turn.min(way.fastest_turn) { (way.fastest_turn / turning).min(1.0) } else { 1.0 };
        let spin = clamped(spin, top_turn.min(way.fastest_turn));
        let velocity = clamped(way.calmed(mover.velocity - way.velocity, pace), top);

        let velocity_of_step = (way.velocity + velocity * pace.part) * pace.share;
        let spin_of_step = (way.spin + spin * pace.part) * pace.share;
        let left = |damping: f32| 1.0 - (damping * pace.seconds).min(1.0);
        let gone = motion.within_limits(velocity_of_step, slowed, pace);
        motion.velocity = velocity * left(way.properties.damping.linear);
        motion.spin = spin * left(way.properties.damping.angular);

        (motion.center, motion.axes) = motion.after(pace.seconds, gone, spin_of_step);
        (motion.last_velocity, motion.last_spin) = (gone, spin_of_step);
        motion.expected_velocity = Vec3::ZERO;
        motion.gone = 1.0;
    }
}

impl Way {
    /// Slows down what hardly moves, so that it does not tremble.
    fn calmed(&self, velocity: Vec3, pace: &Pace) -> Vec3 {
        let speed = velocity.length();
        if speed > self.properties.calm_speed || speed == 0.0 {
            return velocity;
        }
        velocity / speed * (speed - (self.properties.calming * pace.round).min(speed))
    }
}

impl Motion {
    /// What is left of the velocity with which it would go if it may not be [pushed](Motion::longest_push) so far, or
    /// turned too fast. `slowed` is the part that is left because of that.
    ///
    /// It may always go as fast as before, or as something has [announced](Motion::expected_velocity).
    fn within_limits(&self, velocity: Vec3, slowed: f32, pace: &Pace) -> Vec3 {
        if self.longest_push >= Self::NO_LIMIT && slowed >= 1.0 {
            return velocity;
        }
        let push = Vec3::splat(self.longest_push * pace.steps_a_second);
        let [lowest, highest] = [
            self.velocity.min(Vec3::ZERO).min(self.expected_velocity) - push,
            self.velocity.max(Vec3::ZERO).max(self.expected_velocity) + push,
        ];
        (velocity * slowed).min(highest).max(lowest)
    }
}

/// Shortens a speed to the highest that is allowed. What is no number becomes 0.
fn clamped(speed: Vec3, top: f32) -> Vec3 {
    let length = speed.length();
    if length <= top {
        return speed;
    }
    if !length.is_finite() {
        return Vec3::ZERO;
    }
    speed * (top / length)
}
