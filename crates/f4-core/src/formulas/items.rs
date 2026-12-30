//! Condition of items, brewing, and what hits charge.

use super::positive;
use crate::settings::settings;

settings! {
    /// What the condition of an item does. Items in the worst condition have 1 or the lowest value, and
    /// better ones more.
    pub struct Condition {
        /// Lowest condition.
        lowest: f32 = Game("fHealthDataValue1", 1.1),
        /// Highest condition.
        highest: f32 = Game("fHealthDataValue6", 1.6),
        /// Factor for the damage of weapons in the highest condition.
        weapon_max: f32 = Game("fSmithingWeaponMax", 10.0),
        /// Factor for the resistance of armor in the highest condition.
        armor_max: f32 = Game("fSmithingArmorMax", 10.0),
    }
}

impl Condition {
    /// Value of an item that is worth `value` in a condition of 1.
    pub fn value(&self, value: f32, condition: f32) -> f32 {
        let highest = self.highest - self.lowest + self.lowest;
        if highest > 1.0 { ((condition - 1.0) / (highest - 1.0) + 1.0) * value } else { value }
    }

    /// Factor for the damage of a weapon.
    pub fn weapon_factor(&self, condition: f32) -> f32 {
        positive(self.factor(condition, self.weapon_max))
    }

    /// Factor for the resistance of armor. Armor for the chest gets twice as much.
    pub fn armor_factor(&self, condition: f32, is_for_chest: bool) -> f32 {
        let factor = self.factor(condition, self.armor_max);
        positive(if is_for_chest { factor * 2.0 } else { factor })
    }

    fn factor(&self, condition: f32, max: f32) -> f32 {
        let range = self.highest - self.lowest;
        let range = if range == 0.0 { 1.0 } else { range };
        (condition - self.lowest) / range * (max - 1.0) + 1.0
    }
}

settings! {
    /// What a hit in V.A.T.S. adds to the charge for a critical hit.
    pub struct CriticalCharge {
        /// For each point of luck.
        luck_factor: f32 = Game("fVATSCriticalChargeMult", 1.5),
        /// Without luck.
        base: f32 = Game("fVATSCriticalChargeBase", 5.0),
        /// Factor for the bonus of the weapon.
        weapon_factor: f32 = Game("fVATSCriticalChargeBonusMult", 1.0),
    }
}

impl CriticalCharge {
    /// What a hit of somebody with `luck` adds, before perks. `weapon_bonus` is nothing without a weapon.
    pub fn of_hit(&self, luck: f32, weapon_bonus: Option<f32>) -> f32 {
        let charge = luck * self.luck_factor + self.base;
        weapon_bonus.map_or(charge, |bonus| charge + bonus * self.weapon_factor)
    }
}

settings! {
    /// Taking things apart.
    pub struct Scrapping {
        /// Part of the components that is left of things that can be built, before perks.
        buildable_factor: f32 = Game("fBuildableScrapCountMultBase", 0.5),
    }
}

impl Scrapping {
    /// Number of components that something made of `count` gives. `perks` change the part that is left,
    /// and `component_factor` is what the game's data says about the component.
    pub fn count(
        &self,
        count: u32,
        can_be_built: bool,
        component_factor: Option<f32>,
        perks: impl FnOnce(f32) -> f32,
    ) -> u32 {
        let count = (count as f32 * perks(if can_be_built { self.buildable_factor } else { 1.0 })) as i64 as u32;
        component_factor.map_or(count, |factor| (count as f32 * factor).floor() as i64 as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::{Condition, Scrapping};

    #[test]
    fn condition_raises_value_and_factors() {
        let condition = Condition::default();
        assert_eq!(condition.weapon_factor(condition.lowest), 1.0);
        assert_eq!(condition.armor_factor(condition.lowest, true), 2.0);
        assert_eq!(condition.value(100.0, 1.0), 100.0);
        assert!(condition.value(100.0, 1.5) > 100.0);
    }

    #[test]
    fn half_of_built_things_is_left() {
        let scrapping = Scrapping::default();
        assert_eq!(scrapping.count(9, true, None, |part| part), 4);
        assert_eq!(scrapping.count(9, false, Some(0.5), |part| part), 4);
    }
}
