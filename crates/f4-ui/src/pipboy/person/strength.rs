//! How strong an effect is for the player, as menus show it.

use f4_core::formulas::difficulty::EffectFactors;
use f4_forms::magic::{AppliedEffect, Archetype, MagicEffect};

use super::value;

/// A number of an effect that perks can change. Each of them has an entry point of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Asked {
    /// How long the player's magic works: `Mod Spell Duration`.
    Duration,
    /// How long magic works on the player: `Mod Incoming Spell Duration`.
    IncomingDuration,
    /// How strong the player's magic is: `Mod Spell Magnitude`.
    Magnitude,
    /// How strong magic on the player is: `Mod Incoming Spell Magnitude`.
    IncomingMagnitude,
}

/// What changes how strong an effect is for the player.
pub struct Changed<'a> {
    /// What perks make of a number.
    pub by_perks: &'a dyn Fn(Asked, f32) -> f32,
    /// What the difficulty multiplies effects by. Only those that say so are changed by it.
    pub by_difficulty: EffectFactors,
    /// The part that the player's resistances let through.
    pub by_resistances: f32,
}

/// The strength of an effect and its duration in seconds, as its magic says.
pub fn own_strength(applied: &AppliedEffect, effect: &MagicEffect) -> [f32; 2] {
    let counts = |flag| effect.flags & flag == 0;
    [
        if counts(MagicEffect::HAS_NO_MAGNITUDE) { applied.magnitude } else { 0.0 },
        // Seconds that are too many for the game are fewer than none.
        if counts(MagicEffect::HAS_NO_DURATION) { applied.duration.cast_signed() as f32 } else { 0.0 },
    ]
}

/// The strength of an effect for the player, and how many seconds it lasts.
///
/// Whatever lowers a value has a strength below 0, and so has what adds radiation. A stimpak says how much health it gives
/// back in all.
pub fn strength(applied: &AppliedEffect, effect: &MagicEffect, changed: &Changed<'_>) -> [f32; 2] {
    /// Flags of effects: that they lower a value, and what the difficulty changes.
    const IS_DETRIMENTAL: u32 = 1 << 2;
    const DIFFICULTY_CHANGES_MAGNITUDE: u32 = 1 << 19;
    const DIFFICULTY_CHANGES_DURATION: u32 = 1 << 20;

    let has = |flag| effect.flags & flag != 0;
    let is_endless = has(MagicEffect::HAS_NO_DURATION);
    let [mut magnitude, mut duration] = own_strength(applied, effect);
    if !is_endless && !has(MagicEffect::HAS_NO_MAGNITUDE) {
        duration += effect.taper_seconds;
    }

    let lasts = duration != 0.0 && !is_endless;
    if lasts {
        duration = (changed.by_perks)(Asked::Duration, duration);
        duration = (changed.by_perks)(Asked::IncomingDuration, duration);
    }
    magnitude = (changed.by_perks)(Asked::Magnitude, magnitude);
    magnitude = (changed.by_perks)(Asked::IncomingMagnitude, magnitude);
    if has(DIFFICULTY_CHANGES_MAGNITUDE) {
        magnitude *= changed.by_difficulty.magnitude;
    }
    if has(DIFFICULTY_CHANGES_DURATION) {
        duration *= changed.by_difficulty.duration;
    }
    magnitude *= changed.by_resistances;
    duration *= changed.by_resistances;

    if effect.archetype == Some(Archetype::Stimpak) && lasts {
        magnitude *= duration;
    }
    if has(IS_DETRIMENTAL) {
        magnitude = -magnitude;
    }
    if effect.value.is_some_and(|changes| changes.id == value::RADIATION) {
        magnitude = -magnitude;
    }
    [magnitude, duration]
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::difficulty::EffectFactors;
    use f4_forms::{
        FormId, Link,
        condition::Conditions,
        magic::{AppliedEffect, Archetype, MagicEffect},
    };

    use super::{Changed, strength};

    #[test]
    fn a_stimpak_says_what_it_gives_back_in_all() {
        let applied = AppliedEffect {
            effect: Link::new(FormId(1)),
            magnitude: 6.0,
            area: 0,
            duration: 4,
            conditions: Conditions::default(),
        };
        let changed = Changed {
            by_perks: &|_, number| number,
            by_difficulty: EffectFactors { magnitude: 0.0, duration: 0.0 },
            by_resistances: 0.5,
        };
        let stimpak = MagicEffect { archetype: Some(Archetype::Stimpak), taper_seconds: 1.0, ..MagicEffect::default() };
        assert_eq!(strength(&applied, &stimpak, &changed), [7.5, 2.5]);
        let endless = MagicEffect { flags: MagicEffect::HAS_NO_DURATION | 1 << 2, ..stimpak };
        assert_eq!(strength(&applied, &endless, &changed), [-3.0, 0.0]);
    }
}
