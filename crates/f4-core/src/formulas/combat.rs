//! Combat formulas.

use crate::settings::settings;

settings! {
    /// How combat AI scores a target.
    pub struct TargetScoring {
        /// Score for each point of health the target has lost.
        vulnerability: f32 = Game("fCombatVulnerabilityMod", 0.1),
        /// Score for the target's damage relative to our own health.
        relative_damage: f32 = Game("fCombatRelativeDamageMod", 100.0),
        /// Targets closer than this get no distance penalty.
        min_distance: f32 = Game("fCombatDistanceMin", 400.0),
        /// How sharply the score falls off with distance.
        distance_falloff: f32 = Game("fCombatDamageScale", 0.5),
    }
}

/// What an actor weighs up about a possible target.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// Health when unhurt.
    pub base_health: f32,
    /// Health now.
    pub current_health: f32,
    /// Damage the target deals, after modifiers.
    pub damage: f32,
    /// Distance from the actor, in game units.
    pub distance: f32,
}

impl TargetScoring {
    /// Scores `target` for an actor with `own_base_health`. Lost health and relative damage raise
    /// the score; distance beyond the minimum lowers it.
    pub fn initial_score(&self, target: Target, own_base_health: f32) -> f32 {
        const PENALTY_PER_UNIT: f32 = 0.01;

        let wounds = (target.base_health - target.current_health) * self.vulnerability;
        let threat = target.damage / own_base_health * self.relative_damage;
        let excess_distance = (target.distance - self.min_distance).max(0.0);
        let nearness = 1.0 / (excess_distance * PENALTY_PER_UNIT + 1.0);

        nearness.powf(self.distance_falloff) * (threat + wounds)
    }
}

settings! {
    /// How far melee weapons reach.
    pub struct Reach {
        /// Distance for a weapon with a reach of 1.
        unit: f32 = Game("fCombatDistance", 128.0),
    }
}

impl Reach {
    /// Distance at which a weapon with `reach` hits.
    pub fn distance(&self, reach: f32) -> f32 {
        reach * self.unit
    }
}

#[cfg(test)]
mod tests {
    use super::{Target, TargetScoring};

    #[test]
    fn distance_lowers_the_score() {
        let score = |distance| {
            let target = Target { base_health: 100.0, current_health: 50.0, damage: 20.0, distance };
            TargetScoring::default().initial_score(target, 200.0)
        };
        assert_eq!([0.0, 400.0, 700.0].map(score), [15.0, 15.0, 7.5]);
    }
}
