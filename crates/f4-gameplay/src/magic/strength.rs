//! How strong and how long an effect is when it works on somebody.

use f4_core::formulas::difficulty::{Difficulty, DifficultyFactors};

use super::{Effect, EffectFlags, MagicItem};

/// How strong and how long an effect works.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength {
    /// How strong it is.
    pub magnitude: f32,
    /// How long it works, in seconds.
    pub duration: f32,
}

impl Strength {
    /// What the record says.
    pub fn of(effect: &Effect<'_>) -> Self {
        Self { magnitude: effect.magnitude(), duration: effect.duration() as f32 }
    }

    /// The strength after `factor` changed it, for example the part that resistances let through.
    ///
    /// It changes the magnitude, or the duration of effects without one. With both hands, it changes what the effect
    /// says. Some magic is [always the same](MagicItem::strength_varies), and a factor below 0 changes nothing.
    #[must_use]
    pub fn scaled(self, item: &MagicItem<'_>, effect: &Effect<'_>, factor: f32, with_both_hands: bool) -> Self {
        let flags = effect.flags();
        let has_neither = flags.contains(EffectFlags::NO_DURATION | EffectFlags::NO_MAGNITUDE);
        if !item.strength_varies() || has_neither || factor.is_nan() || factor < 0.0 {
            return self;
        }
        let changes_duration = flags.contains(EffectFlags::NO_MAGNITUDE)
            || with_both_hands && flags.contains(EffectFlags::DUAL_CASTING_CHANGES_DURATION);
        let changes_magnitude =
            !changes_duration || with_both_hands && flags.contains(EffectFlags::DUAL_CASTING_CHANGES_MAGNITUDE);
        Self {
            magnitude: if changes_magnitude { self.magnitude * factor } else { self.magnitude },
            duration: if changes_duration { self.duration * factor } else { self.duration },
        }
    }

    /// The strength for the player, as some effects depend on the difficulty.
    #[must_use]
    pub fn for_player(self, effect: &Effect<'_>, factors: &DifficultyFactors, difficulty: Difficulty) -> Self {
        let flags = effect.flags();
        let factors = factors.effects(difficulty, flags.contains(EffectFlags::HOSTILE));
        let changed = |flag, number, factor| if flags.contains(flag) { number * factor } else { number };
        Self {
            magnitude: changed(EffectFlags::DIFFICULTY_CHANGES_MAGNITUDE, self.magnitude, factors.magnitude),
            duration: changed(EffectFlags::DIFFICULTY_CHANGES_DURATION, self.duration, factors.duration),
        }
    }
}
