//! What a joint is made of in a step.

use glam::{Mat3, Quat, Vec3};

use super::{
    Memory, Pair,
    angle::{self, Twist},
    motor::Pull,
    rod::Rod,
    row::{Remembers, Row, Rule, Softness},
    three::{Ball, Weld},
};
use crate::{
    METER,
    body::{Joint, Lean, Limit, Motor},
    engine::{
        body::Place,
        solver::{End, Pace, Speed},
    },
};

/// How many numbers a torque has in units of the game for each in meters.
const TORQUE: f32 = METER * METER;

/// A part of a joint.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    Row(Row),
    Ball(Ball),
    Weld(Weld),
    Rod(Rod),
}

impl Part {
    /// Pushes both bodies in a round, counted from 0. `before` is what they have from the rounds before.
    pub fn solve(&mut self, pair: &mut Pair, before: &[Speed; 2], round: usize, pace: &Pace) {
        match self {
            Self::Row(row) => row.solve(pair, before, round, pace),
            Self::Ball(ball) => ball.solve(pair, before, pace),
            Self::Weld(weld) => weld.solve(pair, before, pace),
            Self::Rod(rod) => rod.solve(pair, before, pace),
        }
    }

    /// Writes down what the next step has to know. `speed` is how fast both really went.
    pub fn remember(&self, memory: &mut Memory, speed: &[Speed; 2], pace: &Pace) {
        if let Self::Row(row) = self {
            row.remember(memory, speed, pace);
        }
    }

    /// The square of how hard it pushed in all rounds together.
    ///
    /// The original adds these for all parts to see whether a joint breaks, whether they push or turn.
    pub fn impulse_squared(&self) -> f32 {
        match self {
            Self::Row(row) => row.impulse * row.impulse,
            Self::Ball(ball) => ball.impulse.length_squared(),
            Self::Weld(weld) => weld.impulse.length_squared(),
            Self::Rod(rod) => rod.impulse * rod.impulse,
        }
    }
}

/// Where a joint holds two bodies at the beginning of a step, in meters.
#[derive(Clone, Copy, Debug)]
pub struct Ties {
    /// The frames of the joint in the world, one for each body.
    pub frames: [Place; 2],
    /// How the second body itself is turned.
    second: Mat3,
    /// The first frame, seen from its body.
    first_frame: Mat3,
    pub ends: [End; 2],
}

/// How far a joint is turned and leans, as its limits see it.
#[derive(Clone, Copy, Debug)]
pub struct Angles {
    /// Around each axis.
    pub turn: [f32; 3],
    /// Of each pair of axes that can lean away from each other.
    pub lean: [f32; 2],
}

impl Angles {
    /// Measures a joint between two bodies.
    pub fn new(joint: &Joint, bodies: [Place; 2]) -> Self {
        let [first, second] = [0, 1].map(|at| bodies[at].rotation * Mat3::from_quat(joint.frames[at].rotation));
        let is_limb = joint.turn.iter().all(|turn| *turn != Limit::Locked);
        let turn = [0, 1, 2].map(|axis| {
            if is_limb {
                Twist::new([&first, &second], axis, (axis + 1) % 3).angle
            } else {
                angle::between_sides([&first, &second], axis)
            }
        });
        let lean = joint.lean.map(|lean| {
            lean.map_or(0.0, |lean| {
                let [one, other] = lean.axes.map(usize::from);
                first.col(one).dot(second.col(other)).clamp(-1.0, 1.0).acos()
            })
        });
        Self { turn, lean }
    }
}

impl Ties {
    pub fn new(joint: &Joint, bodies: [Place; 2], ends: [End; 2]) -> Self {
        let frame = |at: usize| {
            let Place { rotation, position } = Place::new(joint.frames[at]);
            Place { rotation: bodies[at].rotation * rotation, position: bodies[at].point(position) }
        };
        let first_frame = Mat3::from_quat(joint.frames[0].rotation);
        Self { frames: [0, 1].map(frame), second: bodies[1].rotation, first_frame, ends }
    }

    /// The places of the joint, from the centers of the bodies, along the axes of their mass.
    pub fn arms(&self) -> [Vec3; 2] {
        [0, 1].map(|at| {
            let End { center, axes, .. } = self.ends[at];
            axes.transpose() * (self.frames[at].position - center)
        })
    }

    fn rotations(&self) -> [&Mat3; 2] {
        self.frames.each_ref().map(|frame| &frame.rotation)
    }

    /// The axis of both frames, the first one first.
    fn axis(&self, axis: usize) -> [Vec3; 2] {
        self.frames.map(|frame| frame.rotation.col(axis))
    }

    /// How far the first place is beyond the second one, along an axis of the second one.
    fn slid(&self, axis: usize) -> f32 {
        (self.frames[0].position - self.frames[1].position).dot(self.axis(axis)[1])
    }

    fn around(&self, axis: Vec3, wanted: f32, rule: Rule) -> Row {
        Row::around(&self.ends, axis, wanted, rule)
    }

    /// A row along an axis of the second frame that pushes each body at its own place, or both at the first one.
    fn along(&self, axis: usize, is_apart: bool, wanted: f32, rule: Rule) -> Row {
        let [first, second] = self.frames.map(|frame| frame.position);
        Row::along(&self.ends, [first, if is_apart { second } else { first }], self.axis(axis)[1], wanted, rule)
    }
}

/// All parts of a joint, in the order in which they push. `pull` is for a joint that has a motor.
pub fn all(joint: &Joint, memory: &mut Memory, ties: &Ties, pull: Option<&Pull>, pace: &Pace) -> Vec<Part> {
    let locked = |limits: [Limit; 3]| [0, 1, 2].into_iter().filter(move |&axis| limits[axis] == Limit::Locked);
    let turns_freely = locked(joint.turn).count() == 0;
    let is_slider = locked(joint.slide).count() < 3 && joint.length.is_none();
    let mut parts = Vec::new();
    if let (Some(motor), Some(pull)) = (&joint.motor, pull) {
        motors(joint, motor, memory, ties, pull, pace, &mut parts);
    }
    // A joint that pulls by itself does not rub.
    if joint.friction > 0.0 && pull.is_none() {
        let axes = if is_slider { joint.slide } else { joint.turn };
        for axis in (0..3).filter(|&axis| axes[axis] != Limit::Locked) {
            let rubbed = memory.slipped[axis];
            let (wanted, remembers) = (rubbed * pace.push_back, Remembers::Slip(axis, rubbed));
            let row = if is_slider {
                ties.along(axis, false, wanted, Rule::Rub(joint.friction / METER * pace.round))
            } else {
                ties.around(ties.axis(axis)[0], wanted, Rule::Rub(joint.friction / TORQUE * pace.round))
            };
            parts.push(Part::Row(row.remembering(remembers)));
        }
    }
    for axis in 0..3 {
        if let Limit::Between(least, most) = joint.turn[axis] {
            let row = if turns_freely {
                twist_limit(joint, ties, axis, (least, most), pace)
            } else {
                hinge_limit(joint, memory, ties, axis, (least, most), pace)
            };
            parts.push(Part::Row(row));
        }
    }
    parts.extend(lean_limits(joint, memory, ties, pace).map(Part::Row));
    let is_welded = !turns_freely && !is_slider && joint.length.is_none() && locked(joint.turn).count() == 3;
    if !is_welded {
        parts.extend(turn_locks(joint, ties, pace).map(Part::Row));
    }
    if joint.length.is_none() {
        if is_slider {
            slides(joint, ties, pace, &mut parts);
        } else {
            parts.push(Part::Ball(Ball::new(ties)));
        }
    }
    if is_welded {
        parts.push(Part::Weld(Weld::new(ties)));
    }
    if let Some((shortest, longest)) = joint.length {
        parts.push(Part::Rod(Rod::new(ties, (shortest / METER, longest / METER))));
    }
    parts
}

/// Motors turn a hinge around its axis, or a limb around all three. One that slides goes to where both places are
/// together.
fn motors(
    joint: &Joint,
    motor: &Motor,
    memory: &mut Memory,
    ties: &Ties,
    pull: &Pull,
    pace: &Pace,
    parts: &mut Vec<Part>,
) {
    /// The axis that shows how far a limb is twisted around each one.
    const MARKS: [usize; 3] = [1, 0, 0];

    let is_slider = joint.length.is_none() && joint.slide.iter().any(|slide| *slide != Limit::Locked);
    let softness = Softness { stiffness: motor.stiffness, damping: motor.damping };
    // The original does not use the lowest force of such a motor: it pulls as hard as it pushes.
    let most = motor.torque.1 * pull.strength * pace.round;
    let mut add = |axis: usize, row: &dyn Fn(f32, Rule) -> Row, now, target, first, unit| {
        let drive = memory.motors[axis].follow(motor, now, target, first, pace);
        let row = row(drive.behind * rounds_a_second(pace), Rule::Drive(drive.speed, most / unit));
        parts.push(Part::Row(row.softly(softness).remembering(Remembers::Behind(axis, drive))));
    };
    if is_slider {
        for axis in (0..3).filter(|&axis| joint.slide[axis] != Limit::Locked) {
            add(axis, &|wanted, rule| ties.along(axis, false, wanted, rule), ties.slid(axis), 0.0, 0.0, METER);
        }
        return;
    }
    let target = ties.second * Mat3::from_quat(pull.apart) * ties.first_frame;
    let [first, second] = ties.rotations();
    let is_limb = joint.turn.iter().all(|turn| *turn != Limit::Locked);
    for axis in (0..3).filter(|&axis| joint.turn[axis] != Limit::Locked) {
        if is_limb {
            let now = Twist::new([first, second], axis, MARKS[axis]).angle;
            let target = Twist::new([&target, second], axis, MARKS[axis]);
            add(axis, &|wanted, rule| ties.around(target.axis, wanted, rule), now, target.angle, now, TORQUE);
        } else {
            let now = angle::nearest_turn(angle::around([first, second], axis), memory.angle);
            let target = angle::twist(Quat::from_mat3(&(second.transpose() * target)), axis);
            add(axis, &|wanted, rule| ties.around(first.col(axis), wanted, rule), now, target, now, TORQUE);
        }
    }
}

/// How many rounds a second has.
fn rounds_a_second(pace: &Pace) -> f32 {
    pace.steps_a_second * pace.rounds as f32
}

/// A row that keeps an angle between two others, if the axis turns the first body so that the angle grows.
///
/// `stiffness` is how much softer it is than other rows.
fn angle_limit(ties: &Ties, axis: Vec3, angle: f32, (least, most): (f32, f32), stiffness: f32, pace: &Pace) -> Row {
    let stiffness = pace.part * Pace::DAMPING * stiffness;
    let speed = |angle: f32| -angle * rounds_a_second(pace);
    let limit = Rule::Limit(speed(least) * stiffness, speed(most) * stiffness);
    let softness = Softness { stiffness, damping: Pace::DAMPING };
    ties.around(axis, speed(angle), limit).weaker(stiffness).softly(softness)
}

/// Keeps a hinge between two angles, which may be more than a turn apart.
fn hinge_limit(joint: &Joint, memory: &Memory, ties: &Ties, axis: usize, angles: (f32, f32), pace: &Pace) -> Row {
    let angle = angle::nearest_turn(angle::around(ties.rotations(), axis), memory.angle);
    let row = angle_limit(ties, ties.axis(axis)[0], angle, angles, joint.stiffness, pace);
    row.remembering(Remembers::Angle(angle))
}

/// Keeps a limb from being twisted too far. The more it is bent, the softer that is.
fn twist_limit(joint: &Joint, ties: &Ties, axis: usize, angles: (f32, f32), pace: &Pace) -> Row {
    let Twist { axis, angle, straightness } = Twist::new(ties.rotations(), axis, (axis + 1) % 3);
    angle_limit(ties, axis, angle, angles, joint.stiffness * straightness * straightness, pace)
}

/// Keeps axes from leaning too far away from each other, or not far enough.
fn lean_limits<'a>(
    joint: &'a Joint,
    memory: &'a mut Memory,
    ties: &'a Ties,
    pace: &'a Pace,
) -> impl Iterator<Item = Row> + use<'a> {
    joint.lean.iter().enumerate().filter_map(move |(place, lean)| {
        let Lean { axes: [first, second], angles: (least, most) } = (*lean)?;
        let [first, second] = [first, second].map(usize::from);
        let (angle, axis) = angle::lean(ties.axis(first)[0], ties.axis(second)[1])?;
        // The same axis of both frames cannot lean by less than nothing.
        let least = if first == second && least == 0.0 { f32::NEG_INFINITY } else { least };
        let row = |angle| angle_limit(ties, axis, angle, (least, most), joint.stiffness, pace);
        // Only the first of both is careful with what bends suddenly.
        Some(if place == 0 {
            let angle = memory.lean.seen(angle, pace);
            row(angle).remembering(Remembers::Lean(angle))
        } else {
            row(angle)
        })
    })
}

/// Keeps axes from turning that are locked.
fn turn_locks<'a>(joint: &'a Joint, ties: &'a Ties, pace: &'a Pace) -> impl Iterator<Item = Row> + use<'a> {
    let free = joint.turn.iter().position(|turn| *turn != Limit::Locked);
    let is_hinge = joint.turn.iter().filter(|turn| **turn == Limit::Locked).count() == 2;
    (0..3).filter(|&axis| joint.turn[axis] == Limit::Locked).enumerate().map(move |(place, axis)| {
        let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
        if let (true, Some(free)) = (is_hinge, free) {
            // Both bring the free axis of the first body to that of the second one.
            let (one, other) = ((free + 1) % 3, (free + 2) % 3);
            let (around, upright) = if place == 0 {
                (ties.axis(other)[1], ties.axis(one)[1])
            } else {
                (-ties.axis(one)[1], ties.axis(other)[1])
            };
            return ties.around(around, -ties.axis(free)[0].dot(upright) * pace.push_back, Rule::Lock);
        }
        ties.around(ties.axis(axis)[0], -ties.axis(next)[0].dot(ties.axis(last)[1]) * pace.push_back, Rule::Lock)
    })
}

/// Keeps places together along the axes that are locked, and between two values along others.
fn slides(joint: &Joint, ties: &Ties, pace: &Pace, parts: &mut Vec<Part>) {
    for axis in (0..3).filter(|&axis| joint.slide[axis] == Limit::Locked) {
        parts.push(Part::Row(ties.along(axis, false, -ties.slid(axis) * pace.push_back, Rule::Lock)));
    }
    for (axis, limit) in joint.slide.into_iter().enumerate() {
        if let Limit::Between(least, most) = limit {
            let speed = |way: f32| -way / METER * pace.push_back;
            let limit = Rule::Limit(speed(least), speed(most));
            parts.push(Part::Row(ties.along(axis, true, -ties.slid(axis) * pace.push_back, limit)));
        }
    }
}
