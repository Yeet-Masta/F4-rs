//! How hard somebody falls.

use f4_core::{maths, settings::settings};
use glam::Vec3;

settings! {
    /// What falling does.
    pub struct Falls {
        /// How far the player falls without harm, in game units.
        player_height: f32 = Game("fJumpFallHeightMin", 600.0),
        /// The factor for how much farther the player falls.
        player_factor: f32 = Game("fJumpFallHeightMult", 0.1),
        /// The power to which that is raised.
        player_exponent: f32 = Game("fJumpFallHeightExponent", 1.65),
        /// How far others fall without harm.
        height: f32 = Game("fJumpFallHeightMinNPC", 300.0),
        /// The factor for how much farther others fall.
        factor: f32 = Game("fJumpFallHeightMultNPC", 0.1),
        /// The power to which that is raised.
        exponent: f32 = Game("fJumpFallHeightExponentNPC", 1.65),
        /// How much of the body water has to cover, as a part of its height, so that nobody is harmed.
        soft_water: f32 = Game("fShouldersUnderwaterThreshold", 0.7),
    }
}

/// A fall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fall {
    /// Whether it is the player who falls.
    pub is_player: bool,
    /// How far, in game units.
    pub distance: f32,
    /// How much of the body is under water at its end, as a part of its height.
    pub depth: f32,
}

impl Falls {
    /// How much of the height without harm counts for a ragdoll that tumbles down.
    pub const TUMBLING: f32 = 0.25;

    /// The damage of a fall, before armor.
    ///
    /// `part` of the height without harm counts: all of it for who jumps, and [`TUMBLING`](Self::TUMBLING). `perks` can
    /// change the damage (entry point 58), and are only asked if there is some.
    pub fn damage(&self, fall: &Fall, part: f32, perks: impl FnOnce(f32) -> f32) -> f32 {
        let (height, factor, exponent) = if fall.is_player {
            (self.player_height, self.player_factor, self.player_exponent)
        } else {
            (self.height, self.factor, self.exponent)
        };
        let harmless = height * part;
        if fall.distance <= 0.0 || fall.depth >= self.soft_water || fall.distance <= harmless {
            return 0.0;
        }
        perks(((fall.distance - harmless) * factor).powf(exponent))
    }
}

/// How fast parts of a ragdoll move, in meters per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// The head, if it has a body of its own in physics.
    pub head: f32,
    /// The first part of the body that physics knows.
    pub root: f32,
}

impl Motion {
    /// Whether somebody lies still enough to get up. In water, more counts as still.
    pub fn is_rest(&self, is_in_water: bool) -> bool {
        /// Squares of speeds.
        const STILL: f32 = 0.025;
        const STILL_IN_WATER: f32 = 0.15;

        let fastest = (self.head * self.head).max(self.root * self.root);
        fastest < if is_in_water { STILL_IN_WATER } else { STILL }
    }
}

/// Turns the way that the bones have gone in a frame by the angle of somebody, so that it holds in the world.
///
/// It turns against the clock as seen from above, while headings go with it, as in the original.
pub fn turn_movement(way: Vec3, angle: f32) -> Vec3 {
    maths::rotation::from_axis(Vec3::NEG_Z, angle) * way
}
