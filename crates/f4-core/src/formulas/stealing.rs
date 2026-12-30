//! Picking pockets.

use super::round;
use crate::settings::settings;

settings! {
    /// Chance to pick pockets, in percent.
    pub struct Pickpocketing {
        /// For each point of the thief's skill.
        thief_factor: f32 = Game("fPickPocketActorSkillMult", 5.0),
        /// For any thief.
        thief_base: f32 = Game("fPickPocketActorSkillBase", 50.0),
        /// For each point of the victim's skill.
        victim_factor: f32 = Game("fPickPocketTargetSkillMult", -5.0),
        /// For any victim.
        victim_base: f32 = Game("fPickPocketTargetSkillBase", 0.0),
        /// For each cap that the loot is worth.
        value_factor: f32 = Game("fPickPocketAmountMult", -0.25),
        /// For any value.
        value_base: f32 = Game("fPickPocketAmountBase", 0.0),
        /// For each unit of the loot's weight.
        weight_factor: f32 = Game("fPickPocketWeightMult", -0.5),
        /// For any weight.
        weight_base: f32 = Game("fPickPocketWeightBase", 0.0),
        /// Factor for putting something into the pocket instead.
        placing_factor: f32 = Game("fPickPocketPlantChanceMult", 1.0),
        /// Least chance.
        min_chance: f32 = Game("fPickPocketMinChance", 5.0),
        /// Greatest chance.
        max_chance: f32 = Game("fPickPocketMaxChance", 95.0),
    }
}

/// What a thief takes or leaves.
#[derive(Clone, Copy, Debug)]
pub struct Loot {
    /// What it is worth.
    pub value: u32,
    /// What it weighs.
    pub weight: f32,
}

impl Pickpocketing {
    /// Chance in whole percent that a thief gets away with it.
    pub fn chance(
        &self,
        [thief_skill, victim_skill]: [f32; 2],
        loot: Loot,
        placing: bool,
        perks: impl FnOnce(f32) -> f32,
    ) -> i32 {
        let chance = perks(
            self.thief_factor * thief_skill
                + self.thief_base
                + (self.victim_factor * victim_skill + self.victim_base)
                + (loot.value as f32 * self.value_factor + self.value_base)
                + (self.weight_factor * loot.weight + self.weight_base),
        );
        let chance = if placing { chance * self.placing_factor } else { chance };
        round(if chance > self.max_chance {
            self.max_chance
        } else if chance >= self.min_chance {
            chance
        } else {
            self.min_chance
        })
    }
}
