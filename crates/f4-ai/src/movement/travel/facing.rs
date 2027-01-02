//! Whether somebody already looks at another one well enough to begin a scene with them.

use std::f32::consts::{PI, TAU};

use f4_core::{maths, settings::settings};
use glam::Vec3;

settings! {
    /// How far somebody can look past another one with whom they begin a scene, in degrees.
    pub struct FacingSettings {
        /// While they stand.
        standing: f32 = Game("fAIMinAngleRangeToStartSceneDialogue", 10.0),
        /// While they go.
        moving: f32 = Game("fAIMaxAngleRangeMovingToStartSceneDialogue", 80.0),
    }
}

/// The head of somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// Where it is.
    pub position: Vec3,
    /// Which way it points.
    pub heading: f32,
    /// How fast they go, in game units per second.
    pub speed: f32,
    /// Whether the one whom they look at is too far to the side for their neck. Nobody whose head does not turn says
    /// so.
    pub is_out_of_reach: bool,
}

impl Head {
    /// Whether they look at somebody at a position. Only who would have to turn more than their neck can does not.
    pub fn looks_at(&self, position: Vec3, settings: &FacingSettings) -> bool {
        /// Who is as fast as this moves.
        const SLOWEST: f32 = 5.0;

        let most = if self.speed >= SLOWEST { settings.moving } else { settings.standing };
        // Nobody looks straight up or down.
        let is_ahead = maths::raw_heading(position - self.position).is_some_and(|heading| {
            let way = (heading - self.heading).abs();
            let way = if way > PI { TAU - way } else { way };
            way.to_degrees().abs() <= most
        });
        is_ahead || !self.is_out_of_reach
    }
}
