//! How fast somebody moves.

use super::{BodySize, between, limit};
use crate::settings::settings;

settings! {
    /// How fast actors run and what slows them.
    pub struct Movement {
        /// Speed of running.
        run_speed: f32 = Game("fMoveCharRunBase", 370.0),
        /// Factor for the speed of running when sprinting.
        sprint_factor: f32 = Game("fMoveSprintMult", 1.3),
        /// Weight that does not slow anybody.
        min_weight: f32 = Game("fMoveWeightMin", 0.0),
        /// Weight from which on more weight makes no difference.
        max_weight: f32 = Game("fMoveWeightMax", 150.0),
        /// Part of the speed that is lost at the full weight.
        weight_effect: f32 = Game("fMoveEncumEffect", 0.4),
        /// Part of the speed that is left with the heaviest weapon drawn.
        heavy_weapon_speed: f32 = Game("fMoveWeightFactorSpeedPercentageMin", 0.5),
    }
}

impl Movement {
    /// Factor for the speed of somebody who has drawn a weapon of `weight`.
    pub fn drawn_weapon_factor(&self, weight: f32) -> f32 {
        if weight > 0.0 {
            let lightness = 1.0
                - (limit(weight, self.min_weight, self.max_weight) - self.min_weight)
                    / (self.max_weight - self.min_weight);
            between(self.heavy_weapon_speed, 1.0, lightness)
        } else {
            1.0
        }
    }

    /// Speed of somebody who runs with equipment of `weight`. The speed value of `percent` counts only
    /// if it is positive.
    pub fn run_speed(&self, weight: f32, percent: f32, sprinting: bool) -> f32 {
        let weight = if weight > self.max_weight { self.max_weight } else { weight };
        let load = (self.min_weight + weight) / (self.max_weight - self.min_weight);
        let speed = self.run_speed * (1.0 - load * self.weight_effect);
        let factor = percent * 0.01;
        let speed = if factor > 0.0 { speed * factor } else { speed };
        if sprinting { self.sprint_factor * speed } else { speed }
    }
}

settings! {
    /// Action points that sprinting takes.
    pub struct SprintCost {
        /// Per second for each unit of weight.
        weight_factor: f32 = Game("fSprintActionPointsWeightMult", 0.0),
        /// Per second without any weight.
        weight_base: f32 = Game("fSprintActionPointsWeightBase", 1.0),
        /// Change of the factor for each point of endurance.
        endurance_factor: f32 = Game("fSprintActionPointsEndMult", 0.0),
        /// Factor without endurance.
        endurance_base: f32 = Game("fSprintActionPointsEndBase", 1.0),
        /// Factor for all of it.
        factor: f32 = Game("fSprintActionPointsDrainMult", 15.0),
    }
}

impl SprintCost {
    /// Action points that `seconds` of sprinting with equipment of `weight` take.
    pub fn action_points(&self, weight: f32, seconds: f32, endurance: f32) -> f32 {
        let by_weight = (self.weight_factor * weight + self.weight_base) * seconds;
        by_weight * (self.endurance_factor * endurance + self.endurance_base) * self.factor
    }
}

settings! {
    /// Factor for the speed that water must have to sweep somebody off their feet.
    pub struct Footing {
        /// For small bodies.
        small: f32 = Game("fWaterKnockdownSizeSmall", 0.25),
        /// For medium bodies.
        medium: f32 = Game("fWaterKnockdownSizeNormal", 0.5),
        /// For large bodies.
        large: f32 = Game("fWaterKnockdownSizeLarge", 0.75),
        /// For very large bodies.
        very_large: f32 = Game("fWaterKnockdownSizeVeryLarge", 1.0),
    }
}

impl Footing {
    /// The factor for a body of `size`.
    pub fn factor(&self, size: BodySize) -> f32 {
        [self.small, self.medium, self.large, self.very_large][size as usize]
    }
}

settings! {
    /// Swimming under water.
    pub struct Diving {
        /// Seconds until the breath runs out, before perks.
        breath: f32 = Game("fActorSwimBreathTime", 35.0),
        /// Part of the full health that drowning takes per second.
        damage: f32 = Game("fActorSwimBreathDamage", 0.2),
    }
}

impl Diving {
    /// Health that somebody with `full_health` loses per second without breath.
    pub fn drowning_damage(&self, full_health: i32) -> f32 {
        full_health as f32 * self.damage
    }
}

#[cfg(test)]
mod tests {
    use super::Movement;

    #[test]
    fn weight_slows() {
        let movement = Movement::default();
        assert_eq!(movement.drawn_weapon_factor(0.0), 1.0);
        assert_eq!(movement.drawn_weapon_factor(1000.0), movement.heavy_weapon_speed);
        assert_eq!(movement.run_speed(0.0, 50.0, false) * 2.0, movement.run_speed(0.0, 100.0, false));
        assert!(movement.run_speed(100.0, 100.0, false) < movement.run_speed(0.0, 100.0, false));
    }
}
