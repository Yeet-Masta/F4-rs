//! How likely the player hits a part of somebody.

use f4_ai::{combat::weapons::rating::AttackRates, perks::Place, values::Known};
use f4_core::settings::settings;
use f4_forms::{Link, actor_value::ActorValue, body::BodyParts, equipment::WeaponKind, instance::MadeWeapon};

settings! {
    /// How well one aims with a weapon.
    pub struct WeaponAccuracy {
        /// The angles by which shots of the best and of the worst weapon miss: the least and the greatest one together.
        best_cone: f32 = Game("fWeaponAccuracyConeOfFireNormalizationMin", 0.0),
        /// See `best_cone`.
        worst_cone: f32 = Game("fWeaponAccuracyConeOfFireNormalizationMax", 20.0),
        /// How much the calmest and the wildest weapon kick in a second.
        best_recoil: f32 = Game("fWeaponAccuracyRecoilNormalizationMin", 0.0),
        /// See `best_recoil`.
        worst_recoil: f32 = Game("fWeaponAccuracyRecoilNormalizationMax", 30.0),
        /// How much weapons zoom that count as not zooming, and as zooming fully.
        least_zoom: f32 = Game("fWeaponAccuracyFOVNormalizationMin", 0.0),
        /// See `least_zoom`.
        full_zoom: f32 = Game("fWeaponAccuracyFOVNormalizationMax", 12.0),
        /// How much the angles count.
        cone_weight: f32 = Game("fWeaponAccuracyConeOfFireWeight", 0.6),
        /// How much the kick counts.
        recoil_weight: f32 = Game("fWeaponAccuracyRecoilWeight", 0.2),
        /// How much the zoom counts.
        zoom_weight: f32 = Game("fWeaponAccuracyFOVWeight", 0.4),
        /// For weapons that one strikes with.
        striking: f32 = Game("fVATSMeleeChanceToHit", 1.0),
    }

    /// What makes it likely to hit in V.A.T.S.
    pub struct ChanceSettings {
        /// Which part of a limb has to be seen for it to count as wholly seen.
        wholly_visible: f32 = Game("fVATSChancePartVisibilityMax", 0.8),
        /// The chance, in percent, for what has no limbs.
        without_limbs: f32 = Game("fVATSChanceNonActorBodyTerm", 100.0),
        /// For each point of perception.
        perception_factor: f32 = Game("fVATSChancePerceptionMultiplier", 0.035),
        /// Factor for how well one aims with the weapon.
        weapon_factor: f32 = Game("fVATSChanceWeaponBaseMultiplier", 0.007),
        /// Added to both.
        skill_offset: f32 = Game("fVATSChanceWeaponPerceptionOffset", 0.0),
        /// Factor for how easy the limb is to hit.
        limb_factor: f32 = Game("fVATSChanceBodyPartMultiplier", 0.031),
        /// Added to that.
        limb_offset: f32 = Game("fVATSChanceBodyPartOffset", 0.0),
        /// Factor for how near the target is.
        distance_factor: f32 = Game("fVATSChanceDistanceMultiplier", 1.0),
        /// Added to that.
        distance_offset: f32 = Game("fVATSChanceDistanceOffset", 0.001),
        /// How far one hits anything, as a factor for the greatest range of the weapon.
        range_factor: f32 = Game("fVATSChanceWeaponDistanceMultiplier", 1.0),
        /// The least that distance leaves of the chance.
        least_from_range: f32 = Game("fVATSChanceDistanceTermMin", 0.01),
        /// How much better it is right in front of a target.
        close_bonus: f32 = Game("fVATSChanceConeDistanceBonus", 0.8),
        /// How far that reaches with the worst weapon.
        close_distance: f32 = Game("fVATSChanceConeDistanceOffset", 300.0),
        /// How much farther it reaches with a weapon that shoots straight.
        close_distance_growth: f32 = Game("fVATSChanceConeDistanceMult", 400.0),
        /// The least angle by which shots of the worst weapon miss, in degrees.
        worst_cone: f32 = Game("fVATSChanceConeDistanceMaxDegrees", 20.0),
        /// What is left with two crippled arms.
        arm_base: f32 = Game("fVATSChanceArmConditionBase", 0.2),
        /// What healthy arms add to that.
        arm_factor: f32 = Game("fVATSChanceArmConditionMult", 0.8),
        /// Added at the end.
        offset: f32 = Game("fVATSChanceOffset", 0.0),
        /// How far one can strike.
        reach: f32 = Game("fVATSMeleeMaxDistance", 400.0),
    }
}

/// Places where perks change the chance.
pub mod places {
    use super::Place;

    /// Factor for the angles by which shots miss, for whoever holds the weapon.
    pub const CONE: Place = Place(0x86);
    /// The chance to hit a head.
    pub const CHANCE_FOR_HEAD: Place = Place(0x7a);
    /// The chance to hit anything.
    pub const CHANCE: Place = Place(0x7b);
    /// How far one can strike.
    pub const REACH: Place = Place(0x97);
}

/// Whether one strikes with such a weapon. Grenades and mines are thrown, which counts as shooting.
pub fn strikes(kind: Option<WeaponKind>) -> bool {
    match kind {
        None
        | Some(
            WeaponKind::HandToHand
            | WeaponKind::OneHandSword
            | WeaponKind::Dagger
            | WeaponKind::OneHandAxe
            | WeaponKind::Mace
            | WeaponKind::TwoHandSword
            | WeaponKind::TwoHandAxe,
        ) => true,
        Some(WeaponKind::Bow | WeaponKind::Staff | WeaponKind::Gun | WeaponKind::Grenade | WeaponKind::Mine) => false,
    }
}

impl WeaponAccuracy {
    /// How well one aims with a weapon: 1 is perfect, and better weapons can have more. `cone_factor` is what perks
    /// make of 1 at [`places::CONE`].
    pub fn of(&self, weapon: &MadeWeapon<'_>, rates: &AttackRates, cone_factor: f32) -> f32 {
        let Some(aim) = &weapon.aim else {
            return if strikes(weapon.stats.kind) { self.striking } else { 0.0 };
        };
        let aim = &**aim;
        let part = |value: f32, least: f32, most: f32| unit((value - least) / (most - least));
        let cone = (aim.greatest_angle + aim.least_angle) * aim.aiming * cone_factor;
        let straightness = 1.0 - part(cone, self.best_cone, self.worst_cone);
        let shots = if aim.runaway_shots == 0 { 1.0 } else { aim.runaway_shots as f32 };
        let recoil = (aim.least_recoil + aim.greatest_recoil) * rates.shots(weapon) / shots;
        let calmness = 1.0 - part(recoil, self.best_recoil, self.worst_recoil);
        let zoom = weapon.zoom.as_ref().map_or(1.0, |zoom| zoom.factor);
        let zoom = part(zoom, self.least_zoom, self.full_zoom);
        let score = self.recoil_weight * calmness + self.cone_weight * straightness + self.zoom_weight * zoom;
        score + f32::from(weapon.stats.accuracy_bonus) * 0.01
    }
}

/// The player, as far as it matters for hitting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marksman {
    /// Their perception.
    pub perception: f32,
    /// How many of their arms are crippled: see [`crippled_arms`].
    pub crippled_arms: u32,
}

/// How many limbs of somebody are crippled whose conditions count as those of arms, for [`Marksman::crippled_arms`].
pub fn crippled_arms(body: &BodyParts, is_crippled: impl Fn(Link<ActorValue>) -> bool) -> u32 {
    const CONDITIONS: [Known; 4] = [
        Known::RightAttackCondition,
        Known::LeftAttackCondition,
        Known::AttackConditionAlt1,
        Known::AttackConditionAlt2,
    ];
    let conditions = body.parts.iter().filter_map(|part| part.numbers.actor_value);
    let arms = conditions.filter(|&condition| CONDITIONS.iter().any(|known| known.link() == condition));
    arms.filter(|&condition| is_crippled(condition)).count() as u32
}

/// What they want to hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// How far away it is.
    pub distance: f32,
    /// How easy the limb is to hit, in percent, and which one it is. Without one, it is a thing.
    pub limb: Option<(u8, u8)>,
    /// How much of it one sees, from 0 to 1.
    pub visible: f32,
    /// Whether the other one is swimming, or uses a piece of furniture. Nobody can be struck then.
    pub cannot_be_struck: bool,
}

/// What they hit it with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// How well one aims with it: [`WeaponAccuracy::of`], or 1 with bare hands.
    pub accuracy: f32,
    /// Whether one strikes with it.
    pub strikes: bool,
    /// How far it shoots at most.
    pub range: f32,
    /// The greatest angle by which shots miss, in degrees, if it has an aim model.
    pub cone: Option<f32>,
}

impl Arm {
    /// Bare hands.
    pub const HANDS: Self = Self { accuracy: 1.0, strikes: true, range: 0.0, cone: None };

    /// A weapon with which one aims so well.
    pub fn new(weapon: &MadeWeapon<'_>, accuracy: f32) -> Self {
        Self {
            accuracy,
            strikes: strikes(weapon.stats.kind),
            range: weapon.stats.range[1],
            cone: weapon.aim.as_ref().map(|aim| aim.greatest_angle),
        }
    }
}

impl ChanceSettings {
    /// The chance to hit, from 0 to 1. `perks` gives what the player's perks make of a number at a place.
    pub fn of(&self, player: Marksman, mark: &Mark, arm: &Arm, mut perks: impl FnMut(Place, f32) -> f32) -> f32 {
        /// The first and the second head, as [kinds](f4_forms::body::BodyPartNumbers::kind) of limbs.
        const HEADS: [u8; 2] = [1, 5];
        /// Less is no chance at all.
        const LEAST: f32 = 0.01;

        let visible = if self.wholly_visible > 0.0 { unit(mark.visible / self.wholly_visible) } else { 1.0 };
        let chance = if arm.strikes {
            let reach = perks(places::REACH, self.reach);
            if mark.cannot_be_struck || mark.distance > reach { 0.0 } else { arm.accuracy }
        } else {
            let mut chance = self.before_perks(player, mark, arm, visible);
            if visible > 0.0 {
                if mark.limb.is_some_and(|(_, kind)| HEADS.contains(&kind)) {
                    chance = perks(places::CHANCE_FOR_HEAD, chance);
                }
                chance = perks(places::CHANCE, chance);
            }
            chance
        };
        if chance >= LEAST { chance.min(1.0) } else { 0.0 }
    }

    fn before_perks(&self, player: Marksman, mark: &Mark, arm: &Arm, visible: f32) -> f32 {
        let arms = (1.0 - player.crippled_arms as f32 * 0.5).max(0.0) * self.arm_factor + self.arm_base;
        let skill = self.perception_factor * player.perception + self.weapon_factor * arm.accuracy + self.skill_offset;
        let ease = mark.limb.map_or(self.without_limbs, |(ease, _)| f32::from(ease));
        let limb = self.limb_factor * ease + self.limb_offset;
        let distance = self.distance_factor * self.nearness(mark.distance, arm) + self.distance_offset;
        skill * (arms * visible) * limb * distance + self.offset
    }

    /// What distance leaves of the chance. Right in front of a target, that is more than 1.
    fn nearness(&self, distance: f32, arm: &Arm) -> f32 {
        let mut nearness = 1.0;
        if arm.range > 0.0 && self.range_factor > 0.0 {
            let left = 1.0 - distance / (self.range_factor * arm.range);
            nearness = if left > 1.0 { 1.0 } else { left.max(self.least_from_range) };
        }
        if let Some(cone) = arm.cone {
            let straightness = 1.0 - unit(cone / self.worst_cone);
            let reach = straightness * self.close_distance_growth + self.close_distance;
            if reach > 0.0 {
                nearness += self.close_bonus * unit(1.0 - distance / reach);
            }
        }
        nearness
    }
}

/// A part within 0 and 1. It is 0 if it is not defined, as with settings that leave no room between the least and the most.
fn unit(part: f32) -> f32 {
    if part > 0.0 { part.min(1.0) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::{Arm, ChanceSettings, Mark, Marksman, places};

    const PLAYER: Marksman = Marksman { perception: 10.0, crippled_arms: 0 };
    const GUN: Arm = Arm { accuracy: 0.0, strikes: false, range: 1000.0, cone: None };
    const HEAD: Mark = Mark { distance: 500.0, limb: Some((20, 1)), visible: 1.0, cannot_be_struck: false };

    #[test]
    fn distance_limbs_and_arms_count() {
        let chance = |player, mark: Mark| ChanceSettings::default().of(player, &mark, &GUN, |_, chance| chance);
        // 0.35 for perception, 0.62 for the limb, 0.501 for half of the range.
        let whole = 0.35 * 0.62 * 0.501;
        assert!((chance(PLAYER, HEAD) - whole).abs() < 1e-6);
        // 0.5 * 0.8 + 0.2 with one arm, and half of 0.8 is seen.
        let crippled = Marksman { crippled_arms: 1, ..PLAYER };
        assert!((chance(crippled, HEAD) - whole * 0.6).abs() < 1e-6);
        assert!((chance(PLAYER, Mark { visible: 0.4, ..HEAD }) - whole * 0.5).abs() < 1e-6);
        assert_eq!(chance(PLAYER, Mark { visible: 0.0, ..HEAD }), 0.0);
    }

    #[test]
    fn perks_change_heads_first() {
        let mut asked = Vec::new();
        let chance = ChanceSettings::default().of(PLAYER, &HEAD, &GUN, |place, chance| {
            asked.push(place);
            chance + 1.0
        });
        assert_eq!((chance, asked), (1.0, vec![places::CHANCE_FOR_HEAD, places::CHANCE]));
    }

    #[test]
    fn blows_hit_whoever_is_in_reach() {
        let chance = |mark: Mark| ChanceSettings::default().of(PLAYER, &mark, &Arm::HANDS, |_, reach| reach);
        assert_eq!(chance(Mark { distance: 400.0, ..HEAD }), 1.0);
        assert_eq!(chance(Mark { distance: 401.0, ..HEAD }), 0.0);
        assert_eq!(chance(Mark { cannot_be_struck: true, ..HEAD }), 0.0);
    }
}
