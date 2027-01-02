//! Fighting in the air.

use f4_core::{random::Random, settings::settings};
use f4_forms::combat::FlightStyle;

use super::{Temper, mix};

settings! {
    /// What those do who fight in the air, and for how long.
    pub struct Flight {
        /// Least time to fly around the enemy.
        min_orbit_time: f32 = Game("fCombatOrbitTimeMin", 3.0),
        /// Greatest time to fly around the enemy, for those who do not attack at all.
        max_orbit_time: f32 = Game("fCombatOrbitTimeMax", 12.0),
        /// Chance to dive at the enemy for styles with 0.
        min_dive_chance: f32 = Game("fCombatDiveBombChanceMin", 0.0),
        /// Chance to dive at the enemy for styles with 1.
        max_dive_chance: f32 = Game("fCombatDiveBombChanceMax", 1.0),
        /// Chance to hover for styles with 0.
        min_hover_chance: f32 = Game("fCombatHoverChanceMin", 0.0),
        /// Chance to hover for styles with 1.
        max_hover_chance: f32 = Game("fCombatHoverChanceMax", 1.0),
        /// Least time to hover.
        min_hover_time: f32 = Game("fCombatHoverTimeMin", 10.0),
        /// Greatest time to hover for styles with 1.
        max_hover_time: f32 = Game("fCombatHoverTimeMax", 120.0),
        /// Least time to move sideways while hovering.
        min_strafe_time: f32 = Game("fCombatHoverStrafeTimeMin", 0.0),
        /// Greatest time to move sideways while hovering for styles with 1.
        max_strafe_time: f32 = Game("fCombatHoverStrafeTimeMax", 0.0),
        /// Chance to land and attack for styles with 0.
        min_ground_attack_chance: f32 = Game("fCombatGroundAttackChanceMin", 0.0),
        /// Chance to land and attack for styles with 1.
        max_ground_attack_chance: f32 = Game("fCombatGroundAttackChanceMax", 1.0),
        /// Least time to attack on the ground.
        min_ground_attack_time: f32 = Game("fCombatGroundAttackTimeMin", 7.5),
        /// Greatest time to attack on the ground for styles with 1.
        max_ground_attack_time: f32 = Game("fCombatGroundAttackTimeMax", 15.0),
        /// Chance to attack from a perch for styles with 0.
        min_perch_attack_chance: f32 = Game("fCombatPerchAttackChanceMin", 0.0),
        /// Chance to attack from a perch for styles with 1.
        max_perch_attack_chance: f32 = Game("fCombatPerchAttackChanceMax", 1.0),
        /// Least time to attack from a perch.
        min_perch_attack_time: f32 = Game("fCombatPerchAttackTimeMin", 7.5),
        /// Greatest time to attack from a perch for styles with 1.
        max_perch_attack_time: f32 = Game("fCombatPerchAttackTimeMax", 15.0),
        /// Chance to attack while flying for styles with 0.
        min_flying_attack_chance: f32 = Game("fCombatFlyingAttackChanceMin", 0.0),
        /// Chance to attack while flying for styles with 1.
        max_flying_attack_chance: f32 = Game("fCombatFlyingAttackChanceMax", 1.0),
    }
}

/// A random time from `min` up to the part of the way to `max` that the style allows.
fn time(min: f32, max: f32, style: f32, random: &mut Random) -> f32 {
    random.between(min, mix(min, max, style))
}

impl Flight {
    /// How long they fly around the enemy. Those who attack more do so for a shorter time.
    pub fn orbit_time(&self, temper: &Temper, random: &mut Random) -> f32 {
        random.between(self.min_orbit_time, mix(self.max_orbit_time, self.min_orbit_time, temper.boldness()))
    }

    /// How likely they dive at the enemy.
    pub fn dive_chance(&self, style: &FlightStyle) -> f32 {
        mix(self.min_dive_chance, self.max_dive_chance, style.dive_bomb_chance)
    }

    /// How likely they hover.
    pub fn hover_chance(&self, style: &FlightStyle) -> f32 {
        mix(self.min_hover_chance, self.max_hover_chance, style.hover_chance)
    }

    /// How long they hover.
    pub fn hover_time(&self, style: &FlightStyle, random: &mut Random) -> f32 {
        time(self.min_hover_time, self.max_hover_time, style.hover_time, random)
    }

    /// How long they move sideways while they hover.
    pub fn strafe_time(&self, style: &FlightStyle, random: &mut Random) -> f32 {
        time(self.min_strafe_time, self.max_strafe_time, style.hover_time, random)
    }

    /// How likely they land and attack.
    pub fn ground_attack_chance(&self, style: &FlightStyle) -> f32 {
        mix(self.min_ground_attack_chance, self.max_ground_attack_chance, style.ground_attack_chance)
    }

    /// How long they attack on the ground.
    pub fn ground_attack_time(&self, style: &FlightStyle, random: &mut Random) -> f32 {
        time(self.min_ground_attack_time, self.max_ground_attack_time, style.ground_attack_time, random)
    }

    /// How likely they attack from a perch.
    pub fn perch_attack_chance(&self, style: &FlightStyle) -> f32 {
        mix(self.min_perch_attack_chance, self.max_perch_attack_chance, style.perch_attack_chance)
    }

    /// How long they attack from a perch.
    pub fn perch_attack_time(&self, style: &FlightStyle, random: &mut Random) -> f32 {
        time(self.min_perch_attack_time, self.max_perch_attack_time, style.perch_attack_time, random)
    }

    /// How likely they attack while they fly.
    pub fn flying_attack_chance(&self, style: &FlightStyle) -> f32 {
        mix(self.min_flying_attack_chance, self.max_flying_attack_chance, style.flying_attack_chance)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_forms::combat::FlightStyle;

    use super::Flight;

    #[test]
    fn hovering_lasts_as_long_as_the_style_allows() {
        let style = FlightStyle { hover_time: 0.5, ..FlightStyle::default() };
        let mut random = Random::new(1);
        for _ in 0..100 {
            let time = Flight::default().hover_time(&style, &mut random);
            assert!((10.0..65.0).contains(&time), "{time}");
        }
    }
}
