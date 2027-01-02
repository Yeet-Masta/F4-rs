//! The middle of the world outside.

use f4_physics::METER;
use glam::Vec3;

/// How the middle of a world goes along with somebody who walks through it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roaming {
    /// How far the middle may be from the middle of everything, so that nothing of it is beyond the border, in meters.
    farthest: f32,
}

impl Roaming {
    /// How far somebody can go along an axis before the middle follows, in units of the game.
    const LEEWAY: f32 = 63_488.0;
    /// How far bodies are told apart from the middle on, in units of the game: half the size of the world.
    const SIGHT: f32 = 73_728.0;
    /// The middle does not move for less than this, in meters.
    const WORTH_IT: f32 = 0.5;

    /// Where the middle has to be for somebody, if that is somewhere else than now. Both are in units of the game.
    pub fn follow(&self, now: Vec3, somebody: Vec3) -> Option<Vec3> {
        let (now, somebody) = (now / METER, somebody / METER);
        let is_far = (somebody - now).abs().cmpge(Vec3::splat(Self::LEEWAY / METER)).any();
        let new = somebody.clamp(Vec3::splat(-self.farthest), Vec3::splat(self.farthest));
        let is_worth_it = (new - now).abs().cmpgt(Vec3::splat(Self::WORTH_IT)).any();
        (is_far && is_worth_it).then_some(new * METER)
    }
}

impl Default for Roaming {
    /// For worlds that reach as far from their middle as the setting `iNumCellWorldExtents` has it for the game.
    fn default() -> Self {
        /// Half of the width of a world, in units of the game.
        const WORLD: f32 = 262_144.0;
        Self { farthest: (WORLD - Self::SIGHT) / METER }
    }
}
