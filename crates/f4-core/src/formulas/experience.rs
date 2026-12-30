//! Experience points and levels.

use crate::settings::settings;

settings! {
    /// How many experience points each level takes.
    pub struct Levels {
        /// Points from level 1 to level 2.
        first: i32 = Game("iXPBase", 1000),
        /// Points that each further level takes more than the one before.
        growth: i32 = Game("iXPBumpBase", 100),
    }
}

impl Levels {
    /// All points that somebody needs to get from level 1 to `level`.
    pub fn points(&self, level: u32) -> f32 {
        let [before, two_before] = [1, 2].map(|levels| level.wrapping_sub(levels));
        self.growth as f32 * 0.5 * before as f32 * two_before as f32 + before.wrapping_mul(self.first as u32) as f32
    }
}

settings! {
    /// Experience points for what the player does.
    pub struct Rewards {
        /// For hacking a terminal.
        hacking: f32 = Game("fHackingExperienceBase", 10.0),
        /// Part of somebody's health that the player has to take to get points for their death.
        kill_share: f32 = Game("fXPDeathRewardHealthThreshold", 0.75),
        /// Change of the factor for all points for each point of intelligence.
        intelligence_factor: f32 = Game("fXPModMult", 0.1),
        /// Factor for all points without intelligence.
        intelligence_base: f32 = Game("fXPModBase", 0.5),
    }
}

impl Rewards {
    /// Whether the player gets points for the death of somebody with `full_health` to whom the player did
    /// `damage`.
    pub fn counts_as_kill(&self, damage: f32, full_health: f32) -> bool {
        damage >= full_health * self.kill_share
    }

    /// What a reward of `points` is worth to somebody with `intelligence`: at least 1 point.
    pub fn earned(&self, points: f32, intelligence: f32) -> f32 {
        let points = (self.intelligence_factor * intelligence + self.intelligence_base) * points;
        if points > 1.0 { points } else { 1.0 }
    }
}

settings! {
    /// How much some actions use a skill.
    pub struct SkillUse {
        /// For breaking a lock pick.
        broken_pick: f32 = Game("fSkillUsageLockPickBroken", 1.0),
        /// Detection level from which on sneaking does not count as such.
        detected: i32 = Game("iSkillUsageSneakFullDetection", 100),
        /// For each second of sneaking.
        sneaking: f32 = Game("fSkillUsageSneakPerSecond", 0.5),
    }
}

impl SkillUse {
    /// The use for a second of sneaking near somebody whose detection level is `detection`. A level of 0
    /// and one of -1000 stand for nobody near.
    pub fn sneaking(&self, detection: i32) -> f32 {
        if detection == 0 || detection >= self.detected || detection == -1000 { 0.0 } else { self.sneaking }
    }
}

#[cfg(test)]
mod tests {
    use super::{Levels, Rewards};

    #[test]
    fn levels_take_more_and_more_points() {
        let levels = Levels { first: 200, growth: 75 };
        assert_eq!([1, 2, 3, 4].map(|level| levels.points(level)), [0.0, 200.0, 475.0, 825.0]);
    }

    #[test]
    fn a_reward_is_at_least_one_point() {
        let rewards = Rewards::default();
        assert_eq!(rewards.earned(100.0, 5.0), 100.0);
        assert_eq!(rewards.earned(0.0, 5.0), 1.0);
    }
}
