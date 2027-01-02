//! The step that somebody made in the last frame.

use f4_core::maths::{AngleOrder, rotation::from_angles};
use glam::Vec3;

use crate::walk::{
    Body, Step,
    saved::{Archive, Saved},
};

/// How somebody began to move in a frame.
///
/// In the next one, steering goes on from here and not from how the body really moves, which something could have
/// stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LastStep {
    /// How they were to move.
    pub step: Step,
    /// Where they were before.
    pub position: Vec3,
    /// How they stood before.
    pub angles: Vec3,
    /// How long the frame took.
    pub seconds: f32,
    /// How far they were really moved, seen from the body, if somebody has noted that.
    pub way: Option<Vec3>,
}

impl LastStep {
    /// Remembers a step of somebody who stands like this before it.
    pub fn new(step: Step, body: &Body, seconds: f32) -> Self {
        Self { step, position: body.position, angles: body.angles, seconds, way: None }
    }

    /// Where the step should have led.
    pub fn destination(&self) -> Vec3 {
        let body = from_angles(AngleOrder::Zxy, self.angles);
        let way = self.way.map_or_else(
            || {
                let direction = body * from_angles(AngleOrder::Zxy, self.step.motion.direction);
                direction * Vec3::Y * self.step.motion.speed * self.seconds
            },
            |way| body * way,
        );
        self.position + way
    }
}

impl Saved for LastStep {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.step.motion.visit(archive);
        self.step.turn.visit(archive);
        self.position.visit(archive);
        self.angles.visit(archive);
        archive.number(&mut self.seconds);
        let mut has_way = self.way.is_some();
        archive.flag(&mut has_way);
        if has_way {
            let mut way = self.way.unwrap_or_default();
            way.visit(archive);
            self.way = Some(way);
        } else {
            self.way = None;
        }
    }
}
