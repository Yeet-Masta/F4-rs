//! Getting out of the way, and looking for somebody who is gone.

use f4_core::settings::settings;
use f4_forms::combat::CombatChoices;

use super::{mix, stretch};

settings! {
    /// How likely somebody gets out of the way of something dangerous.
    pub struct Evasion {
        /// Chance to stay away from it for styles with 0.
        min_avoid_chance: f32 = Game("fCombatAvoidThreatChanceMin", 0.0),
        /// Chance to stay away from it for styles with 1.
        max_avoid_chance: f32 = Game("fCombatAvoidThreatChanceMax", 1.0),
        /// Chance to dodge it for styles with 0.
        min_dodge_chance: f32 = Game("fCombatDodgeChanceMin", 0.0),
        /// Chance to dodge it for styles with 1.
        max_dodge_chance: f32 = Game("fCombatDodgeChanceMax", 1.0),
        /// Chance to evade it for styles with 0.
        min_evade_chance: f32 = Game("fCombatEvadeChanceMin", 0.0),
        /// Chance to evade it for styles with 1.
        max_evade_chance: f32 = Game("fCombatEvadeChanceMax", 1.0),
    }
}

impl Evasion {
    /// How likely they stay away from it.
    pub fn avoid_chance(&self, style: &CombatChoices) -> f32 {
        mix(self.min_avoid_chance, self.max_avoid_chance, style.avoid_threat_chance)
    }

    /// How likely they dodge it.
    pub fn dodge_chance(&self, style: &CombatChoices) -> f32 {
        mix(self.min_dodge_chance, self.max_dodge_chance, style.dodge_threat_chance)
    }

    /// How likely they evade it.
    pub fn evade_chance(&self, style: &CombatChoices) -> f32 {
        mix(self.min_evade_chance, self.max_evade_chance, style.evade_threat_chance)
    }
}

settings! {
    /// When somebody begins to look for a target that is gone.
    pub struct SearchStart {
        /// Distance of the target up to which the time is shortest.
        near: f32 = Game("fCombatSearchStartWaitDistanceMin", 256.0),
        /// Distance of the target from which on the time is longest.
        far: f32 = Game("fCombatSearchStartWaitDistanceMax", 1024.0),
        /// Time to wait for a near one.
        min_wait: f32 = Game("fCombatSearchStartWaitTimeMin", 0.25),
        /// Time to wait for a far one.
        max_wait: f32 = Game("fCombatSearchStartWaitTimeMax", 1.0),
    }
}

impl SearchStart {
    /// How long they wait first. The time grows with the square of the distance.
    pub fn wait(&self, distance_squared: f32) -> f32 {
        stretch(distance_squared, [self.near * self.near, self.far * self.far], [self.min_wait, self.max_wait])
    }
}

settings! {
    /// How often somebody on the way to a target looks where it is now.
    pub struct TargetUpdate {
        /// Distance of the target up to which the time is shortest.
        near: f32 = Game("fCombatPathingRefLocationUpdateTimeDistanceMin", 1024.0),
        /// Distance of the target from which on the time is longest.
        far: f32 = Game("fCombatPathingRefLocationUpdateTimeDistanceMax", 4096.0),
        /// Time between two looks at a near one.
        min_interval: f32 = Game("fCombatPathingRefLocationUpdateTimeMin", 0.25),
        /// Time between two looks at a far one.
        max_interval: f32 = Game("fCombatPathingRefLocationUpdateTimeMax", 2.5),
    }
}

impl TargetUpdate {
    /// The time between two looks. It grows with the square of the distance.
    pub fn interval(&self, distance_squared: f32) -> f32 {
        stretch(distance_squared, [self.near * self.near, self.far * self.far], [self.min_interval, self.max_interval])
    }
}

#[cfg(test)]
mod tests {
    use super::{SearchStart, TargetUpdate};

    #[test]
    fn far_targets_get_more_time() {
        let wait = |distance: f32| SearchStart::default().wait(distance * distance);
        assert_eq!([wait(100.0), wait(256.0), wait(2000.0)], [0.25, 0.25, 1.0]);
        let interval = |distance: f32| TargetUpdate::default().interval(distance * distance);
        assert_eq!([interval(0.0), interval(1024.0), interval(4096.0)], [0.25, 0.25, 2.5]);
    }
}
