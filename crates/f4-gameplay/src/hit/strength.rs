//! How strong an attack is before anything holds it off.

use f4_ai::values::Known;
use f4_core::{
    formulas::{
        damage::{Resistances, SkillDamage, part_let_through_percentage},
        items::Condition,
    },
    settings::{Settings, Source, Value, settings},
};
use f4_forms::{
    Form, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
    body::BodyParts,
    equipment::{Ammo, WeaponKind, WeaponStats},
    instance::MadeWeapon,
};

use super::{Bout, Fighters, Hit, Marks, PerkQuestion, Shield, Side, Trait, places, whole};
use crate::magic::resistance::by_strength;

settings! {
    /// What the strength of the attacker does.
    pub struct StrengthSettings {
        /// Factor for the damage of all weapons.
        weapon_factor: f32 = Game("fDamageWeaponMult", 1.0),
        /// What each point of strength adds to the factor for the player's fists.
        per_point: f32 = Game("fDamageStrengthMult", 1.0),
        /// The factor for the player's fists without strength.
        base: f32 = Game("fDamageStrengthBase", 1.0),
        /// The factor for a blow with a shield with a blocking skill of 0.
        shield_min: f32 = Game("fShieldBashMin", 0.1),
        /// The factor for a blow with a shield with a blocking skill of 100.
        shield_max: f32 = Game("fShieldBashMax", 0.5),
        /// The same for the player with a skill of 0.
        player_shield_min: f32 = Game("fShieldBashPCMin", 0.1),
        /// The same for the player with a skill of 100.
        player_shield_max: f32 = Game("fShieldBashPCMax", 0.5),
        /// The factor for a blow with a weapon that is not made for it, with a blocking skill of 0.
        weapon_min: f32 = Game("fWeaponBashMin", 0.1),
        /// The factor for such a blow with a skill of 100.
        weapon_max: f32 = Game("fWeaponBashMax", 0.5),
        /// The same for the player with a skill of 0.
        player_weapon_min: f32 = Game("fWeaponBashPCMin", 0.1),
        /// The same for the player with a skill of 100.
        player_weapon_max: f32 = Game("fWeaponBashPCMax", 0.5),
        /// The factor for blows with one crippled arm.
        one_crippled: f32 = Game("fCombatDamageMeleeCrippledSingleMult", 0.67),
        /// The factor for blows with more of them.
        more_crippled: f32 = Game("fCombatDamageMeleeCrippledMultipleMult", 0.33),
    }

    /// How much more an attack does that nobody expects, by the kind of the weapon.
    pub struct SneakFactors {
        /// Fists.
        fists: f32 = Game("fCombatSneakHandMult", 1.0),
        /// Swords for one hand.
        sword: f32 = Game("fCombatSneak1HSwordMult", 2.0),
        /// Daggers.
        dagger: f32 = Game("fCombatSneak1HDaggerMult", 2.0),
        /// Axes for one hand.
        axe: f32 = Game("fCombatSneak1HAxeMult", 2.0),
        /// Maces.
        mace: f32 = Game("fCombatSneak1HMaceMult", 2.0),
        /// Swords for both hands.
        large_sword: f32 = Game("fCombatSneak2HSwordMult", 1.0),
        /// Axes for both hands.
        large_axe: f32 = Game("fCombatSneak2HAxeMult", 1.0),
        /// Bows.
        bow: f32 = Game("fCombatSneakBowMult", 2.0),
        /// Staffs.
        staff: f32 = Game("fCombatSneakStaffMult", 1.0),
        /// Guns.
        gun: f32 = Game("fCombatSneakGunMult", 2.0),
        /// Grenades.
        grenade: f32 = Game("fCombatSneakGrenadeMult", 2.0),
        /// Mines.
        mine: f32 = Game("fCombatSneakMineMult", 2.0),
    }
}

impl SneakFactors {
    /// The factor for a kind of weapons.
    pub fn of(&self, kind: Option<WeaponKind>) -> f32 {
        match kind {
            None => 1.0,
            Some(WeaponKind::HandToHand) => self.fists,
            Some(WeaponKind::OneHandSword) => self.sword,
            Some(WeaponKind::Dagger) => self.dagger,
            Some(WeaponKind::OneHandAxe) => self.axe,
            Some(WeaponKind::Mace) => self.mace,
            Some(WeaponKind::TwoHandSword) => self.large_sword,
            Some(WeaponKind::TwoHandAxe) => self.large_axe,
            Some(WeaponKind::Bow) => self.bow,
            Some(WeaponKind::Staff) => self.staff,
            Some(WeaponKind::Gun) => self.gun,
            Some(WeaponKind::Grenade) => self.grenade,
            Some(WeaponKind::Mine) => self.mine,
        }
    }
}

/// The settings for how strong attacks are.
#[derive(Clone, Copy, Debug, Default)]
pub struct Strength {
    /// What the strength of the attacker does.
    pub body: StrengthSettings,
    /// What skills do.
    pub skills: SkillDamage,
    /// What the condition of a weapon does.
    pub condition: Condition,
    /// Attacks that nobody expects.
    pub sneaking: SneakFactors,
}

impl Settings for Strength {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        self.body.visit(visit);
        self.skills.visit(visit);
        self.condition.visit(visit);
        self.sneaking.visit(visit);
    }
}

impl StrengthSettings {
    /// The factor for blows with so many crippled arms.
    pub fn crippled_factor(&self, crippled_arms: usize) -> f32 {
        match crippled_arms {
            0 => 1.0,
            1 => self.one_crippled,
            _ => self.more_crippled,
        }
    }

    /// How much a blow with something does that is not made for it: with a shield, or else with a weapon.
    /// `skill` is how well somebody blocks.
    pub fn bash(&self, with: Bashing, skill: f32, is_player: bool) -> f32 {
        let (damage, min, max) = match (with, is_player) {
            (Bashing::Shield(shield), false) => (f32::from(shield.rating), self.shield_min, self.shield_max),
            (Bashing::Shield(shield), true) => {
                (f32::from(shield.rating), self.player_shield_min, self.player_shield_max)
            }
            (Bashing::Weapon(damage), false) => (damage, self.weapon_min, self.weapon_max),
            (Bashing::Weapon(damage), true) => (damage, self.player_weapon_min, self.player_weapon_max),
        };
        damage * (skill * (max - min) * 0.01 + min)
    }
}

/// What somebody strikes with that is not made for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bashing {
    /// A shield.
    Shield(Shield),
    /// A weapon that does [so much](bare_damage) damage.
    Weapon(f32),
}

/// The damage of a weapon by itself. Guns without ammunition count as something to strike with.
pub fn bare_damage(weapon: &WeaponStats, ammo: Option<&Ammo>) -> f32 {
    let damage = f32::from(weapon.damage);
    match ammo {
        Some(ammo) => damage + ammo.damage,
        None if weapon.kind == Some(WeaponKind::Gun) => weapon.secondary_damage,
        None => damage,
    }
}

/// How much of the damage is left at a distance. `range_factor` is what perks make of the range.
pub fn part_at_distance(weapon: &MadeWeapon<'_>, range_factor: f32, distance: f32) -> f32 {
    let far = weapon.stats.out_of_range_factor;
    let [near, end] = weapon.stats.range.map(|range| range * range_factor);
    let part = if distance <= near {
        1.0
    } else if distance >= end {
        0.0
    } else {
        (end - distance) / (end - near)
    };
    (1.0 - far) * part + far
}

/// How many of the limbs are crippled that somebody attacks with. Only for some races this makes blows weaker: those
/// with the flag for it.
pub fn crippled_arms(body: &BodyParts, is_crippled: impl Fn(Link<ActorValue>) -> bool) -> usize {
    const ARMS: [Known; 4] = [
        Known::LeftAttackCondition,
        Known::RightAttackCondition,
        Known::AttackConditionAlt1,
        Known::AttackConditionAlt2,
    ];
    let conditions = body.parts.iter().filter_map(|part| part.numbers.actor_value);
    conditions.filter(|&value| ARMS.iter().any(|arm| arm.link() == value) && is_crippled(value)).count()
}

/// The part of the damage that a value of this strength lets through.
pub(super) fn part_let_through(
    settings: &Resistances,
    value: Option<&Form<ActorValue>>,
    damage: f32,
    strength: f32,
) -> f32 {
    match value.and_then(|value| by_strength(value, settings)).filter(|_| damage > 0.0) {
        Some(resistance) => resistance.part_let_through(damage, strength),
        None => part_let_through_percentage(strength),
    }
}

/// Whether a value is a skill, which makes the weapons stronger that depend on it.
pub(super) fn skill_of(weapon: &MadeWeapon<'_>, forms: &Forms) -> Option<Link<ActorValue>> {
    weapon.stats.skill.filter(|&skill| forms.get(skill).is_some_and(|value| value.data.kind == ActorValueKind::Skill))
}

impl<'a, F: Fighters> Bout<'a, '_, F> {
    /// The damage of a weapon for the aggressor, or for nobody in particular. `factor` is what the distance leaves.
    pub(super) fn damage_of(&self, weapon: &MadeWeapon<'_>, ammo: Option<&Ammo>, condition: f32, factor: f32) -> f32 {
        let rules = &self.rules.strength;
        let value = |known: Known| self.aggressor.map(|_| self.fighters.value(Side::Aggressor, known.link()));
        let of_condition = || rules.condition.weapon_factor(condition);
        let (mut fists, mut blows, mut condition) = (0.0, 1.0, 0.0);
        match weapon.stats.kind {
            None | Some(WeaponKind::HandToHand) => {
                fists = value(Known::UnarmedDamage).unwrap_or(0.0);
                condition = of_condition();
            }
            Some(
                WeaponKind::OneHandSword
                | WeaponKind::Dagger
                | WeaponKind::OneHandAxe
                | WeaponKind::Mace
                | WeaponKind::TwoHandSword
                | WeaponKind::TwoHandAxe,
            ) => {
                condition = of_condition();
                blows += value(Known::MeleeDamage).unwrap_or(0.0);
            }
            Some(WeaponKind::Bow) => condition = of_condition(),
            Some(WeaponKind::Gun) if ammo.is_none() => blows += value(Known::MeleeDamage).unwrap_or(0.0),
            Some(WeaponKind::Gun | WeaponKind::Staff | WeaponKind::Grenade | WeaponKind::Mine) => {}
        }
        let skill = skill_of(weapon, self.forms).filter(|_| self.aggressor.is_some());
        let skill = skill.map_or(1.0, |skill| {
            rules.skills.factor(self.fighters.limited_value(Side::Aggressor, skill), self.is_by_player())
        });
        let mut damage = bare_damage(&weapon.stats, ammo) * rules.body.weapon_factor;
        if self.is_by_player() && weapon.stats.kind == Some(WeaponKind::HandToHand) {
            damage *= value(Known::Strength).unwrap_or(0.0) * rules.body.per_point + rules.body.base;
        }
        (damage + condition + fists) * (skill * factor * blows)
    }

    /// How much of the damage the distance between the two leaves.
    pub(super) fn part_at_distance(&mut self, hit: &Hit<'a>, distance: f32) -> f32 {
        let Some(weapon) = hit.weapon else { return 1.0 };
        let range_factor = self.ask(places::RANGE, Side::Aggressor, hit, 1.0);
        part_at_distance(weapon, range_factor, distance)
    }

    /// How much an attack makes the target stagger, whose weapon and animation have this much `stagger`. The stronger
    /// one of the two counts for more.
    pub(super) fn stagger(&mut self, aggressor_counts: bool, stagger: i32) -> u32 {
        const MOST: i32 = 4;

        let level_of_aggressor = self.aggressor.filter(|_| aggressor_counts).map_or(1, |aggressor| aggressor.level);
        let level_of_target = self.target.map_or(1, |target| target.level);
        let mut stagger = stagger.wrapping_add(level_of_aggressor).wrapping_sub(level_of_target) as f32;
        let about =
            |place, whose| PerkQuestion { place, whose, knows_other: aggressor_counts, weapon: None, kind: None };
        if aggressor_counts {
            stagger = self.ask_about(about(places::STAGGER, Side::Aggressor), stagger);
        }
        stagger = self.ask_about(about(places::INCOMING_STAGGER, Side::Target), stagger);
        whole(stagger).clamp(0, MOST) as u32
    }

    /// How much a blow or shot makes the target stagger, if it does not hold that off.
    pub(super) fn stagger_of_attack(&mut self, hit: &Hit<'a>) -> u32 {
        let (Some(aggressor), Some(target)) = (self.aggressor, self.target) else { return 0 };
        if hit.is(Marks::ESTIMATE) {
            return 0;
        }
        let weapon = if aggressor.is_bashing && aggressor.shield.is_some() { None } else { hit.weapon };
        let of_weapon = weapon.map_or(0, |weapon| weapon.stats.stagger.cast_signed());
        let of_attack = aggressor.attack.map_or(0, |attack| attack.stagger);
        let mut stagger = self.stagger(true, of_weapon.wrapping_add(of_attack));
        if stagger > 0 && target.is_blocking && !target.cannot_block {
            let held = target.shield.map(|shield| shield.stagger).or(target.weapon_stagger).unwrap_or(0);
            if held.cast_signed().wrapping_add(self.rules.others.block_stagger) >= stagger.cast_signed() {
                stagger = 0;
            }
        }
        // In V.A.T.S., one sees that the target blocks.
        let is_aimed_at = self.vats_target == Some(target.key);
        if stagger == 0 && aggressor.is_player && target.is_blocking && is_aimed_at { 1 } else { stagger }
    }

    /// The chance for a critical hit of the aggressor, in percent.
    pub(super) fn critical_chance(&self) -> f32 {
        self.aggressor.map_or(0.0, |_| self.fighters.value(Side::Aggressor, Trait::CriticalChance.link()))
    }
}
