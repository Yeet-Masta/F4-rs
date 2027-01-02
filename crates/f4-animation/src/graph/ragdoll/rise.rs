//! Getting up from where a ragdoll lies.

use f4_formats::Result;
use glam::{Quat, Vec3, Vec4Swizzles};

use super::{Bodies, marks_of, number};
use crate::{
    members::Members,
    pose::{Placement, Pose},
};

/// Puts somebody where their ragdoll lies, and sets them upright bit by bit.
#[derive(Clone, Debug)]
pub struct Rise {
    /// Where up is on the ground, or no direction if that does not matter.
    ground: Vec3,
    /// How many seconds it takes until they stand upright.
    duration: f32,
    /// For how many of them they turn towards the ground at first.
    ground_duration: f32,
    /// The bones that say where the ragdoll is.
    pub marks: [i16; 3],
    passed: f32,
    step: f32,
    is_new: bool,
}

impl Rise {
    pub fn read(members: Members) -> Result<Self> {
        Ok(Self {
            ground: members.vector("groundNormal")?.xyz(),
            duration: members.real("duration")?,
            ground_duration: members.real("alignWithGroundDuration")?,
            marks: [
                number(members, "rootBoneIndex")?,
                number(members, "otherBoneIndex")?,
                number(members, "anotherBoneIndex")?,
            ],
            passed: 0.0,
            step: 0.0,
            is_new: false,
        })
    }

    pub fn activate(&mut self) {
        (self.is_new, self.passed, self.step) = (true, 0.0, 0.0);
    }

    pub fn update(&mut self, seconds: f32) {
        self.passed += seconds;
        self.step += seconds;
    }

    /// Where somebody is who would be at `place` without this, while an animation has a pose.
    pub fn place(&mut self, bodies: &Bodies, pose: &Pose, mut place: Placement) -> Placement {
        /// Where up is in the world.
        const UP: Vec3 = Vec3::Z;
        /// A ground that is closer to no direction than this does not count.
        const LEAST_GROUND: f32 = 1e-3;

        let ragdoll = &bodies.ragdoll;
        if std::mem::take(&mut self.is_new)
            && let Some(marks) = marks_of(self.marks).and_then(|marks| ragdoll.marks(marks))
        {
            place = marks.place(&ragdoll.model_from_actor(pose), &bodies.pose);
        }
        let has_ground = self.ground.abs().max_element() > LEAST_GROUND;
        let (duration, up) = if has_ground && self.ground_duration >= self.passed {
            (self.ground_duration, self.ground)
        } else {
            (self.duration, UP)
        };
        let part = if duration > self.passed { (self.step / (duration - self.passed)).min(1.0) } else { 1.0 };
        place.rotation = upright(place.rotation, ragdoll.up(), up, part);
        self.step = 0.0;
        place
    }
}

/// Turns something a part of the way so that an axis of it points `up`.
fn upright(rotation: Quat, axis: Vec3, up: Vec3, part: f32) -> Quat {
    /// Less than this, in radians, is upright already.
    const LEAST: f32 = 0.004_363_323;

    let now = rotation * axis;
    let angle = now.dot(up).clamp(-1.0, 1.0).acos();
    if angle <= LEAST {
        rotation
    } else if angle >= std::f32::consts::PI - LEAST {
        // The original gives up the heading of whom it finds upside down.
        Quat::IDENTITY
    } else {
        Quat::from_axis_angle(now.cross(up).normalize(), angle * part) * rotation
    }
}
