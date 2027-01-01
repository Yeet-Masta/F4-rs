//! Moving close to the enemy: advance, fall back, circle, flank and charge.

use std::f32::consts::SQRT_2;

use f4_core::{random::Random, settings::settings};
use f4_forms::combat::CloseMovement;

use super::{Range, Temper, lean, mix, stretch};

settings! {
    /// How near somebody goes while they advance.
    pub struct Advance {
        /// Factor for how much they protect themselves from a target that can do nothing.
        helpless_target_factor: f32 = Game("fCombatAdvanceRadiusStaggerMult", 0.0),
        /// Least distance for those who only attack.
        inner_bold: f32 = Game("fCombatAdvanceInnerRadiusMin", 0.0),
        /// Least distance for those between the two.
        inner_even: f32 = Game("fCombatAdvanceInnerRadiusMid", 0.0),
        /// Least distance for those who only protect themselves.
        inner_careful: f32 = Game("fCombatAdvanceInnerRadiusMax", 512.0),
        /// Greatest distance for those who only attack.
        outer_bold: f32 = Game("fCombatAdvanceOuterRadiusMin", 256.0),
        /// Greatest distance for those between the two.
        outer_even: f32 = Game("fCombatAdvanceOuterRadiusMid", 512.0),
        /// Greatest distance for those who only protect themselves.
        outer_careful: f32 = Game("fCombatAdvanceOuterRadiusMax", 1024.0),
        /// Time without an attack after which the careful come nearer.
        calm_time: f32 = Game("fCombatAdvanceLastAttackedThreshold", 10.0),
    }
}

/// What counts for somebody who advances.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Approach {
    /// Whether the target can do nothing at the moment.
    pub target_is_helpless: bool,
    /// How far the target's attacks reach.
    pub target_reach: f32,
    /// The least distance at which one's own weapons work well, or 0 outside a fight.
    pub own_reach: f32,
    /// Time since one was attacked. Nothing outside a fight.
    pub since_attacked: Option<f32>,
}

impl Advance {
    /// How near to the target they go. The careful stay away only as long as that protects them: not if one of the
    /// two reaches farther than the other and the distance together, and not if nobody attacks them.
    pub fn range(&self, temper: &Temper, approach: Approach) -> Range {
        let Approach { target_is_helpless, target_reach, own_reach, since_attacked } = approach;
        let defensive =
            if target_is_helpless { temper.defensive * self.helpless_target_factor } else { temper.defensive };
        let caution = defensive - temper.boldness();
        let careful = Range {
            min: lean(caution, [self.inner_bold, self.inner_even, self.inner_careful]),
            max: lean(caution, [self.outer_bold, self.outer_even, self.outer_careful]),
        };
        let is_useless = target_reach > careful.min + own_reach
            || own_reach > careful.min + target_reach
            || since_attacked.unwrap_or(f32::MAX) > self.calm_time;
        if caution > 0.0 && is_useless { Range { min: self.inner_even, max: self.outer_even } } else { careful }
    }
}

settings! {
    /// Steps back from the enemy.
    pub struct Fallback {
        /// Chance for styles with 0.
        min_chance: f32 = Game("fCombatFallbackChanceMin", 0.0),
        /// Chance for styles with 1.
        max_chance: f32 = Game("fCombatFallbackChanceMax", 0.5),
        /// Distance for styles with 0.
        min_distance: f32 = Game("fCombatFallbackDistanceMin", 96.0),
        /// Distance for styles with 1.
        max_distance: f32 = Game("fCombatFallbackDistanceMax", 256.0),
        /// Time to wait afterwards for styles with 0.
        min_wait: f32 = Game("fCombatFallbackWaitTimeMin", 0.75),
        /// Time to wait afterwards for styles with 1.
        max_wait: f32 = Game("fCombatFallbackWaitTimeMax", 1.5),
        /// Chance to back off, for everybody.
        back_off_chance: f32 = Game("fCombatBackoffChance", 0.25),
    }
}

impl Fallback {
    /// How likely they fall back.
    pub fn chance(&self, style: &CloseMovement) -> f32 {
        mix(self.min_chance, self.max_chance, style.fallback)
    }

    /// How far somebody of this `radius` falls back: at least their own width.
    pub fn distance(&self, style: &CloseMovement, radius: f32) -> f32 {
        mix(self.min_distance, self.max_distance, style.fallback).max(radius * 2.0)
    }

    /// How long they wait afterwards.
    pub fn wait(&self, style: &CloseMovement) -> f32 {
        mix(self.min_wait, self.max_wait, style.fallback)
    }

    /// How likely they back off.
    pub fn back_off_chance(&self) -> f32 {
        self.back_off_chance
    }
}

settings! {
    /// Going around the enemy.
    pub struct Circling {
        /// Chance for styles with 0.
        min_chance: f32 = Game("fCombatCircleChanceMin", 0.0),
        /// Chance for styles with 1.
        max_chance: f32 = Game("fCombatCircleChanceMax", 0.75),
        /// Chance far from the enemy for styles with 0.
        min_distant_chance: f32 = Game("fCombatCircleDistantChanceMin", 0.25),
        /// Chance far from the enemy for styles with 1.
        max_distant_chance: f32 = Game("fCombatCircleDistantChanceMax", 0.75),
        /// Least angle, in degrees.
        min_angle: f32 = Game("fCombatCircleAngleMin", 30.0),
        /// Greatest angle, in degrees.
        max_angle: f32 = Game("fCombatCircleAngleMax", 90.0),
        /// Factor for the angle around the player.
        player_factor: f32 = Game("fCombatCircleAnglePlayerMult", 0.75),
        /// Least way to go.
        min_way: f32 = Game("fCombatCircleMinDistance", 64.0),
        /// Least way to go, in widths of one's own body.
        min_way_in_widths: f32 = Game("fCombatCircleMinDistanceWidthMult", 1.0),
    }
}

/// Whom somebody circles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circled {
    /// How far away the target is.
    pub distance: f32,
    /// Whether it is the player.
    pub is_player: bool,
}

impl Circling {
    /// How likely they circle close to the enemy.
    pub fn chance(&self, style: &CloseMovement) -> f32 {
        mix(self.min_chance, self.max_chance, style.circle)
    }

    /// How likely they circle far from the enemy.
    pub fn distant_chance(&self, style: &CloseMovement) -> f32 {
        mix(self.min_distant_chance, self.max_distant_chance, style.circle)
    }

    /// How far around the target somebody of this `width` goes, in radians.
    pub fn angle(&self, style: &CloseMovement, width: f32, target: Circled, random: &mut Random) -> f32 {
        /// What the original multiplies by. `to_degrees` takes the next greater number.
        const DEGREES_PER_RADIAN: f32 = 57.295_776;

        let widest = mix(self.min_angle, self.max_angle, style.circle);
        let wanted = random.between(self.min_angle, widest) * if target.is_player { self.player_factor } else { 1.0 };
        let way = (width * self.min_way_in_widths).max(self.min_way);
        let least = way / target.distance * DEGREES_PER_RADIAN;
        least.max(wanted).min(self.max_angle).to_radians()
    }
}

settings! {
    /// Coming from the side while others keep the enemy busy.
    pub struct Flanking {
        /// Distance from the enemy for styles with 0.
        min_distance: f32 = Game("fCombatFlankingDistanceMin", 64.0),
        /// Distance from the enemy for styles with 1.
        max_distance: f32 = Game("fCombatFlankingDistanceMax", 1024.0),
        /// By which part distances differ at random for styles with 0.
        min_variance: f32 = Game("fCombatFlankingVarianceMin", 0.0),
        /// By which part distances differ at random for styles with 1.
        max_variance: f32 = Game("fCombatFlankingVarianceMax", 0.5),
        /// Time to stalk for styles with 0.
        min_stalk_time: f32 = Game("fCombatFlankingStalkTimeMin", 0.01),
        /// Time to stalk for styles with 1.
        max_stalk_time: f32 = Game("fCombatFlankingStalkTimeMax", 10.0),
        /// Chance to distract a target that dies soon.
        min_distract_chance: f32 = Game("fCombatFlankingDistractChanceMin", 0.33),
        /// Chance to distract a target that lives for long.
        max_distract_chance: f32 = Game("fCombatFlankingDistractChanceMax", 1.0),
        /// How long a target lives at most that dies soon.
        short_life: f32 = Game("fCombatFlankingDistractTargetLifeTimeMin", 4.0),
        /// How long a target lives at least that lives for long.
        long_life: f32 = Game("fCombatFlankingDistractTargetLifeTimeMax", 20.0),
        /// Distance to distract from for styles with 0.
        min_distract_distance: f32 = Game("fCombatFlankingDistractDistanceMin", 64.0),
        /// Distance to distract from for styles with 1.
        max_distract_distance: f32 = Game("fCombatFlankingDistractDistanceMax", 512.0),
    }
}

impl Flanking {
    /// How far from the enemy they go around.
    pub fn distance(&self, style: &CloseMovement, random: &mut Random) -> f32 {
        mix(self.min_distance, self.max_distance, style.flank_distance) * self.variance(style, random)
    }

    /// How long they stalk the enemy.
    pub fn stalk_time(&self, style: &CloseMovement) -> f32 {
        mix(self.min_stalk_time, self.max_stalk_time, style.stalk_time)
    }

    /// How likely somebody who does `damage_per_second` distracts a target with this much `health`.
    pub fn distract_chance(&self, health: f32, damage_per_second: f32) -> f32 {
        stretch(
            health / damage_per_second,
            [self.short_life, self.long_life],
            [self.min_distract_chance, self.max_distract_chance],
        )
    }

    /// How far from the middle of a target of `target_radius` they distract it.
    pub fn distract_distance(&self, style: &CloseMovement, target_radius: f32, random: &mut Random) -> f32 {
        let distance = mix(self.min_distract_distance, self.max_distract_distance, style.flank_distance);
        distance * self.variance(style, random) + target_radius
    }

    fn variance(&self, style: &CloseMovement, random: &mut Random) -> f32 {
        let most = mix(self.min_variance, self.max_variance, style.flank_variance);
        random.between(-most, most) + 1.0
    }
}

settings! {
    /// Running at the enemy.
    pub struct Charging {
        /// Distance to begin from for styles with 0.
        min_distance: f32 = Game("fCombatChargingDistanceMin", 256.0),
        /// Distance to begin from for styles with 1.
        max_distance: f32 = Game("fCombatChargingDistanceMax", 1024.0),
        /// Room that is left between the two when it ends.
        room: f32 = Game("fCombatChargingRelentDistancePadding", 50.0),
        /// Room between the two within which somebody who does not hit goes closer.
        room_without_hits: f32 = Game("fCombatChargingGoCloseIfNotHittingDistance", 400.0),
    }
}

impl Charging {
    /// From how far away they charge.
    pub fn distance(&self, style: &CloseMovement) -> f32 {
        mix(self.min_distance, self.max_distance, style.charge_distance)
    }

    /// At which distance a charge ends, for two with these `widths`, seen as squares that touch with their corners.
    pub fn relent_distance(&self, widths: [f32; 2]) -> f32 {
        (widths[0] + widths[1]) * SQRT_2 + self.room
    }

    /// Within which distance somebody who does not hit goes closer, for two with these `widths`.
    pub fn go_close_distance(&self, widths: [f32; 2]) -> f32 {
        widths[0] + widths[1] + self.room_without_hits
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::combat::CloseMovement;

    use super::{Advance, Approach, Charging, Fallback};
    use crate::combat::formulas::{Range, Temper};

    #[test]
    fn the_careful_stay_away_while_they_are_attacked() {
        let careful = Temper { offensive: 0.0, defensive: 1.0, restraint: 1.0 };
        let range = |since_attacked| {
            let approach =
                Approach { target_is_helpless: false, target_reach: 100.0, own_reach: 100.0, since_attacked };
            Advance::default().range(&careful, approach)
        };
        assert_eq!(range(Some(1.0)), Range { min: 512.0, max: 1024.0 });
        assert_eq!(range(Some(11.0)), Range { min: 0.0, max: 512.0 });
        assert_eq!(range(None), Range { min: 0.0, max: 512.0 });
    }

    #[test]
    fn distances_follow_from_the_size_of_bodies() {
        let style = CloseMovement { fallback: 0.0, ..CloseMovement::default() };
        assert_eq!([20.0, 60.0].map(|radius| Fallback::default().distance(&style, radius)), [96.0, 120.0]);
        assert_eq!(Charging::default().go_close_distance([30.0, 20.0]), 450.0);
    }
}
