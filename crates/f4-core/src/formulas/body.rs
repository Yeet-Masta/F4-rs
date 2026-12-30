//! Values of the body that follow from others, such as health from endurance.

use super::not_negative;
use crate::settings::settings;

settings! {
    /// How the attributes make other values.
    pub struct Derived {
        /// Damage of bare hands for each point of strength.
        unarmed_damage: f32 = Game("fAVDUnarmedDamageMult", 0.5),
        /// Damage of melee weapons for each point of strength.
        melee_damage: f32 = Game("fAVDMeleeDamageMult", 0.01),
        /// Action points for each point of agility.
        action_points_factor: f32 = Game("fAVDActionPointsMult", 2.0),
        /// Action points without agility.
        action_points_base: f32 = Game("fAVDActionPointsBase", 65.0),
        /// Weight that somebody can carry for each point of strength.
        carry_weight_factor: f32 = Game("fAVDCarryWeightMult", 25.0),
        /// Weight that somebody can carry without strength.
        carry_weight_base: f32 = Game("fAVDCarryWeightBase", 150.0),
        /// Health of the player at level 1 for each point of endurance.
        first_health: f32 = Game("fAVDHealthStartEndMult", 10.0),
        /// Health that each further level gives the player for each point of endurance.
        level_health_factor: f32 = Game("fHealthEnduranceMult", 0.5),
        /// Health that each further level gives the player without endurance.
        level_health_base: f32 = Game("fHealthEnduranceOffset", 5.0),
        /// Speed at which the voice recovers.
        voice_rate: f32 = Game("fVoiceRateBase", 5.0),
        /// Bonus for the speed of drawing a bow.
        bow_speed_bonus: f32 = Game("fDefaultBowSpeedBonus", 0.5),
    }
}

impl Derived {
    /// Action points of somebody with `agility`.
    pub fn action_points(&self, agility: f32) -> f32 {
        agility * self.action_points_factor + self.action_points_base
    }

    /// Weight that somebody with `strength` can carry.
    pub fn carry_weight(&self, strength: f32) -> f32 {
        strength * self.carry_weight_factor + self.carry_weight_base
    }

    /// Health of the player. Others get theirs from the game's data.
    pub fn player_health(&self, endurance: f32, level: u16) -> f32 {
        let levels = (i32::from(level) - 1).max(0);
        (self.level_health_factor * endurance + self.level_health_base) * levels as f32 + self.first_health * endurance
    }
}

settings! {
    /// How much health radiation leaves.
    pub struct Radiation {
        /// Radiation that kills.
        lethal: f32 = Game("fLethalRads", 1000.0),
        /// Part of the health that is left with almost lethal radiation.
        min_health: f32 = Game("fRadiationHealthMin", 0.0),
        /// Exponent of the curve in between: the higher, the earlier health is lost.
        curve: f32 = Game("fRadiationHealthCurve", 1.0),
    }
}

impl Radiation {
    /// What `rads` leave of `full_health`.
    pub fn health(&self, full_health: f32, rads: f32) -> f32 {
        left_of(full_health, rads, self.lethal, self.min_health, self.curve)
    }
}

settings! {
    /// How many action points fatigue leaves.
    pub struct Fatigue {
        /// Fatigue that leaves the least.
        lethal: f32 = Game("fLethalFatigue", 1000.0),
        /// Part of the action points that is left then.
        min_action_points: f32 = Game("fFatigueAPMin", 0.0),
        /// Exponent of the curve in between: the higher, the earlier action points are lost.
        curve: f32 = Game("fFatigueAPCurve", 1.0),
    }
}

impl Fatigue {
    /// What `fatigue` leaves of `full_action_points`.
    pub fn action_points(&self, full_action_points: f32, fatigue: f32) -> f32 {
        left_of(full_action_points, fatigue, self.lethal, self.min_action_points, self.curve)
    }
}

fn left_of(full: f32, harm: f32, lethal: f32, min: f32, curve: f32) -> f32 {
    let min = min * full;
    not_negative(((lethal - harm) / lethal).powf(curve) * (full - min) + min)
}

settings! {
    /// Bleeding out.
    pub struct Bleedout {
        /// Part of the health at which it starts, for classes that do not say.
        default_part: f32 = Game("fBleedoutDefault", 0.2),
    }
}

impl Bleedout {
    /// Health at which somebody with `full_health` starts to bleed out. `own` is the health that the
    /// game's data gives for them, and `class_part` the part of it for their class, where 0 means none.
    pub fn health(&self, full_health: f32, own: Option<i16>, class_part: f32) -> f32 {
        match own {
            Some(own) => f32::from(own),
            None => full_health * if class_part != 0.0 { class_part } else { self.default_part },
        }
    }
}

/// How clever somebody is in a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intelligence {
    /// Not at all.
    None,
    /// A little.
    Moderate,
    /// Like most.
    Normal,
    /// More than most.
    High,
}

settings! {
    /// The attribute that each [`Intelligence`] takes.
    pub struct IntelligenceLevels {
        /// For [`Intelligence::Moderate`].
        moderate: i32 = Game("iActorIntelligenceModerate", 3),
        /// For [`Intelligence::Normal`].
        normal: i32 = Game("iActorIntelligenceNormal", 5),
        /// For [`Intelligence::High`].
        high: i32 = Game("iActorIntelligenceHigh", 7),
    }
}

impl IntelligenceLevels {
    /// How clever somebody with an `intelligence` attribute is.
    pub fn level(&self, intelligence: u32) -> Intelligence {
        if intelligence >= self.high as u32 {
            Intelligence::High
        } else if intelligence >= self.normal as u32 {
            Intelligence::Normal
        } else if intelligence >= self.moderate as u32 {
            Intelligence::Moderate
        } else {
            Intelligence::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bleedout, Derived, Intelligence, IntelligenceLevels, Radiation};

    #[test]
    fn attributes_make_other_values() {
        let derived = Derived::default();
        assert_eq!(derived.action_points(5.0), 75.0);
        assert_eq!(derived.carry_weight(5.0), 275.0);
        assert_eq!([0, 1, 2, 11].map(|level| derived.player_health(4.0, level)), [40.0, 40.0, 47.0, 110.0]);
    }

    #[test]
    fn harm_takes_a_part() {
        let radiation = Radiation::default();
        assert_eq!(radiation.health(200.0, 0.0), 200.0);
        assert!(radiation.health(200.0, 500.0) < 200.0);
        assert_eq!(Bleedout::default().health(200.0, Some(30), 0.5), 30.0);
        assert_eq!(Bleedout::default().health(200.0, None, 0.5), 100.0);
    }

    #[test]
    fn intelligence_has_four_levels() {
        let levels = IntelligenceLevels::default();
        assert_eq!(
            [2, 3, 5, 7].map(|value| levels.level(value)),
            [Intelligence::None, Intelligence::Moderate, Intelligence::Normal, Intelligence::High]
        );
    }
}
