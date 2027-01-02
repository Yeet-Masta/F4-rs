//! Attacking with magic, and healing oneself.

use f4_core::{random::Random, settings::settings};

use super::{Temper, mix};

settings! {
    /// Spells that work at once.
    pub struct ImmediateCast {
        /// Chance for those who do not attack.
        min_chance: f32 = Game("fCombatCastImmediateOffensiveMagicChanceMin", 0.05),
        /// Chance for those who attack most.
        max_chance: f32 = Game("fCombatCastImmediateOffensiveMagicChanceMax", 0.75),
        /// Room between the two within which a spell is not held for long.
        near: f32 = Game("fCombatCastImmediateOffensiveMagicHoldTimeMinDistance", 256.0),
        /// Least time to hold a spell, for everybody.
        min_hold: f32 = Game("fCombatCastImmediateOffensiveMagicHoldTimeAbsoluteMin", 0.1),
        /// Greatest time to hold a spell for those who attack most.
        bold_hold: f32 = Game("fCombatCastImmediateOffensiveMagicHoldTimeMin", 0.5),
        /// Greatest time to hold a spell for those who do not attack.
        calm_hold: f32 = Game("fCombatCastImmediateOffensiveMagicHoldTimeMax", 1.5),
    }
}

impl ImmediateCast {
    /// How likely they cast one.
    pub fn chance(&self, temper: &Temper) -> f32 {
        mix(self.min_chance, self.max_chance, temper.boldness())
    }

    /// How long they hold one that is ready. `extents` is how much of the distance the two bodies take up.
    pub fn hold_time(&self, temper: &Temper, extents: f32, distance_squared: f32, random: &mut Random) -> f32 {
        let near = extents + self.near;
        let boldness = if distance_squared < near * near { 1.0 } else { temper.boldness() };
        random.between(self.min_hold, mix(self.calm_hold, self.bold_hold, boldness))
    }
}

settings! {
    /// Spells that work for as long as somebody casts them.
    pub struct ConcentrationCast {
        /// Chance for those who do not attack.
        min_chance: f32 = Game("fCombatCastConcentrationOffensiveMagicChanceMin", 0.25),
        /// Chance for those who attack most.
        max_chance: f32 = Game("fCombatCastConcentrationOffensiveMagicChanceMax", 1.0),
        /// Least time to cast.
        min_time: f32 = Game("fCombatCastConcentrationOffensiveMagicCastTimeMin", 4.0),
        /// Greatest time to cast for those who attack most.
        max_time: f32 = Game("fCombatCastConcentrationOffensiveMagicCastTimeMax", 10.0),
        /// Least time to wait for the next one.
        min_wait: f32 = Game("fCombatCastConcentrationOffensiveMagicWaitTimeMin", 0.5),
        /// Greatest time to wait for the next one for those who do not attack.
        max_wait: f32 = Game("fCombatCastConcentrationOffensiveMagicWaitTimeMax", 2.5),
    }
}

impl ConcentrationCast {
    /// How likely they cast one.
    pub fn chance(&self, temper: &Temper) -> f32 {
        mix(self.min_chance, self.max_chance, temper.boldness())
    }

    /// How long they cast one that takes `charge_time` before it works.
    pub fn cast_time(&self, temper: &Temper, charge_time: f32, random: &mut Random) -> f32 {
        random.between(self.min_time, mix(self.min_time, self.max_time, temper.boldness())) + charge_time
    }

    /// How long they wait before the next one, which takes `charge_time` itself.
    pub fn wait(&self, temper: &Temper, charge_time: f32, random: &mut Random) -> f32 {
        let time = random.between(self.min_wait, mix(self.max_wait, self.min_wait, temper.boldness()));
        (time - charge_time).max(self.min_wait)
    }
}

settings! {
    /// Healing during a fight. Other actor values are not restored this way.
    pub struct Healing {
        /// Part of their health below which those heal who do not protect themselves.
        min_health: f32 = Game("fCombatRestoreHealthPercentMin", 0.0),
        /// Part of their health below which those heal who protect themselves most.
        max_health: f32 = Game("fCombatRestoreHealthPercentMax", 0.5),
        /// Time until they may heal again.
        pause: f32 = Game("fCombatRestoreHealthRestrictTime", 15.0),
    }
}

impl Healing {
    /// Below which part of their health they heal.
    pub fn health_part(&self, temper: &Temper) -> f32 {
        mix(self.min_health, self.max_health, temper.defensive)
    }

    /// How long they have to wait until they may heal again.
    pub fn pause(&self) -> f32 {
        self.pause
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;

    use super::{ConcentrationCast, Healing, ImmediateCast};
    use crate::combat::formulas::Temper;

    const CALM: Temper = Temper { offensive: 0.0, defensive: 0.5, restraint: 1.0 };

    #[test]
    fn spells_are_not_held_for_long_near_the_target() {
        let cast = ImmediateCast { min_hold: 1.5, bold_hold: 1.5, calm_hold: 1.5, ..ImmediateCast::default() };
        assert_eq!(cast.hold_time(&CALM, 0.0, 1.0, &mut Random::new(1)), 1.5);
        for _ in 0..100 {
            let time = ImmediateCast::default().hold_time(&CALM, 100.0, 355.0 * 355.0, &mut Random::new(1));
            assert!((0.1..0.5).contains(&time), "{time}");
        }
    }

    #[test]
    fn charging_counts_as_waiting() {
        assert_eq!(ConcentrationCast::default().wait(&CALM, 5.0, &mut Random::new(1)), 0.5);
        assert_eq!(Healing::default().health_part(&CALM), 0.25);
    }
}
