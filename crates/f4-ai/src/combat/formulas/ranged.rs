//! Bows, throwing, and moving while shooting.

use f4_core::{random::Random, settings::settings};
use f4_forms::combat::FarMovement;

use super::{Temper, mix, stretch};

settings! {
    /// How much bolder shooters are near the enemy.
    pub struct CloseShooting {
        /// How boldly those attack who are near, if they are not bolder anyway.
        boldness: f32 = Game("fCombatRangedTargetCloseOffsensiveMult", 1.0),
        /// Distance up to which one is near.
        near: f32 = Game("fCombatRangedTargetCloseDistanceMin", 256.0),
        /// Distance from which on it does not count any more.
        far: f32 = Game("fCombatRangedTargetCloseDistanceMax", 512.0),
    }
}

impl CloseShooting {
    /// How boldly a shooter attacks. `distance` is the least that the target will have
    /// ([`TargetDistance::range`](super::ranges::TargetDistance::range)), or nothing outside a fight.
    pub fn boldness(&self, temper: &Temper, distance: Option<f32>) -> f32 {
        let boldness = temper.boldness();
        if boldness >= self.boldness {
            return boldness;
        }
        let nearness = stretch(distance.unwrap_or(f32::MAX), [self.near, self.far], [1.0, 0.0]);
        mix(boldness, self.boldness, nearness)
    }
}

settings! {
    /// How somebody shoots with a bow.
    pub struct BowAttack {
        /// Chance to shoot for those who do not attack by nature.
        min_chance: f32 = Game("fCombatRangedBowAttackChanceMin", 0.05),
        /// Chance to shoot for those who attack most.
        max_chance: f32 = Game("fCombatRangedBowAttackChanceMax", 1.0),
        /// Time after a shot until the chance is greatest.
        rest_time: f32 = Game("fCombatRangedBowAttackChanceLastAttackBonusTime", 10.0),
        /// Part of the chance that is added after that time.
        rested_bonus: f32 = Game("fCombatRangedBowAttackChanceLastAttackBonus", 0.5),
        /// Room between the two within which an arrow is not held for long.
        near: f32 = Game("fCombatRangedBowAttackHoldTimeMinDistance", 256.0),
        /// Least time to hold an arrow, for everybody.
        min_hold: f32 = Game("fCombatRangedBowAttackHoldTimeAbsoluteMin", 0.1),
        /// Greatest time to hold an arrow for those who attack most.
        bold_hold: f32 = Game("fCombatRangedBowAttackHoldTimeMin", 0.25),
        /// Greatest time to hold an arrow for those who do not attack by nature.
        calm_hold: f32 = Game("fCombatRangedBowAttackHoldTimeMax", 1.5),
    }
}

impl BowAttack {
    /// How likely they shoot, with the boldness from [`CloseShooting::boldness`]. `since_attack` is the time since
    /// their last attack, in a fight.
    pub fn chance(&self, boldness: f32, since_attack: Option<f32>) -> f32 {
        let chance = mix(self.min_chance, self.max_chance, boldness);
        since_attack.map_or(chance, |time| {
            stretch(time.min(self.rest_time), [0.0, self.rest_time], [0.0, self.rested_bonus * chance]) + chance
        })
    }

    /// How long they hold an arrow, with the boldness from [`CloseShooting::boldness`]. `extents` is how much of the
    /// distance the two bodies take up.
    pub fn hold_time(&self, boldness: f32, extents: f32, distance_squared: f32, random: &mut Random) -> f32 {
        let near = extents + self.near;
        let boldness = if distance_squared < near * near { 1.0 } else { boldness };
        random.between(self.min_hold, mix(self.calm_hold, self.bold_hold, boldness))
    }
}

settings! {
    /// How likely somebody throws something.
    pub struct Throwing {
        /// Chance to throw a weapon for those who do not attack by nature.
        min_chance: f32 = Game("fCombatRangedThrowChanceMin", 0.0),
        /// Chance to throw a weapon for those who attack most.
        max_chance: f32 = Game("fCombatRangedThrowChanceMax", 0.1),
        /// Chance to throw a grenade for those who do not attack by nature.
        min_grenade_chance: f32 = Game("fCombatRangedGrenadeThrowChanceMin", 0.0),
        /// Chance to throw a grenade for those who attack most.
        max_grenade_chance: f32 = Game("fCombatRangedGrenadeThrowChanceMax", 0.05),
    }
}

impl Throwing {
    /// How likely they throw a weapon.
    pub fn chance(&self, temper: &Temper) -> f32 {
        mix(self.min_chance, self.max_chance, temper.boldness())
    }

    /// How likely they throw a grenade.
    pub fn grenade_chance(&self, temper: &Temper) -> f32 {
        mix(self.min_grenade_chance, self.max_grenade_chance, temper.boldness())
    }
}

settings! {
    /// Moving between shots.
    pub struct RangedMovement {
        /// Least time to stay for styles with 0.
        shortest_min_wait: f32 = Game("fCombatRangedMovementMinWaitTimeMin", 0.25),
        /// Least time to stay for styles with 1.
        longest_min_wait: f32 = Game("fCombatRangedMovementMinWaitTimeMax", 2.5),
        /// Greatest time to stay for styles with 0.
        shortest_max_wait: f32 = Game("fCombatRangedMovementMaxWaitTimeMin", 0.75),
        /// Greatest time to stay for styles with 1.
        longest_max_wait: f32 = Game("fCombatRangedMovementMaxWaitTimeMax", 5.0),
        /// Chance to change the distance for styles with 0.
        min_adjust_chance: f32 = Game("fCombatAdjustRangeChanceMin", 0.0),
        /// Chance to change the distance for styles with 1.
        max_adjust_chance: f32 = Game("fCombatAdjustRangeChanceMax", 1.0),
        /// Time until the distance may change again for styles with 1.
        min_adjust_delay: f32 = Game("fCombatAdjustRangeDelayTimeMin", 0.5),
        /// Time until the distance may change again for styles with 0.
        max_adjust_delay: f32 = Game("fCombatAdjustRangeDelayTimeMax", 5.0),
    }
}

impl RangedMovement {
    /// How long they stay where they are.
    pub fn wait(&self, style: &FarMovement, random: &mut Random) -> f32 {
        let min = mix(self.shortest_min_wait, self.longest_min_wait, style.wait);
        let max = mix(self.shortest_max_wait, self.longest_max_wait, style.wait);
        random.between(min, max)
    }

    /// How likely they change the distance from the enemy.
    pub fn adjust_chance(&self, style: &FarMovement) -> f32 {
        mix(self.min_adjust_chance, self.max_adjust_chance, style.adjust_range)
    }

    /// How long it takes until they may change the distance again.
    pub fn adjust_delay(&self, style: &FarMovement) -> f32 {
        mix(self.max_adjust_delay, self.min_adjust_delay, style.adjust_range)
    }
}

settings! {
    /// Steps to the side.
    pub struct Strafing {
        /// Least distance to go.
        min_distance: f32 = Game("fCombatStrafeDistanceMin", 64.0),
        /// Greatest distance to go.
        max_distance: f32 = Game("fCombatStrafeDistanceMax", 384.0),
        /// Least distance to go, in radii of one's own body.
        min_distance_in_radii: f32 = Game("fCombatStrafeMinDistanceRadiusMult", 3.0),
        /// Chance for styles with 0.
        min_chance: f32 = Game("fCombatStrafeChanceMin", 0.0),
        /// Chance for styles with 1.
        max_chance: f32 = Game("fCombatStrafeChanceMax", 1.0),
        /// The cone in which the target aims at somebody, in degrees.
        aim_cone: f32 = Game("fCombatStrafeChanceTargetAimCone", 2.5),
        /// Added to the chance of those whom the target aims at.
        aimed_at_bonus: f32 = Game("fCombatStrafeChanceTargetAimBonus", 0.25),
        /// Time until the next one for styles with 1.
        min_delay: f32 = Game("fCombatStrafeDelayTimeMin", 0.5),
        /// Time until the next one for styles with 0.
        max_delay: f32 = Game("fCombatStrafeDelayTimeMax", 5.0),
    }
}

impl Strafing {
    /// How far somebody of this `radius` goes.
    pub fn distance(&self, radius: f32, random: &mut Random) -> f32 {
        random.between(self.min_distance, self.max_distance).max(radius * self.min_distance_in_radii)
    }

    /// The width of the cone in which the target aims at somebody, in radians.
    pub fn aim_cone(&self) -> f32 {
        self.aim_cone.to_radians()
    }

    /// How likely they do it. `can_strafe` is whether they can move sideways, or at least aim sideways
    /// ([`can_aim_sideways`]), and `is_aimed_at` whether they are in the target's [`aim_cone`](Self::aim_cone).
    pub fn chance(&self, style: &FarMovement, can_strafe: bool, is_aimed_at: bool) -> f32 {
        if !can_strafe {
            return 0.0;
        }
        let chance = mix(self.min_chance, self.max_chance, style.strafe);
        if is_aimed_at { chance + self.aimed_at_bonus } else { chance }
    }

    /// How long it takes until the next one.
    pub fn delay(&self, style: &FarMovement) -> f32 {
        mix(self.max_delay, self.min_delay, style.strafe)
    }
}

/// Whether somebody can go sideways and still aim at the enemy, if they can turn their aim this far to the left and to
/// the right, in radians.
pub fn can_aim_sideways(angles: [f32; 2]) -> bool {
    angles.into_iter().all(|angle| angle >= std::f32::consts::FRAC_PI_2)
}

settings! {
    /// Shooting from a crouch.
    pub struct Crouching {
        /// Chance for styles with 0.
        min_chance: f32 = Game("fCombatCrouchChanceMin", 0.0),
        /// Chance for styles with 1.
        max_chance: f32 = Game("fCombatCrouchChanceMax", 1.0),
        /// Factor for the chance of those who sneak anyway.
        sneaking_factor: f32 = Game("fCombatCrouchSneakBonus", 2.0),
        /// Least time.
        min_time: f32 = Game("fCombatCrouchTimeMin", 3.0),
        /// Greatest time for styles with 1.
        max_time: f32 = Game("fCombatCrouchTimeMax", 6.0),
    }
}

impl Crouching {
    /// How likely they crouch.
    pub fn chance(&self, style: &FarMovement, is_sneaking: bool) -> f32 {
        let chance = mix(self.min_chance, self.max_chance, style.crouch);
        if is_sneaking { self.sneaking_factor * chance } else { chance }
    }

    /// How long they crouch.
    pub fn time(&self, style: &FarMovement, random: &mut Random) -> f32 {
        random.between(self.min_time, mix(self.min_time, self.max_time, style.crouch))
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::combat::FarMovement;

    use super::{BowAttack, CloseShooting, Crouching, Strafing, can_aim_sideways};
    use crate::combat::formulas::Temper;

    #[test]
    fn shooters_are_bolder_near_the_enemy() {
        let temper = Temper { offensive: 0.5, defensive: 0.5, restraint: 1.0 };
        let boldness = |distance| CloseShooting::default().boldness(&temper, distance);
        assert_eq!([Some(100.0), Some(384.0), Some(600.0), None].map(boldness), [1.0, 0.75, 0.5, 0.5]);
    }

    #[test]
    fn rest_makes_shots_likelier() {
        let chance = |time| BowAttack::default().chance(1.0, time);
        assert_eq!([None, Some(0.0), Some(5.0), Some(50.0)].map(chance), [1.0, 1.0, 1.25, 1.5]);
    }

    #[test]
    fn moving_depends_on_what_the_target_does() {
        let style = FarMovement { strafe: 0.5, crouch: 0.25, ..FarMovement::default() };
        let strafe = |can, aimed| Strafing::default().chance(&style, can, aimed);
        assert_eq!([strafe(false, true), strafe(true, false), strafe(true, true)], [0.0, 0.5, 0.75]);
        assert_eq!([false, true].map(|sneaks| Crouching::default().chance(&style, sneaks)), [0.25, 0.5]);
        assert_eq!([[1.5, 2.0], [1.6, 1.6]].map(can_aim_sideways), [false, true]);
    }
}
