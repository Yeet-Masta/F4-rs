//! Health that effects such as that of a stimpak still give back to the player.
//!
//! The meter of health shows it behind what the player has, and the Pip-Boy shows it as well.

use f4_forms::{
    FormId,
    magic::{Archetype, MagicEffect},
};

/// An effect that works on the player, or worked until now.
#[derive(Clone, Copy, Debug)]
pub struct Healing<'a> {
    /// The effect.
    pub effect: &'a MagicEffect,
    /// Its strength for the player and how many seconds it lasts, as menus show them:
    /// [`strength`](crate::pipboy::person::strength::strength).
    pub strength: [f32; 2],
    /// For how many seconds it has worked.
    pub elapsed: f32,
    /// Whether all its conditions are true, for the player on themselves.
    pub is_affected: bool,
}

impl Healing<'_> {
    /// The share of all their health that the player still gets from it. `unhurt_health` is what they have without damage.
    ///
    /// A stimpak without a duration gives no number, as in the original.
    pub fn share(&self, unhurt_health: f32) -> f32 {
        /// The actor value for health.
        const HEALTH: FormId = FormId(0x2d4);
        /// The flag of an effect that is undone when it ends.
        const RECOVERS: u32 = 1 << 1;
        const PERCENT: f32 = 0.01;

        let Self { effect, strength: [magnitude, seconds], elapsed, .. } = *self;
        let still_coming = magnitude * (seconds - elapsed);
        match effect.archetype {
            // Its strength is in percent, and for its whole duration.
            Some(Archetype::Stimpak) => still_coming / seconds * PERCENT,
            Some(Archetype::ValueModifier)
                if seconds > 0.0
                    && effect.flags & RECOVERS == 0
                    && effect.value.is_some_and(|value| value.id == HEALTH)
                    && unhurt_health != 0.0 =>
            {
                still_coming / unhurt_health
            }
            _ => 0.0,
        }
    }
}

/// The share of all their health that the player still gets from these effects, without those that menus hide.
pub fn coming_health<'a>(effects: impl IntoIterator<Item = Healing<'a>>, unhurt_health: f32) -> f32 {
    /// The flag of an effect that menus do not show.
    const IS_HIDDEN: u32 = 1 << 15;
    let shown = effects.into_iter().filter(|healing| healing.effect.flags & IS_HIDDEN == 0 && healing.is_affected);
    shown.fold(0.0, |sum, healing| sum + healing.share(unhurt_health))
}
