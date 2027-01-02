//! Steering of what flies, and of what does at once what is planned.
//!
//! What flies has no legs that would have to follow, so its speed and direction are those of the plan. Only its body turns
//! slowly, the slower the slower it is.

use f4_core::{
    maths::{
        AngleOrder,
        rotation::{from_angles, to_angles},
    },
    settings::settings,
};
use glam::{Mat3, Quat, Vec3};

use super::{
    Body, Motion, Plan, Step,
    angles::{all_wrapped, turn_speed, wrapped},
    smoothing::{between, part_in_frame, part_way},
    speed::{running, walking},
};

settings! {
    /// How what flies turns.
    pub struct FlightSettings {
        /// The least part of its usual turn that it gets to, however slow it is.
        slowest: f32 = Ini("fAngleGainSpeedMinScale:Pathfinding", 0.75),
        /// The factor for that part with which a turn changes while it hovers.
        hovering: f32 = Ini("fAngleGainRotationSpeedMinScale:Pathfinding", 0.5),
    }
}

/// How something flies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flight {
    /// Which part of a turn it makes in each of 30 frames per second.
    pub gain: f32,
    /// Whether it stays at a place in the air.
    pub hovers: bool,
}

/// Turns something that flies to where it is to look, in radians per second around each axis.
pub fn turn(plan: &Plan, body: &Body, flight: Flight, settings: &FlightSettings) -> Vec3 {
    if plan.seconds == 0.0 {
        return Vec3::ZERO;
    }
    let fastest = running(&body.speeds);
    let speed = body.motion.speed;
    let share = if fastest > 0.0 { speed / fastest } else { settings.slowest };
    let gain = part_in_frame(flight.gain, plan.seconds) * between(share, settings.slowest, 1.0);

    let [now, wanted] = [body.angles, plan.facing].map(|angles| Quat::from_mat3(&from_angles(AngleOrder::Zxy, angles)));
    let next = to_angles(AngleOrder::Zxy, &Mat3::from_quat(straight_blend(now, wanted, gain)));
    let [now, next] = [body.angles, next].map(all_wrapped);
    let per_second = 1.0 / plan.seconds;
    if flight.hovers || speed < walking(&body.speeds) {
        let turn = Vec3::from(std::array::from_fn(|axis| short_way(now[axis], next[axis]))) * per_second;
        part_way(body.turn, turn, settings.hovering * gain)
    } else {
        all_wrapped(next - now) * per_second
    }
}

/// A rotation between two others, by the shorter way. It is faster in the middle than at the ends.
fn straight_blend(from: Quat, to: Quat, part: f32) -> Quat {
    let part = between(part, 0.0, 1.0);
    let side = if from.dot(to) < 0.0 { -1.0 } else { 1.0 };
    (from * (1.0 - part) + to * (side * part)).normalize()
}

/// How far it is from one angle to another, each at most half a turn.
///
/// The original only goes the short way if one of them is more than a quarter turn. Otherwise it is short anyway.
fn short_way(from: f32, to: f32) -> f32 {
    wrapped(to - from)
}

/// A direction in the world, as the angles that it has for a body.
pub fn seen_from(body: &Body, direction: Vec3) -> Vec3 {
    let [body, direction] = [body.angles, direction].map(|angles| from_angles(AngleOrder::Zxy, angles));
    to_angles(AngleOrder::Zxy, &(body.transpose() * direction))
}

/// The step for somebody who does at once what is planned.
pub fn follow(plan: &Plan, body: &Body) -> Step {
    let turn = |axis: usize| turn_speed(body.angles[axis], plan.facing[axis], plan.seconds);
    let direction = seen_from(body, plan.motion.direction);
    Step { motion: Motion { direction, speed: plan.motion.speed }, turn: Vec3::new(turn(0), 0.0, turn(2)) }
}

/// What was planned for somebody, for those who want to know where they are going, such as animations.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Planned {
    /// How they were to go, seen from the body.
    motion: Motion,
    /// How far they were to turn.
    turn: Vec3,
}

impl Planned {
    /// Remembers a plan.
    pub fn new(plan: &Plan, body: &Body) -> Self {
        let Motion { direction, speed } = plan.motion;
        Self { motion: Motion { direction: direction - body.angles, speed }, turn: plan.facing - body.angles }
    }

    /// Both parts, for a save.
    pub(super) fn parts(&mut self) -> (&mut Motion, &mut Vec3) {
        (&mut self.motion, &mut self.turn)
    }

    /// How fast they were to go.
    pub fn speed(&self) -> f32 {
        self.motion.speed
    }

    /// In which direction they were to go.
    ///
    /// The original takes the heading of the body off twice here, which gives a wrong heading unless they look north.
    pub fn direction(&self, body: &Body) -> Vec3 {
        self.motion.direction - Vec3::new(0.0, 0.0, body.angles.z)
    }

    /// How far they were to turn. The angles of the body are taken off twice, as in [`Self::direction`].
    pub fn turn(&self, body: &Body) -> Vec3 {
        self.turn - body.angles
    }
}
