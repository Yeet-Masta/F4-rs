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

/// How fast a motion goes and turns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed {
    /// How fast its center goes.
    pub velocity: Vec3,
    /// How it turns, around its own axes.
    pub spin: Vec3,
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

    /// How all of them are now, by their places here. What never moves is the first one.
    pub(in crate::engine) fn ends(cells: &[Vec<MotionKey>], motions: &SlotMap<MotionKey, Motion>) -> Vec<End> {
        let awake = cells.iter().flatten().map(|key| End::new(motions.get(*key)));
        std::iter::once(End::FIXED).chain(awake).collect()
    }

    /// The place of a motion here. What never moves or rests has the first one.
    pub fn place_of(&self, motion: Option<&Motion>) -> usize {
        motion.and_then(|motion| Some(self.place_in(motion.cell, motion.place?))).unwrap_or(0)
    }

    /// The same for a motion that is known by its cell and its place there.
    pub fn place_in(&self, cell: u8, place: usize) -> usize {
        self.firsts.get(usize::from(cell)).map_or(0, |first| first + place)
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

    /// What the [speeds](Mover) of two have from the rounds before, by their places.
    pub fn before(&self, places: [usize; 2]) -> [Speed; 2] {
        places.map(|place| {
            let Way { velocity, spin, .. } = self.ways[place];
            Speed { velocity, spin }
        })
    }

    /// How fast two really went in all rounds together, after the last one.
    pub fn speed_of_step(&self, places: [usize; 2], pace: &Pace) -> [Speed; 2] {
        places.map(|place| {
            let (mover, way) = (&self.movers[place], &self.ways[place]);
            let all = |before: Vec3, now: Vec3| (before + (now - before) * pace.part) * pace.share;
            Speed { velocity: all(way.velocity, mover.velocity), spin: all(way.spin, mover.spin) }
        })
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

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::*;
    use crate::{body::Damping, engine::weight::Weight};

    const SECONDS: f32 = 1.0 / 60.0;

    /// A motion of 1 kg that nothing holds and nothing pulls at, and how it goes on for a step.
    fn after_a_step(change: impl FnOnce(&mut Motion)) -> Motion {
        let weight = Weight { kilograms: 1.0, center: Vec3::ZERO, inertia: Vec3::ONE, axes: Quat::IDENTITY };
        let properties = Properties { gravity: 0.0, ..Properties::MOVING };
        let mut motion = Motion::new(&weight, properties);
        motion.place = Some(0);
        change(&mut motion);
        let mut motions = SlotMap::with_key();
        let key = motions.insert(motion);
        let pace = Pace::new(SECONDS);
        let mut movers = Movers::new(&[vec![key]], &motions, Vec3::ZERO, &pace);
        for _ in 1..pace.rounds {
            movers.go_on(&pace);
        }
        movers.finish(&mut motions[key], &pace);
        motions.remove(key).unwrap()
    }

    #[test]
    fn nothing_is_faster_than_it_may_be() {
        let motion = after_a_step(|motion| {
            motion.velocity = Vec3::new(0.0, 300.0, 400.0);
            motion.spin = Vec3::X * 500.0;
        });
        assert!(motion.velocity.abs_diff_eq(Vec3::new(0.0, 120.0, 160.0), 1e-3), "{motion:?}");
        assert!(motion.last_velocity.abs_diff_eq(motion.velocity, 1e-3) && (motion.spin.x - 100.0).abs() < 1e-3);
        let motion = after_a_step(|motion| motion.velocity = Vec3::new(1.0, f32::NAN, 0.0));
        assert_eq!((motion.velocity, motion.center), (Vec3::ZERO, Vec3::ZERO));
    }

    #[test]
    fn speed_gets_less_by_its_damping() {
        let motion = after_a_step(|motion| {
            (motion.velocity, motion.spin) = (Vec3::X * 2.0, Vec3::Y);
            motion.properties.damping = Damping { linear: 6.0, angular: 100.0 };
        });
        // It has still gone the whole way in this step.
        assert!((motion.center.x - 2.0 * SECONDS).abs() < 1e-6 && (motion.velocity.x - 1.8).abs() < 1e-6, "{motion:?}");
        assert_eq!(motion.spin, Vec3::ZERO);
    }

    #[test]
    fn what_hardly_moves_is_calmed() {
        let slow = |speed: f32| {
            after_a_step(|motion| {
                motion.velocity = Vec3::X * speed;
                (motion.properties.calm_speed, motion.properties.calming) = (0.17, 0.6);
            })
            .velocity
            .x
        };
        // A hundredth of a meter a second goes in a step.
        assert!((slow(0.1) - 0.09).abs() < 1e-6 && slow(0.005).abs() < 1e-6 && (slow(0.2) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn nothing_turns_farther_than_it_may() {
        let motion = after_a_step(|motion| {
            motion.spin = Vec3::Z * 12.0;
            motion.largest_turn = 0.1;
        });
        // That is 6 radians a second, rounded down to 8 bits.
        assert_eq!((motion.last_spin, motion.spin), (Vec3::Z * 5.968_75, Vec3::Z * 5.968_75));
        // If a push in the last round wants more, its way is cut by as much. But it may always go as fast as before.
        let slowed = motion.within_limits(Vec3::new(2.0, 0.0, 0.0), 0.5, &Pace::new(SECONDS));
        assert_eq!(slowed, Vec3::X);
    }

    #[test]
    fn what_may_not_be_pushed_so_far_keeps_its_speed() {
        // Nothing pushes here, so the limit is met by going on. What was announced is allowed, and forgotten after that.
        let motion = after_a_step(|motion| {
            motion.velocity = Vec3::X * 2.0;
            motion.longest_push = 0.01;
            motion.expected_velocity = Vec3::Y * 5.0;
        });
        assert!((motion.last_velocity - Vec3::X * 2.0).length() < 1e-5, "{motion:?}");
        assert_eq!(motion.expected_velocity, Vec3::ZERO);
        let limits = Motion { velocity: Vec3::X * 2.0, longest_push: 0.01, ..motion };
        let pushed = limits.within_limits(Vec3::new(9.0, -9.0, 0.3), 1.0, &Pace::new(SECONDS));
        assert!(pushed.abs_diff_eq(Vec3::new(2.6, -0.6, 0.3), 1e-5), "{pushed}");
    }
}
