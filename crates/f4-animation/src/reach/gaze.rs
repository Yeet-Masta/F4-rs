//! Turning a head, so that it looks at something.

use glam::{Mat3, Quat, Vec3};

use crate::pose::{Placement, turned};

/// How a bone looks at things, and how far it can turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaze {
    /// The direction in which the bone looks, in its own space, with a length of 1.
    pub forward: Vec3,
    /// Where it looks from, in its own space: the eyes of a head.
    pub eye: Vec3,
    /// The middle of the directions that it may look in, in the space of the model, with a length of 1.
    pub middle: Vec3,
    /// How far from the middle it may look.
    pub range: Range,
}

/// How far a [`Gaze`] may be from the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Range {
    /// The same angle to all sides.
    Cone(f32),
    /// An angle for each side, in the order of these fields. Left and up are positive, right and down negative.
    Sides {
        /// The direction that is up, at a right angle to the middle, in the space of the model.
        upward: Vec3,
        /// The largest angle to the left.
        left: f32,
        /// The smallest one, to the right.
        right: f32,
        /// The largest angle upward.
        up: f32,
        /// The smallest one, downward.
        down: f32,
    },
}

/// What came out of [`Gaze::look_at`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// How the bone is turned now, in the space of the model.
    pub rotation: Quat,
    /// Whether the target is within range. Otherwise the bone looks as near to it as it may.
    pub is_in_range: bool,
}

impl Gaze {
    /// Turns a bone that is at `bone` in the model toward `target`: not at all for a strength of 0, all the way for 1.
    ///
    /// The bone turns the short way, and never by more than a quarter: if the target is behind it, it turns only as far
    /// as it would for the same place in front. The original has it like this, and its callers do not look behind.
    pub fn look_at(&self, bone: &Placement, target: Vec3, strength: f32) -> Look {
        /// The sine of a turn that is not worth it.
        const NO_TURN: f32 = 1e-6;

        let to_target = target - bone.translation;
        let distance = to_target.length();
        let (direction, is_in_range) = self.range.limit(to_target.normalize_or_zero(), self.middle);

        let forward = turned(bone.rotation, self.forward);
        let axis = forward.cross(direction);
        let sine = axis.length();
        let turn = if sine < NO_TURN {
            Quat::IDENTITY
        } else {
            Quat::from_axis_angle(axis / sine, sine.min(1.0).asin() * strength)
        };
        Look { rotation: turn * self.correct_for_eye(bone, forward, distance) * bone.rotation, is_in_range }
    }

    /// The eye is beside the line on which the bone looks, so a bone that points at something has to turn back a little
    /// for the eye to look at it.
    fn correct_for_eye(&self, bone: &Placement, forward: Vec3, distance: f32) -> Quat {
        let beside = self.forward.cross(self.eye).cross(self.forward).normalize_or_zero().dot(self.eye);
        let angle = eye_angle(distance, beside);
        let axis = forward.cross(turned(bone.rotation, self.eye)).normalize_or_zero();
        Quat::from_axis_angle(axis, -angle)
    }
}

/// The angle at a target between the eye and the line that the eye is beside.
fn eye_angle(distance: f32, beside: f32) -> f32 {
    if beside < distance {
        return (beside / distance).asin();
    }
    // The target is nearer than the eye. This is what the original's formula gives for it, whatever it means.
    let side = (beside * beside - distance * distance).sqrt();
    let radius = (beside.powi(4) - (beside * side).powi(2) + side.powi(4)).sqrt();
    if radius > 0.0 { (beside * side / radius).clamp(-1.0, 1.0).acos() } else { 0.0 }
}

impl Range {
    /// The direction in range that is nearest to another one, and whether that is the same. `middle` is the middle of
    /// the range.
    fn limit(self, direction: Vec3, middle: Vec3) -> (Vec3, bool) {
        /// By how much a direction may change from the calculation alone.
        const SAME: f32 = 1e-3;

        let widest = match self {
            Self::Cone(angle) => angle,
            Self::Sides { left, right, up, down, .. } => {
                [left, right, up, down].map(f32::abs).into_iter().fold(0.0, f32::max)
            }
        };
        let is_in_cone = middle.dot(direction) >= widest.cos();
        let in_cone = if is_in_cone {
            direction
        } else {
            let axis = middle.cross(direction).normalize_or_zero();
            turned(Quat::from_axis_angle(axis, widest), middle)
        };
        let Self::Sides { upward, left, right, up, down } = self else {
            return (in_cone, is_in_cone);
        };

        let sides = Mat3::from_cols(middle, upward.cross(middle), upward);
        let Vec3 { x, y, z } = sides.transpose() * in_cone;
        let length = in_cone.length();
        let (heading, height) =
            if length < 1e-4 { (0.0, 0.0) } else { (y.atan2(x), (z / length).clamp(-1.0, 1.0).asin()) };
        // The limits may be the wrong way around, for which the original has this order.
        let (heading, height) = (heading.min(left).max(right), height.min(up).max(down));
        let limited = Vec3::new(heading.cos() * height.cos(), heading.sin() * height.cos(), height.sin()) * length;
        let limited = sides * limited;
        (limited, is_in_cone && limited.abs_diff_eq(in_cone, SAME))
    }
}
