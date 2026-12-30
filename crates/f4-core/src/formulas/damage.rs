//! How much damage an attack does and how much of it is held off.

use super::{between, limit};
use crate::settings::{Settings, Source, Value, settings};

/// How far a skill of `skill` percent brings a value from `min` to `max`.
fn by_skill(min: f32, max: f32, skill: f32) -> f32 {
    between(min, max, skill * 0.01)
}

settings! {
    /// What the skill that a weapon depends on does to its damage.
    pub struct SkillDamage {
        /// Factor for the player with a skill of 0.
        player_min: f32 = Game("fDamagePCSkillMin", 1.0),
        /// Factor for the player with a skill of 100.
        player_max: f32 = Game("fDamagePCSkillMax", 3.0),
        /// Factor for others with a skill of 0.
        min: f32 = Game("fDamageSkillMin", 1.0),
        /// Factor for others with a skill of 100.
        max: f32 = Game("fDamageSkillMax", 3.0),
    }
}

impl SkillDamage {
    /// The factor for the damage of an attacker with `skill`.
    pub fn factor(&self, skill: f32, is_player: bool) -> f32 {
        if is_player { by_skill(self.player_min, self.player_max, skill) } else { by_skill(self.min, self.max, skill) }
    }
}

/// What an attack is blocked with.
#[derive(Clone, Copy, Debug)]
pub enum BlockedWith {
    /// A shield.
    Shield {
        /// Bonus of the defender's perks for shields.
        perks: f32,
    },
    /// A weapon or bare hands.
    WeaponOrHands,
}

settings! {
    /// How much blocking an attack holds off.
    pub struct Blocking {
        /// Factor for a skill of 0.
        skill_min: f32 = Game("fArmorRatingBase", 1.0),
        /// Factor for a skill of 100.
        skill_max: f32 = Game("fArmorRatingMax", 2.5),
        /// Factor for the rating of a shield.
        shield_factor: f32 = Game("fShieldScalingFactor", 0.25),
        /// What any shield holds off.
        shield_base: f32 = Game("fShieldBaseFactor", 0.08),
        /// Factor for the rating of a weapon.
        weapon_factor: f32 = Game("fBlockWeaponScaling", 0.05),
        /// What any weapon holds off.
        weapon_base: f32 = Game("fBlockWeaponBase", 0.05),
        /// Factor for all of it against a power attack.
        power_attack_factor: f32 = Game("fBlockPowerAttackMult", 0.75),
    }
}

impl Blocking {
    /// The part of an attack's damage that a defender with `skill` holds off with something of `rating`.
    pub fn part_blocked(&self, with: BlockedWith, rating: f32, skill: f32, power_attack: bool) -> f32 {
        let skill = (self.skill_max - self.skill_min) * skill * 0.01 + self.skill_min;
        let blocked = match with {
            BlockedWith::Shield { perks } => (skill + perks) * rating * self.shield_factor + self.shield_base,
            BlockedWith::WeaponOrHands => skill * rating * self.weapon_factor + self.weapon_base,
        };
        if power_attack { blocked * self.power_attack_factor } else { blocked }
    }
}

/// How resistance to one type of damage weakens it. What counts is the ratio of damage to resistance,
/// so the same resistance helps less against stronger attacks.
#[derive(Clone, Copy, Debug)]
pub struct Resistance {
    /// Factor for the damage.
    pub damage_factor: f32,
    /// Added to the damage.
    pub damage_base: f32,
    /// Factor for the resistance.
    pub resistance_factor: f32,
    /// Added to the resistance.
    pub resistance_base: f32,
    /// Power to which the ratio is raised.
    pub exponent: f32,
    /// Smallest part of the damage that gets through.
    pub min_part: f32,
    /// Largest part of the damage that gets through, for any resistance above 0.
    pub max_part: f32,
}

impl Resistance {
    /// The part of `damage` that gets through `resistance`, from 0 to 1.
    pub fn part_let_through(&self, damage: f32, resistance: f32) -> f32 {
        if damage > 0.0 && resistance > 0.0 {
            let resistance = self.resistance_factor * resistance + self.resistance_base;
            let part = if resistance == 0.0 {
                0.0
            } else {
                ((self.damage_factor * damage + self.damage_base) / resistance).powf(self.exponent)
            };
            limit(part, self.min_part, self.max_part)
        } else if damage > 0.0 {
            1.0
        } else {
            part_let_through_percentage(resistance)
        }
    }
}

/// The part of any damage that gets through a resistance in percent, from 0 to 1. This is how all
/// resistances work that [`Resistances`] does not have.
pub fn part_let_through_percentage(resistance: f32) -> f32 {
    let held_off = if resistance > 0.0 { resistance } else { 0.0 } * 0.01;
    1.0 - if held_off > 1.0 { 1.0 } else { held_off }
}

macro_rules! resistances {
    ($($(#[$about:meta])* $field:ident: $name:literal,)*) => {
        /// The resistances for which it matters how strong the attack is.
        #[derive(Clone, Copy, Debug)]
        pub struct Resistances {
            $($(#[$about])* pub $field: Resistance,)*
        }

        impl Default for Resistances {
            fn default() -> Self {
                let resistance = Resistance {
                    damage_factor: 1.0,
                    damage_base: 0.0,
                    resistance_factor: 1.0,
                    resistance_base: 0.0,
                    exponent: 0.5,
                    min_part: 0.01,
                    max_part: 0.85,
                };
                Self { $($field: resistance,)* }
            }
        }

        impl Settings for Resistances {
            fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
                $(
                    let it = &mut self.$field;
                    for (name, value) in [
                        (concat!("f", $name, "DamageFactor"), &mut it.damage_factor),
                        (concat!("f", $name, "DamageBase"), &mut it.damage_base),
                        (concat!("f", $name, "ArmorFactor"), &mut it.resistance_factor),
                        (concat!("f", $name, "ArmorBase"), &mut it.resistance_base),
                        (concat!("f", $name, "ArmorDmgReductionExp"), &mut it.exponent),
                        (concat!("f", $name, "MinDamageReduction"), &mut it.min_part),
                        (concat!("f", $name, "MaxDamageReduction"), &mut it.max_part),
                    ] {
                        visit(Source::Game, name, value.into());
                    }
                )*
            }
        }
    };
}

resistances! {
    /// Bullets, blades and blows.
    physical: "Physical",
    /// Fire.
    fire: "Fire",
    /// Cold.
    frost: "Frost",
    /// Lasers and plasma.
    energy: "Energy",
    /// Electricity.
    electric: "Shock",
    /// Radiation, from outside and from food.
    radiation: "Rads",
    /// Poison.
    poison: "Poison",
}

#[cfg(test)]
mod tests {
    use super::{Resistances, part_let_through_percentage};

    #[test]
    fn resistance_counts_relative_to_the_damage() {
        let physical = Resistances::default().physical;
        assert_eq!(physical.part_let_through(50.0, 200.0), 0.5);
        assert_eq!(physical.part_let_through(100.0, 400.0), 0.5);
        assert_eq!(physical.part_let_through(100.0, 1.0), 0.85);
        assert_eq!(physical.part_let_through(100.0, 0.0), 1.0);
    }

    #[test]
    fn percentages_do_not_depend_on_the_damage() {
        assert_eq!(part_let_through_percentage(25.0), 0.75);
        assert_eq!(part_let_through_percentage(150.0), 0.0);
        assert_eq!(part_let_through_percentage(-10.0), 1.0);
    }
}
