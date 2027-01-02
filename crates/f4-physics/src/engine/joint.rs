//! Joints that hold bodies together.
//!
//! A [`Joint`] is taken apart into [parts](parts), each of which holds one thing: that two points stay together, that an
//! axis does not lean too far, or that it is hard to turn. In each round of the [solver](super::solver), before all
//! contacts, the parts of a joint push one after the other. Each sees what the one before it did, so the place of a joint,
//! which must not come apart, is the last.
//!
//! | Part | What it does |
//! |---|---|
//! | [`Row`](row::Row) | Pushes along or around one axis: limits, friction, motors, and axes that are locked |
//! | [`Ball`](three::Ball) | Keeps two points together |
//! | [`Weld`](three::Weld) | Keeps two bodies turned alike |
//! | [`Rod`](rod::Rod) | Keeps two points at a distance |
//!
//! # Order
//!
//! Joints go by the [rounds](super::cells::rounds) of the cells of their bodies as contacts do, and then by their age. The
//! original goes by the number of a joint instead, which is its age until 4,096 have been made.
//!
//! # Who touches whom
//!
//! A joint does not keep its bodies from touching. The original could do that, but the game never asks for it: limbs pass
//! each other because of their [`Filter`](crate::Filter).

mod angle;
mod motor;
mod parts;
mod rod;
mod row;
mod three;

use std::f32::consts::FRAC_PI_2;

pub(super) use self::motor::Pull;
use self::parts::{Part, Ties};
use super::{
    Engine, Group,
    body::{Body, Place},
    motion::Motion,
    solver::{self, End, Mover, Movers, Pace},
};
use crate::{
    BodyKey, METER,
    body::{Joint, Lean, Limit},
};

/// A joint with the bodies that it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    /// The bodies. Without the second one, the first is held to the world.
    pub bodies: (BodyKey, Option<BodyKey>),
    /// How it holds them, in units of the game.
    pub joint: Joint,
    /// Whether it holds them at all. One that broke does not.
    pub is_on: bool,
    /// Its limits as they were before they were [widened](Engine::ease_joints) for a while.
    pub(super) own_limits: Option<([Limit; 3], [Option<Lean>; 2])>,
    /// Which joint of the world it is, counted from the first that was ever made.
    age: u64,
    /// Where its motors pull, if somebody wants that.
    pull: Option<Pull>,
    memory: Memory,
}

/// What a joint remembers from step to step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Memory {
    /// For friction along or around each axis: how far it gave way and has to come back.
    slipped: [f32; 3],
    /// For the motor of each axis.
    motors: [motor::Memory; 3],
    /// The angle of a hinge, which counts whole turns.
    angle: f32,
    /// How far the first pair of axes leaned.
    lean: angle::Lean,
}

/// The joints that hold something in a step.
#[derive(Debug)]
pub(super) struct Jobs(Vec<Job>);

/// A joint in the rounds of a step.
#[derive(Debug)]
struct Job {
    /// Its age, by which it is found again.
    age: u64,
    parts: Vec<Part>,
    /// The places of both motions among the [`Movers`].
    movers: [usize; 2],
}

impl Held {
    /// A joint that has not held anything yet.
    pub(super) fn new(bodies: (BodyKey, Option<BodyKey>), joint: Joint, age: u64) -> Self {
        Self { bodies, joint, is_on: true, own_limits: None, age, pull: None, memory: Memory::default() }
    }

    /// Whether it holds a body.
    pub fn holds(&self, body: BodyKey) -> bool {
        self.bodies.0 == body || self.bodies.1 == Some(body)
    }

    /// Lets its motors pull somewhere, or not at all.
    ///
    /// It lets go of what they were behind and of how far it slipped, as the original does each time that it gives motors
    /// something to do.
    pub(super) fn set_pull(&mut self, pull: Option<Pull>) {
        let pull = pull.filter(|pull| pull.strength > 0.0);
        let last = std::mem::replace(&mut self.pull, pull);
        if self.joint.motor.is_some() && (last.is_some() || pull.is_some()) {
            self.memory.slipped = [0.0; 3];
            self.memory.motors.iter_mut().for_each(|motor| motor.behind = 0.0);
        }
    }

    /// Lets limits that are narrower than how the bodies are turned now allow that, and a little more.
    pub(super) fn widen_limits(&mut self, places: [Place; 2]) {
        /// How much more, in radians.
        const MORE: f32 = 0.01;

        let own = (self.joint.turn, self.joint.lean);
        let angles = parts::Angles::new(&self.joint, places);
        for (limit, angle) in self.joint.turn.iter_mut().zip(angles.turn) {
            if let Limit::Between(least, most) = limit {
                if angle >= 0.0 {
                    *most = most.max(angle + MORE);
                } else {
                    *least = least.min(angle - MORE);
                }
            }
        }
        // The second pair stands at a right angle when nothing is bent, and only the side to which it leans counts.
        for (lean, (angle, is_at_right_angle)) in
            self.joint.lean.iter_mut().zip(angles.lean.into_iter().zip([false, true]))
        {
            let Some(Lean { angles: (least, most), .. }) = lean else { continue };
            if is_at_right_angle && angle <= FRAC_PI_2 {
                *least = least.min(angle - MORE).max(0.0);
            } else {
                *most = most.max(angle + MORE);
            }
        }
        self.own_limits = Some(own);
    }

    /// How hard its parts may push in a step together before it breaks, as kilograms times meters a second.
    fn breaks_at(&self) -> f32 {
        self.joint.strength.map_or(f32::INFINITY, |strength| strength / METER)
    }
}

impl Jobs {
    /// Lets all joints push in a round, counted from 0.
    pub fn hold(&mut self, round: usize, pace: &Pace, movers: &mut Movers) {
        for job in &mut self.0 {
            let mut pair = movers.pair(job.movers);
            let before = movers.before(job.movers);
            for part in &mut job.parts {
                part.solve(&mut pair, &before, round, pace);
            }
            movers.set_pair(job.movers, pair);
        }
    }
}

impl Engine {
    /// Lets the joints that are between some bodies hold them, or not.
    pub fn hold_joints(&mut self, bodies: &[BodyKey], are_on: bool) {
        let is_among = |held: &Held| {
            bodies.contains(&held.bodies.0) && held.bodies.1.is_some_and(|second| bodies.contains(&second))
        };
        let held = self.groups.values_mut().flat_map(|group| &mut group.joints).filter(|held| is_among(held));
        let mut changed = Vec::new();
        for held in held.filter(|held| held.is_on != are_on) {
            held.is_on = are_on;
            changed.push(held.bodies);
        }
        if are_on {
            for (first, second) in changed {
                self.wake_joined(first, second);
            }
        }
    }

    /// Pairs of bodies that are held by a joint and both move. What came to rest in one of them lets the other rest, and
    /// they wake together.
    pub fn joined(&self) -> impl Iterator<Item = [BodyKey; 2]> {
        let moves = |body: &BodyKey| self.bodies.get(*body).is_some_and(|body| body.is_added && body.motion.is_some());
        let pairs = self.groups.values().flat_map(|group| &group.joints).filter(|held| held.is_on);
        pairs.filter_map(|held| Some([held.bodies.0, held.bodies.1?])).filter(move |pair| pair.iter().all(moves))
    }

    /// The first bodies of the joints that broke in the last step.
    pub fn broken(&self) -> &[BodyKey] {
        &self.broken
    }

    /// Wakes a body if the other one that a new joint holds to it is awake.
    pub(super) fn wake_joined(&mut self, first: BodyKey, second: Option<BodyKey>) {
        let Some(second) = second else { return };
        let is_awake = |body: BodyKey| self.awake.contains(&body);
        let is_resting = |body| self.bodies.get(body).is_some_and(Body::is_resting);
        for (one, other) in [(first, second), (second, first)] {
            if is_resting(one) && is_awake(other) {
                self.mark(one);
                break;
            }
        }
    }

    /// Prepares all joints that hold something which is awake, in the order in which they are solved.
    pub(super) fn prepare_joints(&mut self, movers: &Movers, ends: &[End], pace: &Pace) -> Jobs {
        let mut groups = std::mem::take(&mut self.groups);
        let mut jobs = Vec::new();
        for Group { joints, .. } in groups.values_mut() {
            for held in joints.iter_mut().filter(|held| held.is_on) {
                let Some(motions) = self.motions_of(held) else { continue };
                let places = motions.map(|motion| movers.place_of(motion));
                let ties = Ties::new(&held.joint, self.places_of(held), places.map(|place| ends[place]));
                let pull = held.pull.as_ref().filter(|_| held.joint.motor.is_some());
                let parts = parts::all(&held.joint, &mut held.memory, &ties, pull, pace);
                let turn = solver::turn_of(motions.map(|motion| motion.map(|motion| motion.cell)));
                jobs.push((turn, Job { age: held.age, parts, movers: places }));
            }
        }
        self.groups = groups;
        jobs.sort_by_key(|(turn, job)| (*turn, job.age));
        Jobs(jobs.into_iter().map(|(_, job)| job).collect())
    }

    /// The motions of both bodies of a joint, without one for what never moves. There are none if a body is not in the
    /// world or rests, or if nothing but the game could move them.
    fn motions_of(&self, held: &Held) -> Option<[Option<&Motion>; 2]> {
        let motion = |body: BodyKey| {
            let body = self.bodies.get(body).filter(|body| body.is_added)?;
            let Some(key) = body.motion else { return Some(None) };
            self.motions.get(key).filter(|motion| motion.place.is_some()).map(Some)
        };
        let motions = [motion(held.bodies.0)?, held.bodies.1.map_or(Some(None), motion)?];
        motions.iter().flatten().any(|motion| !motion.is_keyframed()).then_some(motions)
    }

    /// Where both bodies of a joint are. The world is at the origin.
    pub(super) fn places_of(&self, held: &Held) -> [Place; 2] {
        let place = |body: Option<BodyKey>| self.bodies.get(body?).map(|body| body.place);
        [Some(held.bodies.0), held.bodies.1].map(|body| place(body).unwrap_or(Place::ORIGIN))
    }

    /// Writes down what each joint did, and lets those break that had to hold too much.
    pub(super) fn remember_joints(&mut self, Jobs(mut jobs): Jobs, movers: &Movers, pace: &Pace) {
        jobs.sort_by_key(|job| job.age);
        for held in self.groups.values_mut().flat_map(|group| &mut group.joints) {
            let Ok(place) = jobs.binary_search_by_key(&held.age, |job| job.age) else { continue };
            let Job { parts, movers: places, .. } = &jobs[place];
            let speed = movers.speed_of_step(*places, pace);
            for part in parts {
                part.remember(&mut held.memory, &speed, pace);
            }
            let most = held.breaks_at();
            if parts.iter().map(Part::impulse_squared).sum::<f32>() > most * most {
                held.is_on = false;
                self.broken.push(held.bodies.0);
            }
        }
    }
}

/// How fast both bodies of a joint are, as in the rounds.
type Pair = [Mover; 2];
