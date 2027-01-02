//! How the game holds back what one sees and hears of hits when frames take long.

use bitflags::bitflags;
use f4_core::settings::settings;

bitflags! {
    /// What the game leaves out for somebody. The bits are those of the original.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Restraint: u32 {
        /// No sounds, as they are far away.
        const NO_SOUNDS = 1;
        /// No blood and no sparks, as they are far away.
        const FAR = 1 << 1;
        /// They are dead and far away.
        const DEAD = 1 << 2;
        /// The frame took so long that nobody gets anything. The hits of the player do not care for it.
        const SEVERE = 1 << 3;
        /// Each of those for which there are no effects.
        const NO_EFFECTS = Self::FAR.bits() | Self::DEAD.bits() | Self::SEVERE.bits();
        /// Each of those for which there are no sounds.
        const SILENT = Self::NO_SOUNDS.bits() | Self::SEVERE.bits();
    }
}

settings! {
    /// From how many seconds in a frame on the game holds back.
    pub struct RestraintRules {
        /// For those far away.
        some: f32 = Ini("fHitEffectThresholdMod:Combat", 0.04),
        /// For everybody.
        all: f32 = Ini("fHitEffectThresholdSevere:Combat", 0.043),
    }
}

/// What decides how much the game holds back for somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlowFrame {
    /// How long the last frame took.
    pub seconds: f32,
    /// Whether they are among those at whom the game looks most closely. It holds back only for these.
    pub is_close: bool,
    /// How far they are from the camera in game units, if they have a capsule that walks.
    pub distance: Option<f32>,
}

impl RestraintRules {
    /// What the game leaves out for somebody.
    pub fn of(&self, frame: &SlowFrame, is_dead: bool) -> Restraint {
        /// How far away one has to be, in game units: a third of a cell.
        const FAR: f32 = 4096.0 * 0.33;

        let mut restraint = Restraint::empty();
        if !frame.is_close || frame.seconds < self.some {
            return restraint;
        }
        let is_far = frame.distance.is_some_and(|distance| distance > FAR);
        restraint.set(Restraint::SEVERE, frame.seconds >= self.all);
        restraint.set(Restraint::DEAD, is_dead && is_far);
        if is_far && !restraint.is_empty() {
            restraint |= Restraint::NO_SOUNDS | Restraint::FAR;
        }
        restraint
    }
}
