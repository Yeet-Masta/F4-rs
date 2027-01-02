//! How somebody is moved beside their own steps.

use f4_core::maths::{AngleOrder, rotation::from_angles};
use glam::Vec3;

use crate::walk::{
    Body,
    correction::Nudge,
    saved::{Archive, Saved},
};

/// How fast somebody is moved beside their own steps, such as by the correction of an animation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    /// The velocity, seen from how they will stand after the frame.
    pub velocity: Vec3,
    /// How fast they are turned around each axis, in radians per second.
    pub turn: Vec3,
}

/// Adds up how somebody is moved beside their own steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drift {
    /// How far they have been moved and turned since [`Self::restart`].
    pub total: Nudge,
    /// How fast they were moved in the last frame.
    velocity: Vec3,
    /// How fast they were turned to the side in the last frame, in radians per second.
    turn: f32,
}

impl Drift {
    /// Begins to count anew, as another animation is corrected.
    pub fn restart(&mut self) {
        self.total = Nudge::default();
    }

    /// Adds what moves somebody in a frame, and gives how fast that is. Nothing if no part moves them.
    pub fn next(&mut self, nudges: &[Nudge], body: &Body, seconds: f32) -> Push {
        if nudges.is_empty() {
            return Push::default();
        }
        let sum = nudges.iter().fold(Nudge::default(), |sum, nudge| Nudge {
            translation: sum.translation + nudge.translation,
            rotation: sum.rotation + nudge.rotation,
        });
        let heading = Vec3::new(0.0, 0.0, body.angles.z + sum.rotation.z);
        let way = from_angles(AngleOrder::Zxy, heading).transpose() * sum.translation;
        let per_second = 1.0 / seconds;
        let push = Push { velocity: way * per_second, turn: sum.rotation * per_second };
        self.velocity = push.velocity;
        self.turn = sum.rotation.z / seconds;
        self.total.translation += sum.translation;
        self.total.rotation += sum.rotation;
        push
    }

    /// How fast somebody was moved in the last frame.
    pub fn velocity(&self) -> Vec3 {
        self.velocity
    }

    /// How fast they were turned to the side in the last frame, in radians per second.
    pub fn turn(&self) -> f32 {
        self.turn
    }
}

impl Saved for Drift {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.total.visit(archive);
        self.velocity.visit(archive);
        archive.number(&mut self.turn);
    }
}
