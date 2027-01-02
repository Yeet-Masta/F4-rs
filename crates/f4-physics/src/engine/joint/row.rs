//! Pushes along or around one axis.

use glam::Vec3;

use super::{Memory, Pair, motor};
use crate::engine::solver::{
    End, Mover, Pace, Speed,
    rows::{Arms, arms_around, arms_at, push},
};

/// What pushes two bodies along or around one axis.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// Where the first one is pushed, and the second one against it. What only turns them has none.
    direction: Vec3,
    arms: Arms,
    /// How hard both have to be pushed to change their speed by 1.
    mass: f32,
    /// How fast the first one should go.
    wanted: f32,
    rule: Rule,
    /// How softly it pushes. Without it, it takes away at once what is wrong.
    softness: Option<Softness>,
    remembers: Option<Remembers>,
    /// How hard it pushed so far.
    pub impulse: f32,
    /// Which part of the push of the last round was allowed.
    used: f32,
}

/// How hard a row may push.
#[derive(Clone, Copy, Debug)]
pub enum Rule {
    /// As hard as it has to.
    Lock,
    /// Up to an impulse in each round.
    Rub(f32),
    /// Only if the speed would be lower than the first or higher than the second one, seen from what is wanted.
    Limit(f32, f32),
    /// Up to an impulse in each round, to go with a speed.
    Drive(f32, f32),
}

/// Which part of what is wrong is taken away in a round.
#[derive(Clone, Copy, Debug)]
pub struct Softness {
    /// Of the way.
    pub stiffness: f32,
    /// Of the speed.
    pub damping: f32,
}

/// What of a row is remembered for the next step, with what it was before.
#[derive(Clone, Copy, Debug)]
pub enum Remembers {
    /// How far friction gave way, for an axis.
    Slip(usize, f32),
    /// How far a motor is behind, for an axis.
    Behind(usize, motor::Drive),
    /// The angle of a hinge.
    Angle(f32),
    /// How far an axis leans.
    Lean(f32),
}

impl Row {
    /// A row that pushes the first body at one point and the second one at another.
    pub fn along(ends: &[End; 2], points: [Vec3; 2], direction: Vec3, wanted: f32, rule: Rule) -> Self {
        /// What moves as if it weighed this much can be pushed by nobody.
        const LEAST: f32 = f32::EPSILON * f32::EPSILON;

        let [first, second] = ends;
        let arms = arms_at(ends, points[1], points[0] - points[1], direction);
        let give = turned(ends, &arms).element_sum() + (first.inverse_mass + second.inverse_mass).max(LEAST);
        Self::new(direction, arms, give, wanted, rule)
    }

    /// A row that turns the first body around an axis, and the second one against it.
    pub fn around(ends: &[End; 2], axis: Vec3, wanted: f32, rule: Rule) -> Self {
        let arms = arms_around(ends, axis);
        Self::new(Vec3::ZERO, arms, turned(ends, &arms).element_sum() + f32::EPSILON, wanted, rule)
    }

    fn new(direction: Vec3, arms: Arms, give: f32, wanted: f32, rule: Rule) -> Self {
        let mass = Pace::DAMPING / give;
        Self { direction, arms, mass, wanted, rule, softness: None, remembers: None, impulse: 0.0, used: 1.0 }
    }

    pub fn remembering(self, remembers: Remembers) -> Self {
        Self { remembers: Some(remembers), ..self }
    }

    pub fn softly(self, softness: Softness) -> Self {
        Self { softness: Some(softness), ..self }
    }

    /// Makes its pushes weaker.
    pub fn weaker(self, part: f32) -> Self {
        Self { mass: self.mass * part, ..self }
    }

    /// How fast the first one goes along the row, seen from the second one, by axis.
    fn speed(&self, [first, second]: [Speed; 2]) -> Vec3 {
        self.arms[0] * first.spin + self.arms[1] * second.spin + (first.velocity - second.velocity) * self.direction
    }

    /// How much speed is missing to what is wanted.
    fn missing(&self, pair: &Pair, before: &[Speed; 2], wanted: f32, pace: &Pace) -> f32 {
        let all = pair.map(|Mover { velocity, spin, .. }| Speed { velocity, spin });
        let Some(Softness { stiffness, damping }) = self.softness else {
            return wanted - self.speed(all).element_sum();
        };
        let now = [0, 1]
            .map(|at| Speed { velocity: all[at].velocity - before[at].velocity, spin: all[at].spin - before[at].spin });
        let gone = self.speed(*before) * (stiffness * pace.part.recip());
        stiffness * wanted - (self.speed(now) * damping + gone).element_sum()
    }

    pub fn solve(&mut self, pair: &mut Pair, before: &[Speed; 2], round: usize, pace: &Pace) {
        let impulse = match self.rule {
            Rule::Lock => self.missing(pair, before, self.wanted, pace) * self.mass,
            Rule::Rub(most) => self.limited(self.missing(pair, before, self.wanted, pace) * self.mass, most),
            Rule::Drive(speed, most) => {
                let wanted = self.wanted + speed * (pace.part * round as f32 + 1.0);
                self.limited(self.missing(pair, before, wanted, pace) * self.mass, most)
            }
            Rule::Limit(lowest, highest) => {
                let missing = self.missing(pair, before, self.wanted, pace);
                let [up, down] = [lowest, highest].map(|limit| (missing - limit) * self.mass);
                // All rounds together only push away from a limit, and never towards it.
                if up > -self.impulse {
                    up
                } else if down < -self.impulse {
                    down
                } else {
                    return;
                }
            }
        };
        push(pair, impulse, self.direction, &self.arms);
        self.impulse += impulse;
    }

    /// Cuts an impulse down to what is allowed in a round, and keeps which part that is.
    fn limited(&mut self, impulse: f32, most: f32) -> f32 {
        if impulse.abs() > most {
            self.used = most / impulse.abs();
            return most.copysign(impulse);
        }
        self.used = 1.0;
        impulse
    }

    /// Writes down where the axis is after a step in which both had these speeds.
    pub fn remember(&self, memory: &mut Memory, speed: &[Speed; 2], pace: &Pace) {
        let gone = self.speed(*speed).element_sum() * pace.seconds;
        match self.remembers {
            None => {}
            Some(Remembers::Slip(axis, before)) => memory.slipped[axis] = (before - gone) * self.used,
            Some(Remembers::Behind(axis, drive)) => {
                let all = drive.speed * pace.seconds + drive.behind;
                memory.motors[axis].behind = (all - gone) * self.used;
            }
            Some(Remembers::Angle(before)) => memory.angle = before + gone,
            Some(Remembers::Lean(before)) => memory.lean.angle = before + gone,
        }
    }
}

/// How much a push of 1 turns both, by axis.
fn turned([first, second]: &[End; 2], arms: &Arms) -> Vec3 {
    arms[0] * arms[0] * first.inverse_inertia + arms[1] * arms[1] * second.inverse_inertia
}
