//! Angles between the axes of both frames of a joint.

use std::f32::consts::TAU;

use glam::{Mat3, Quat, Vec3};

use crate::engine::solver::Pace;

/// How far the first frame is turned away from the second one around one of their axes.
///
/// It is measured around the axis of the second one, so it only says something if the axes do not lean away from each
/// other much.
pub fn around(frames: [&Mat3; 2], axis: usize) -> f32 {
    let [first, second] = frames;
    let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
    let (along, upright) = (first.col(next), second.col(last));
    upright.dot(along).atan2(upright.cross(second.col(axis)).dot(along))
}

/// How far a side of the first frame leans away from the same side of the second one, as if that were a turn around an
/// axis. Where the axes lean away from each other too, this is more than [`around`] says.
pub fn between_sides(frames: [&Mat3; 2], axis: usize) -> f32 {
    let [first, second] = frames;
    let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
    let side = first.col(next);
    let angle = second.col(next).dot(side).clamp(-1.0, 1.0).acos();
    if second.col(last).dot(side) < 0.0 { -angle } else { angle }
}

/// How much of a rotation goes around an axis, if the rest turns the axis itself on the shortest way.
///
/// If the axis hardly leans, the whole rotation counts, as in the original.
pub fn twist(rotation: Quat, axis: usize) -> f32 {
    /// Cosines from here on are for an axis that hardly leans.
    const HARDLY: f32 = 1.0 - 0.001;

    let rotation = if rotation.w < 0.0 { -rotation } else { rotation };
    let around = rotation.xyz()[axis];
    // This is how far the axis of a rotation points along itself after it.
    let straightness = 2.0 * (around * around + rotation.w * rotation.w) - 1.0;
    if straightness > HARDLY {
        (2.0 * rotation.xyz().length().atan2(rotation.w)).copysign(around)
    } else {
        2.0 * around.atan2(rotation.w)
    }
}

/// The one of all angles that are the same but for whole turns that is nearest to another one.
pub fn nearest_turn(angle: f32, to: f32) -> f32 {
    angle - ((angle - to) / TAU).round() * TAU
}

/// How one frame is twisted against the other one, while their axes lean away from each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Twist {
    /// The axis that it is twisted around, halfway between those of the frames.
    pub axis: Vec3,
    /// How far.
    pub angle: f32,
    /// The cosine of half the angle that the axes lean.
    pub straightness: f32,
}

impl Twist {
    /// Measures the twist around `axis`, by how far another axis is turned, the `mark`.
    pub fn new(frames: [&Mat3; 2], axis: usize, mark: usize) -> Self {
        /// Axes that point against each other have nothing in between.
        const OPPOSITE: f32 = 1e-16;

        let [first, second] = frames;
        let sum = first.col(axis) + second.col(axis);
        let length = sum.length();
        let (between, straightness) =
            if length > OPPOSITE { (sum * length.recip(), length * 0.5) } else { (second.col(axis), 0.0) };
        let across = between.cross(second.col(mark));
        let (sine, cosine) = (first.col(mark).dot(across), first.col(mark).dot(across.cross(between)));
        Self { axis: between, angle: sine.atan2(cosine), straightness }
    }
}

/// How far an axis of the first frame leans away from one of the second frame, and the axis that it has to be turned
/// around to lean more. They do not have one if they point the same way or against each other.
pub fn lean(first: Vec3, second: Vec3) -> Option<(f32, Vec3)> {
    let across = second.cross(first);
    let sine_squared = across.length_squared();
    (sine_squared >= f32::EPSILON).then(|| {
        let sine = sine_squared.sqrt();
        (sine.atan2(first.dot(second)), across * sine.recip())
    })
}

/// What a joint remembers of how far an axis leans.
///
/// If something bends it in one step by much more than it bent before, it is not thrown back at once: the angle that is
/// too much is left out at first, and comes in again bit by bit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lean {
    /// The angle after the last step, as the limit saw it. 0 before the first one.
    pub angle: f32,
    /// How much of the real angle is left out.
    pub left_out: f32,
}

impl Lean {
    /// The angle that counts for the limit, if the real one is `angle`.
    pub fn seen(&mut self, angle: f32, pace: &Pace) -> f32 {
        /// Which part of what is left out comes in with each step.
        const PART: f32 = 0.05;
        /// And how much comes in at least, in radians a second.
        const LEAST: f32 = 0.5;

        let least = pace.seconds * LEAST;
        let coming = (self.left_out * PART).max(least);
        let seen = angle - self.left_out + coming;
        let jump = angle - self.left_out - self.angle;
        let is_sudden = jump > (2.0 * coming + least) * 0.5 && self.angle != 0.0;
        let jump = if is_sudden { jump } else { 0.0 };
        self.left_out = (self.left_out - coming + jump).max(f32::EPSILON);
        seen - jump
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

    #[test]
    fn a_twist_leaves_out_how_the_axis_leans() {
        let (lean, turn) = (Quat::from_rotation_y(0.3), Quat::from_rotation_x(-0.8));
        assert!((twist(lean * turn, 0) + 0.8).abs() < 1e-6 && (twist(-(lean * turn), 0) + 0.8).abs() < 1e-6);
        assert!(twist(lean, 0).abs() < 1e-6);
        let hardly = Quat::from_rotation_y(0.03);
        assert!((twist(hardly * Quat::from_rotation_x(0.04), 0) - 0.05).abs() < 1e-4);
    }

    #[test]
    fn angles_are_those_of_the_first_frame() {
        let second = Mat3::from_rotation_y(0.4) * Mat3::from_rotation_x(1.0);
        for axis in 0..3 {
            let turn = Mat3::from_axis_angle(second.col(axis), 0.7);
            let first = turn * second;
            assert!((around([&first, &second], axis) - 0.7).abs() < 1e-6);
            let twist = Twist::new([&first, &second], axis, (axis + 1) % 3);
            assert!((twist.angle - 0.7).abs() < 1e-6 && (twist.straightness - 1.0).abs() < 1e-6, "{twist:?}");
            assert!(twist.axis.abs_diff_eq(second.col(axis), 1e-6));
        }
    }

    #[test]
    fn a_hinge_counts_whole_turns() {
        assert!((nearest_turn(-3.0, 3.1) - (TAU - 3.0)).abs() < 1e-6);
        assert!((nearest_turn(3.0, -9.0) - (3.0 - 2.0 * TAU)).abs() < 1e-6);
        assert_eq!(nearest_turn(1.0, 2.0), 1.0);
    }

    #[test]
    fn twist_is_measured_halfway() {
        // The first one leans by 60 degrees to the side.
        let first = Mat3::from_rotation_z(PI / 3.0);
        let twist = Twist::new([&first, &Mat3::IDENTITY], 0, 2);
        assert!(twist.axis.abs_diff_eq(Mat3::from_rotation_z(PI / 6.0).x_axis, 1e-6));
        assert!(twist.angle.abs() < 1e-6 && (twist.straightness - (PI / 6.0).cos()).abs() < 1e-6, "{twist:?}");
        let against = Twist::new([&Mat3::from_diagonal(Vec3::new(-1.0, -1.0, 1.0)), &Mat3::IDENTITY], 0, 2);
        assert_eq!((against.axis, against.straightness), (Vec3::X, 0.0));
    }

    #[test]
    fn turning_around_the_axis_of_a_lean_bends_more() {
        let (angle, axis) = lean(Vec3::Y, Vec3::X).unwrap();
        assert!((angle - FRAC_PI_2).abs() < 1e-6 && axis.abs_diff_eq(Vec3::Z, 1e-6));
        assert_eq!(lean(Vec3::X, Vec3::X), None);
    }

    #[test]
    fn a_sudden_bend_comes_in_slowly() {
        let pace = Pace::new(0.01);
        let mut lean = Lean::default();
        // In the first step, nothing is known of the one before.
        assert!((lean.seen(1.0, &pace) - 1.005).abs() < 1e-6 && lean.left_out == f32::EPSILON);
        lean.angle = 1.0;
        assert!((lean.seen(1.007, &pace) - 1.012).abs() < 1e-6);
        // More than one and a half times what comes in by itself is sudden: all of it is left out but for that.
        let seen = lean.seen(1.5, &pace);
        assert!((seen - 1.005).abs() < 1e-6 && (lean.left_out - 0.495).abs() < 1e-6, "{seen} {lean:?}");
        lean.angle = 1.005;
        assert!((lean.seen(1.5, &pace) - (1.005 + 0.495 * 0.05)).abs() < 1e-6, "{lean:?}");
    }
}
