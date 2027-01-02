//! Effects and spells, which the game uses for chems, food, radiation and the like.

pub mod extra;

use super::not_negative;
use crate::settings::settings;

settings! {
    /// What an effect costs.
    pub struct EffectCost {
        /// Cost for each unit of the area, as part of the base cost.
        area_factor: f32 = Game("fMagicAreaBaseCostMult", 0.15),
        /// Factor for the duration in seconds.
        duration_factor: f32 = Game("fMagicDurMagBaseCostMult", 0.1),
        /// Exponent for duration times magnitude.
        exponent: f32 = Game("fMagicCostScale", 1.1),
        /// Factor for effects that are aimed at something.
        aimed_factor: f32 = Game("fMagicRangeTargetCostMult", 1.5),
    }
}

/// The parts of an effect that make it expensive.
#[derive(Clone, Copy, Debug)]
pub struct EffectSize {
    /// Cost of the kind of effect.
    pub base_cost: f32,
    /// Radius of the area.
    pub area: i32,
    /// Duration in seconds. Nothing for effects that last as long as they are cast.
    pub duration: Option<i32>,
    /// Magnitude.
    pub magnitude: f32,
    /// Whether the effect is aimed at something.
    pub aimed: bool,
}

impl EffectCost {
    /// The cost of an effect.
    pub fn of(&self, effect: EffectSize) -> f32 {
        let at_least_one = |value: f32| if value > 1.0 { value } else { 1.0 };
        let area = at_least_one(effect.area as f32 * self.area_factor);
        let duration = match effect.duration {
            Some(duration @ 1..) => duration as f32 * self.duration_factor,
            _ => 1.0,
        };
        let cost = (duration * at_least_one(effect.magnitude)).powf(self.exponent) * (area * effect.base_cost);
        if effect.aimed { self.aimed_factor * cost } else { cost }
    }
}

settings! {
    /// How skill makes casting cheaper.
    pub struct CastingCost {
        /// Factor for the player's skill.
        player_skill_factor: f32 = Game("fMagicCasterPCSkillCostBase", 0.005),
        /// Exponent for the player's skill.
        player_exponent: f32 = Game("fMagicPCSkillCostScale", 0.5),
        /// Factor for the cost for the player.
        player_factor: f32 = Game("fMagicCasterPCSkillCostMult", 1.0),
        /// Factor for the skill of others.
        skill_factor: f32 = Game("fMagicCasterSkillCostBase", 0.005),
        /// Exponent for the skill of others.
        exponent: f32 = Game("fMagicSkillCostScale", 0.5),
        /// Factor for the cost for others.
        factor: f32 = Game("fMagicCasterSkillCostMult", 1.0),
    }
}

impl CastingCost {
    /// What is left of `cost` for a caster with `skill`.
    pub fn with_skill(&self, cost: f32, skill: i32, is_player: bool) -> f32 {
        let (skill_factor, exponent, factor) = if is_player {
            (self.player_skill_factor, self.player_exponent, self.player_factor)
        } else {
            (self.skill_factor, self.exponent, self.factor)
        };
        (1.0 - (skill_factor * skill.max(0) as f32).powf(exponent)) * (factor * cost)
    }
}

settings! {
    /// How hard an explosion of a spell pushes bodies.
    pub struct SpellExplosion {
        /// Factor for the skill of the caster.
        skill_factor: f32 = Game("fMagicExplosionPowerMult", 0.4),
        /// Strength without skill.
        base: f32 = Game("fMagicExplosionPowerBase", 100.0),
        /// What each point of the target's agility takes off.
        agility_factor: f32 = Game("fMagicExplosionAgilityMult", 0.0),
    }
}

impl SpellExplosion {
    /// The strength at `distance` from the middle of an explosion with `radius`.
    pub fn strength(&self, skill: i32, radius: i32, distance: f32, agility: i32) -> f32 {
        let part = if radius > 0 { distance / radius as f32 } else { 0.0 };
        self.skill_factor * (1.0 - part * part) * skill as f32 + self.base - agility as f32 * self.agility_factor
    }
}

settings! {
    /// Effects of eaten ingredients.
    pub struct Ingredients {
        /// Factor for the skill.
        skill_factor: f32 = Game("fWortalchmult", 1.0),
        /// Another factor for the skill.
        strength_factor: f32 = Game("fWortStrMult", 0.2),
        /// Cost of an effect whose magnitude is the strength.
        cost_unit: f32 = Game("fWortcraftStrCostDenom", 10.0),
    }
}

impl Ingredients {
    /// Strength of the effects for somebody with `skill`.
    pub fn strength(&self, skill: f32) -> f32 {
        skill * self.skill_factor * self.strength_factor
    }

    /// Magnitude of an effect that costs `cost`.
    pub fn magnitude(&self, strength: f32, cost: i32) -> i32 {
        let cost = cost as f32 / if self.cost_unit > 0.0 { self.cost_unit } else { 1.0 };
        (strength / if cost != 0.0 { cost } else { 1.0 }) as i32
    }
}

settings! {
    /// Chance to catch a disease from somebody, in percent.
    pub struct Infection {
        /// For each percent that the victim does not resist.
        factor: f32 = Game("fMagicDiseaseTransferMult", 1.0),
        /// For any victim.
        base: f32 = Game("fMagicDiseaseTransferBase", 0.0),
    }
}

impl Infection {
    /// The chance for a victim who resists `resistance` percent of diseases.
    pub fn chance(&self, resistance: i32) -> f32 {
        100i32.wrapping_sub(resistance.min(100)) as f32 * self.factor + self.base
    }
}

settings! {
    /// Effects that grow while they last.
    pub struct GrowingEffects {
        /// Growth per second.
        rate: f32 = Game("fMagicDefaultAccumulatingModifierEffectRate", 1.0),
        /// Growth of wards for each point of skill, as part of their maximum.
        ward_skill_factor: f32 = Game("fMagicWardPowerMaxMult", 0.0),
        /// Growth of wards without skill, as part of their maximum.
        ward_base: f32 = Game("fMagicWardPowerMaxBase", 0.5),
    }
}

impl GrowingEffects {
    /// Growth per second of a ward that can reach `maximum`. Other effects grow with
    /// [`rate`](Self::rate).
    pub fn ward_rate(&self, maximum: f32, skill: f32) -> f32 {
        (self.ward_skill_factor * skill + self.ward_base) * maximum
    }
}

/// How an effect fades out.
#[derive(Clone, Copy, Debug)]
pub struct Taper {
    /// Seconds before the end from which on the effect fades.
    pub duration: f32,
    /// Factor for the magnitude while it fades.
    pub weight: f32,
    /// Exponent of the curve: 1 for a straight line.
    pub curve: f32,
}

impl Taper {
    /// What is left of `magnitude` when the effect lasts for another `remaining` seconds.
    pub fn magnitude(&self, magnitude: f32, remaining: f32) -> f32 {
        let remaining = not_negative(remaining);
        if remaining >= self.duration {
            magnitude
        } else if remaining > 0.0 && self.curve < 0.0 {
            if magnitude > 0.0 { f32::MAX } else { f32::MIN }
        } else {
            (remaining / self.duration).powf(self.curve) * self.weight * magnitude
        }
    }
}

settings! {
    /// Casting the same spell with both hands.
    pub struct DualCasting {
        /// Factor for the time to charge it.
        time_factor: f32 = Game("fMagicDualCastingTimeMult", 1.5),
        /// Added to that time.
        time_base: f32 = Game("fMagicDualCastingTimeBase", 0.0),
        /// Factor for its cost.
        cost_factor: f32 = Game("fMagicDualCastingCostMult", 1.5),
        /// Added to its cost.
        cost_base: f32 = Game("fMagicDualCastingCostBase", 0.0),
        /// How much the cost changes the effect.
        effect_factor: f32 = Game("fMagicDualCastingEffectivenessMult", 0.0),
        /// Factor for the effect, apart from the cost.
        effect_base: f32 = Game("fMagicDualCastingEffectivenessBase", 2.0),
    }
}

impl DualCasting {
    /// Seconds to charge a spell that takes `seconds` with one hand.
    pub fn charge_time(&self, seconds: f32) -> f32 {
        self.time_factor * seconds + self.time_base
    }

    /// Cost of a spell that costs `cost` with one hand.
    pub fn cost(&self, cost: f32) -> f32 {
        self.cost_factor * cost + self.cost_base
    }

    /// Factor for the effects of a spell that costs `cost` with one hand.
    pub fn effect_factor(&self, cost: f32) -> f32 {
        self.effect_factor * cost + self.effect_base
    }
}

/// How much a soul is worth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Soul {
    /// The least.
    Petty,
    /// More than petty.
    Lesser,
    /// In the middle.
    Common,
    /// More than common.
    Greater,
    /// The most.
    Grand,
}

settings! {
    /// The level from which on somebody has each kind of [`Soul`].
    pub struct SoulLevels {
        /// For [`Soul::Lesser`].
        lesser: i32 = Game("iLesserSoulActorLevel", 2),
        /// For [`Soul::Common`].
        common: i32 = Game("iCommonSoulActorLevel", 8),
        /// For [`Soul::Greater`].
        greater: i32 = Game("iGreaterSoulActorLevel", 14),
        /// For [`Soul::Grand`].
        grand: i32 = Game("iGrandSoulActorLevel", 19),
    }
}

impl SoulLevels {
    /// The soul of somebody of `level`. People always have a grand one.
    pub fn soul(&self, level: u32, is_person: bool) -> Soul {
        if is_person || level >= self.grand as u32 {
            Soul::Grand
        } else if level >= self.greater as u32 {
            Soul::Greater
        } else if level >= self.common as u32 {
            Soul::Common
        } else if level >= self.lesser as u32 {
            Soul::Lesser
        } else {
            Soul::Petty
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Soul, SoulLevels, Taper};

    #[test]
    fn effects_fade_at_the_end() {
        let taper = Taper { duration: 4.0, weight: 1.0, curve: 1.0 };
        assert_eq!([5.0, 4.0, 1.0, -1.0].map(|remaining| taper.magnitude(8.0, remaining)), [8.0, 8.0, 2.0, 0.0]);
    }

    #[test]
    fn people_have_grand_souls() {
        let levels = SoulLevels::default();
        assert_eq!(
            [1, 2, 8, 14, 19].map(|level| levels.soul(level, false)),
            [Soul::Petty, Soul::Lesser, Soul::Common, Soul::Greater, Soul::Grand]
        );
        assert_eq!(levels.soul(1, true), Soul::Grand);
    }
}
