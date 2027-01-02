//! What attacks cost.

use f4_core::settings::settings;

settings! {
    /// How many action points an attack costs.
    pub struct AttackCost {
        /// A blow with a gun or a shield.
        bash: f32 = Game("fActionPointsBashBase", 5.0),
        /// A strong one.
        power_bash: f32 = Game("fActionPointsPowerBashBase", 10.0),
        /// A strong attack with a weapon without weight.
        base: f32 = Game("fActionPointsAttackWeaponBase", 7.0),
        /// What each point of weight adds to that.
        per_weight: f32 = Game("fActionPointsAttackWeaponMult", 0.1),
        /// The factor for both.
        power_factor: f32 = Game("fPowerAttackActionPointsPenalty", 5.0),
    }
}

impl AttackCost {
    /// What an attack costs before perks and the attack itself change that. Ordinary ones cost nothing. Fists, and
    /// whatever weighs nothing, count as if they had a weight of 1.
    pub fn of(&self, is_bash: bool, is_power: bool, weight: Option<f32>) -> f32 {
        match (is_bash, is_power) {
            (true, true) => self.power_bash,
            (true, false) => self.bash,
            (false, true) => {
                let weight = weight.filter(|&weight| weight > 0.0).unwrap_or(1.0);
                (self.per_weight * weight + self.base) * self.power_factor
            }
            (false, false) => 0.0,
        }
    }
}
