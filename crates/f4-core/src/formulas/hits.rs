//! What a hit does to the body, apart from its damage.

mod extra;

use super::{between, limit};
use crate::{random::Random, settings::settings};

/// Agility used to count here. The game now takes every actor to have this much.
const AGILITY: f32 = 50.0;

settings! {
    /// Whether an explosion knocks somebody down.
    pub struct Knockdown {
        /// Percentage of full health above which damage always knocks down.
        full_health_threshold: f32 = Game("fKnockdownBaseHealthThreshold", 75.0),
        /// Percentage of the health left above which damage may knock down.
        health_threshold: f32 = Game("fKnockdownCurrentHealthThreshold", 25.0),
        /// What each point of damage adds to the chance.
        damage_factor: f32 = Game("fKnockdownDamageMult", 0.3),
        /// Added to the chance, before agility lowers it.
        damage_base: f32 = Game("fKnockdownDamageBase", 0.0),
        /// What each point of agility lowers the chance by.
        agility_factor: f32 = Game("fKnockdownAgilMult", 1.0),
        /// By how much the chance is lowered without agility.
        agility_base: f32 = Game("fKnockdownAgilBase", 0.0),
        /// Largest chance, from 0 to 1.
        max_chance: f32 = Game("fKnockdownChance", 0.25),
    }
}

impl Knockdown {
    /// Whether `damage` knocks down somebody who has `health` left of `full_health`. It never does if
    /// it kills.
    pub fn happens(&self, damage: i32, health: f32, full_health: f32, random: &mut Random) -> bool {
        let damage = damage as f32;
        if !(health > 0.0 && health - damage > 0.0) {
            return false;
        }
        if damage / full_health * 100.0 > self.full_health_threshold {
            return true;
        }
        if damage / health * 100.0 > self.health_threshold {
            let chance =
                (damage * self.damage_factor + self.damage_base) / (AGILITY * self.agility_factor + self.agility_base);
            let chance = if chance >= self.max_chance { self.max_chance } else { chance };
            // The chance counts in whole tenths of a percent.
            ((random.below(u32::MAX) % 1000) as i32) < (chance * 1000.0) as i32
        } else {
            false
        }
    }
}

settings! {
    /// How fast a hit throws somebody back.
    pub struct Knockback {
        /// Speed for each point of damage.
        damage_factor: f32 = Game("fKnockbackDamageMult", 10.0),
        /// Added to the speed.
        damage_base: f32 = Game("fKnockbackDamageBase", 50.0),
        /// What each point of agility adds to the factor for all of it.
        agility_factor: f32 = Game("fKnockbackAgilMult", -0.008),
        /// The factor for all of it without agility.
        agility_base: f32 = Game("fKnockbackAgilBase", 1.0),
    }
}

impl Knockback {
    /// The speed for a hit of `damage`.
    pub fn speed(&self, damage: i32) -> f32 {
        (damage as f32 * self.damage_factor + self.damage_base) * (AGILITY * self.agility_factor + self.agility_base)
    }
}

settings! {
    /// How hard a deadly hit pushes the body.
    pub struct DeathForce {
        /// Damage up to which a blow has the smallest force.
        min_damage: f32 = Game("fDeathForceDamageMin", 0.0),
        /// Damage from which on a blow has the largest force.
        max_damage: f32 = Game("fDeathForceDamageMax", 50.0),
        /// Smallest force of a blow.
        min_force: f32 = Game("fDeathForceForceMin", 35.0),
        /// Largest force of a blow.
        max_force: f32 = Game("fDeathForceForceMax", 85.0),
        /// Damage up to which a shot has the smallest force.
        ranged_min_damage: f32 = Game("fDeathForceRangedDamageMin", 0.1),
        /// Damage from which on a shot has the largest force.
        ranged_max_damage: f32 = Game("fDeathForceRangedDamageMax", 10.0),
        /// Smallest force of a shot.
        ranged_min_force: f32 = Game("fDeathForceRangedForceMin", 20.0),
        /// Largest force of a shot.
        ranged_max_force: f32 = Game("fDeathForceRangedForceMax", 40.0),
    }
}

impl DeathForce {
    /// The force of a hit of `damage`, by a shot if `ranged`.
    pub fn of(&self, damage: f32, ranged: bool) -> f32 {
        let (min_damage, max_damage, min_force, max_force) = if ranged {
            (self.ranged_min_damage, self.ranged_max_damage, self.ranged_min_force, self.ranged_max_force)
        } else {
            (self.min_damage, self.max_damage, self.min_force, self.max_force)
        };
        between(min_force, max_force, limit((damage.abs() - min_damage) / (max_damage - min_damage), 0.0, 1.0))
    }
}

/// What a deadly hit does to the part of the body that it hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimbFate {
    /// It stays on.
    Whole,
    /// It comes off.
    Severed,
    /// It bursts.
    Exploded,
}

/// The chances of a [`LimbFate`] for one hit, in percent.
#[derive(Clone, Copy, Debug)]
pub struct LimbChances {
    /// For bursting. How it counts depends on `explode_as_is`.
    pub explode: i32,
    /// For coming off, added to the setting for it.
    pub sever: i32,
    /// Added to the chance for bursting.
    pub explode_bonus: i32,
    /// Whether `explode` is the chance itself. Otherwise it is a percentage of the setting's chance.
    pub explode_as_is: bool,
    /// Factor for both chances.
    pub factor: f32,
}

settings! {
    /// How often deadly hits tear bodies apart.
    pub struct Dismemberment {
        /// Chance for a part to burst, in percent.
        explode_chance: i32 = Game("iCombatExplodePartChance", 5),
        /// Chance for a part to come off, in percent.
        sever_chance: i32 = Game("iCombatDismemberPartChance", 25),
    }
}

impl Dismemberment {
    /// Decides what happens to the part that was hit. A weapon can `insist` on one result, which then
    /// replaces any result but [`LimbFate::Whole`].
    pub fn decide(&self, chances: LimbChances, insist: Option<LimbFate>, random: &mut Random) -> LimbFate {
        let LimbChances { explode, sever, explode_bonus, explode_as_is, factor } = chances;
        let roll = (random.below(u32::MAX) % 100) as f32;
        let explode = if explode_as_is {
            explode_bonus.wrapping_add(explode)
        } else {
            (explode_bonus.wrapping_add(self.explode_chance) as f32 * (explode as f32 * 0.01)) as i32
        };
        let fate = if roll < explode as f32 * factor {
            LimbFate::Exploded
        } else if roll < self.sever_chance.wrapping_add(sever) as f32 * factor {
            LimbFate::Severed
        } else {
            LimbFate::Whole
        };
        if fate == LimbFate::Whole { fate } else { insist.unwrap_or(fate) }
    }
}

settings! {
    /// Blood on the screen.
    pub struct ScreenBlood {
        /// Splatters for each point of damage.
        damage_factor: f32 = Game("fBloodSplatterCountDamageMult", 0.1),
        /// Added to that.
        damage_base: f32 = Game("fBloodSplatterCountDamageBase", 0.0),
        /// Also added to that.
        base: f32 = Game("fBloodSplatterCountBase", 2.0),
        /// By how much the number varies up and down.
        margin: f32 = Game("fBloodSplatterCountRandomMargin", 1.0),
    }
}

impl ScreenBlood {
    /// The number of splatters for a hit of `damage`.
    pub fn splatters(&self, damage: f32, random: &mut Random) -> u32 {
        let count = self.damage_factor * damage + self.damage_base + self.base;
        // Rounds towards zero, and to zero what is below it.
        (count + random.between(-self.margin, self.margin)) as u32
    }
}

settings! {
    /// Action points that blocking an attack costs.
    pub struct BlockCost {
        /// Points for each point of damage held off.
        damage_factor: f32 = Game("fActionPointsBlockDmgMult", 0.25),
        /// Points for each step of the attack's stagger, from 0 to 4.
        stagger_factor: f32 = Game("fActionPointsBlockStaggerMult", 5.0),
        /// Points for any block.
        base: f32 = Game("fActionPointsBlockBase", 10.0),
    }
}

impl BlockCost {
    /// The cost of holding off `part_blocked` of `damage` from an attack with `stagger`.
    pub fn action_points(&self, damage: f32, part_blocked: f32, stagger: u32) -> f32 {
        part_blocked * damage * self.damage_factor + (stagger as f32 * self.stagger_factor + self.base)
    }
}

settings! {
    /// The effect on the screen when something hits near the player.
    pub struct HitFlash {
        /// Distance beyond which there is none.
        max_distance: f32 = Game("fImpactShaderMaxDistance", 5000.0),
        /// Strength at that distance.
        min_strength: f32 = Game("fImpactShaderMinMagnitude", 0.1),
        /// Strength right at the player.
        max_strength: f32 = Game("fImpactShaderMaxMagnitude", 5.0),
    }
}

impl HitFlash {
    /// The strength for a hit at `distance` from the player.
    pub fn strength(&self, distance: f32) -> f32 {
        if distance > self.max_distance {
            0.0
        } else {
            super::between(self.min_strength, self.max_strength, 1.0 - distance / self.max_distance)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BlockCost, DeathForce, Dismemberment, LimbChances, LimbFate};
    use crate::random::Random;

    #[test]
    fn force_grows_with_damage() {
        let force = DeathForce::default();
        assert_eq!([0.0, 25.0, 1000.0].map(|damage| force.of(damage, false)), [35.0, 60.0, 85.0]);
    }

    #[test]
    fn weapons_replace_only_what_would_happen_anyway() {
        let mut random = Random::new(1);
        let mut decide = |factor, insist| {
            let chances = LimbChances { explode: 100, sever: 100, explode_bonus: 0, explode_as_is: true, factor };
            Dismemberment::default().decide(chances, insist, &mut random)
        };
        assert_eq!(decide(1.0, None), LimbFate::Exploded);
        assert_eq!(decide(1.0, Some(LimbFate::Severed)), LimbFate::Severed);
        assert_eq!(decide(0.0, Some(LimbFate::Severed)), LimbFate::Whole);
    }

    #[test]
    fn blocking_costs_action_points() {
        assert_eq!(BlockCost::default().action_points(100.0, 0.5, 2), 32.5);
    }
}
