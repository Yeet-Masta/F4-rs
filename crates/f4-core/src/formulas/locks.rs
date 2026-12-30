//! Locks and terminals.

use super::{limit, round};
use crate::settings::settings;

/// How hard it is to pick a lock or to hack a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockLevel {
    /// Novice.
    Easy,
    /// Advanced.
    Average,
    /// Expert.
    Hard,
    /// Master.
    VeryHard,
}

/// Whether the player's perks allow to try locks or terminals of `level`. The perks get -1, which allows
/// none, and raise it to the highest level they allow.
pub fn perks_allow(level: LockLevel, perks: impl FnOnce(f32) -> f32) -> bool {
    perks(-1.0) >= f32::from(level as u8)
}

settings! {
    /// Opening locks without the lock picking game.
    pub struct ForcedLocks {
        /// Percent for each point of perception.
        perception_factor: f32 = Game("fLockSkillMult", 12.0),
        /// Percent without perception.
        base: f32 = Game("fLockSkillBase", 0.0),
        /// Least chance.
        min_chance: f32 = Game("fLockMinChance", 0.0),
        /// Greatest chance.
        max_chance: f32 = Game("fLockMaxChance", 1.0),
    }
}

impl ForcedLocks {
    /// Chance to open a lock whose difficulty takes `difficulty` percent.
    pub fn chance(&self, perception: f32, difficulty: i32) -> f32 {
        let percent = self.perception_factor * perception + self.base - difficulty as f32;
        limit(percent * 0.01, self.min_chance, self.max_chance)
    }
}

settings! {
    /// The lock picking game. Its skill is a number that the caller gets from the player's values.
    pub struct Lockpicking {
        /// Degrees of the sweet spot for each point of skill.
        sweet_spot_skill_factor: f32 = Game("fLockpickSkillSweetSpotMult", 0.012),
        /// Degrees of the sweet spot without skill.
        sweet_spot_base: f32 = Game("fLockpickSkillSweetSpotBase", 0.82),
        /// Degrees that the sweet spot grows by for each broken pick.
        broken_pick_bonus: f32 = Game("fLockpickBrokenPicksMult", 5.0),
        /// Factor for the sweet spot of easy locks.
        sweet_spot_easy: f32 = Game("fSweetSpotEasy", 17.0),
        /// Factor for the sweet spot of average locks.
        sweet_spot_average: f32 = Game("fSweetSpotAverage", 8.0),
        /// Factor for the sweet spot of hard locks.
        sweet_spot_hard: f32 = Game("fSweetSpotHard", 5.0),
        /// Factor for the sweet spot of very hard locks.
        sweet_spot_very_hard: f32 = Game("fSweetSpotVeryHard", 3.0),
        /// Degrees around the sweet spot in which the lock turns partly, for each point of skill.
        partial_skill_factor: f32 = Game("fLockpickSkillPartialPickMult", 0.0),
        /// Degrees around the sweet spot in which the lock turns partly, without skill.
        partial_base: f32 = Game("fLockpickSkillPartialPickBase", 1.0),
        /// Factor for that range of easy locks.
        partial_easy: f32 = Game("fPartialPickEasy", 26.0),
        /// Factor for that range of average locks.
        partial_average: f32 = Game("fPartialPickAverage", 26.0),
        /// Factor for that range of hard locks.
        partial_hard: f32 = Game("fPartialPickHard", 26.0),
        /// Factor for that range of very hard locks.
        partial_very_hard: f32 = Game("fPartialPickVeryHard", 26.0),
        /// Seconds until a pick breaks, for each point of skill.
        break_skill_factor: f32 = Game("fLockpickBreakSkillMult", 0.005),
        /// Seconds until a pick breaks, without skill.
        break_base: f32 = Game("fLockpickBreakSkillBase", 1.0),
        /// Factor for these seconds in easy locks.
        break_easy: f32 = Game("fLockpickBreakApprentice", 1.0),
        /// Factor for these seconds in average locks.
        break_average: f32 = Game("fLockpickBreakAdept", 0.75),
        /// Factor for these seconds in hard locks.
        break_hard: f32 = Game("fLockpickBreakExpert", 0.5),
        /// Factor for these seconds in very hard locks.
        break_very_hard: f32 = Game("fLockpickBreakMaster", 0.25),
    }
}

impl Lockpicking {
    /// Degrees of the range in which the lock opens, after `broken_picks` picks broke in it.
    pub fn sweet_spot(&self, skill: f32, level: LockLevel, broken_picks: u32, perks: f32) -> f32 {
        let factor = [self.sweet_spot_easy, self.sweet_spot_average, self.sweet_spot_hard, self.sweet_spot_very_hard]
            [level as usize];
        factor * ((self.sweet_spot_skill_factor * skill + self.sweet_spot_base) * perks)
            + broken_picks as f32 * self.broken_pick_bonus
    }

    /// Degrees on both sides of the sweet spot in which the lock turns partly.
    pub fn partial_range(&self, skill: f32, level: LockLevel) -> f32 {
        let factor =
            [self.partial_easy, self.partial_average, self.partial_hard, self.partial_very_hard][level as usize];
        factor * (self.partial_skill_factor * skill + self.partial_base)
    }

    /// Seconds that a pick lasts when it is forced. The game's own locks have a `factor` of 1.
    pub fn seconds_until_break(&self, skill: f32, level: LockLevel, factor: f32) -> f32 {
        let level = [self.break_easy, self.break_average, self.break_hard, self.break_very_hard][level as usize];
        (self.break_skill_factor * skill + self.break_base) * (level * factor)
    }
}

settings! {
    /// Experience points for opening a lock.
    pub struct LockExperience {
        /// For easy locks.
        easy: f32 = Game("fLockpickXPRewardEasy", 30.0),
        /// For average locks.
        average: f32 = Game("fLockpickXPRewardAverage", 40.0),
        /// For hard locks.
        hard: f32 = Game("fLockpickXPRewardHard", 50.0),
        /// For very hard locks.
        very_hard: f32 = Game("fLockpickXPRewardVeryHard", 60.0),
    }
}

impl LockExperience {
    /// The points for a lock of `level`.
    pub fn points(&self, level: LockLevel) -> f32 {
        [self.easy, self.average, self.hard, self.very_hard][level as usize]
    }
}

settings! {
    /// The words on the screen of the hacking game.
    pub struct HackingWords {
        /// Number of words with the highest intelligence.
        min_words: i32 = Game("iHackingMinWords", 6),
        /// Number of words with the lowest intelligence.
        max_words: i32 = Game("iHackingMaxWords", 20),
    }
}

impl HackingWords {
    /// Number of words that somebody with `intelligence` has to choose from. The screen has room for 20.
    pub fn count(&self, intelligence: f32) -> u32 {
        let max = (self.max_words as u32).min(20);
        let min = (self.min_words as u32).min(max);
        let intelligence = if intelligence > 1.0 { intelligence } else { 1.0 };
        let intelligence = if intelligence < 10.0 { intelligence } else { 10.0 };
        let more = (1.0 - (intelligence - 1.0) * (1.0 / 9.0)) * (max - min) as f32;
        round(more) as u32 + min
    }
}

/// Number of letters in the words of the hacking game.
pub fn password_length(level: u32, longer: bool) -> u32 {
    (2 * level + u32::from(longer) + 4).min(12)
}

#[cfg(test)]
mod tests {
    use super::{HackingWords, LockLevel, Lockpicking, password_length, perks_allow};

    #[test]
    fn harder_locks_leave_less_room() {
        let picking = Lockpicking::default();
        let room = |level| picking.sweet_spot(5.0, level, 0, 1.0);
        assert!(room(LockLevel::Easy) > room(LockLevel::VeryHard));
    }

    #[test]
    fn perks_open_locks_up_to_a_level() {
        assert!(!perks_allow(LockLevel::Easy, |none| none));
        assert!(perks_allow(LockLevel::Hard, |_| 2.0));
        assert!(!perks_allow(LockLevel::VeryHard, |_| 2.0));
    }

    #[test]
    fn intelligence_leaves_fewer_words() {
        let words = HackingWords::default();
        assert_eq!(words.count(1.0), words.max_words.min(20) as u32);
        assert_eq!(words.count(10.0), words.min_words as u32);
        assert_eq!(
            [(0, false), (1, true), (9, false)].map(|(level, longer)| password_length(level, longer)),
            [4, 7, 12]
        );
    }
}
