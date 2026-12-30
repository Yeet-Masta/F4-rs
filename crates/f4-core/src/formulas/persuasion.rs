//! Talking people into something.

use crate::settings::settings;

/// How hard it is to persuade somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Challenge {
    /// Easy.
    Easy,
    /// Neither easy nor hard.
    Medium,
    /// Hard.
    Hard,
}

settings! {
    /// Chance to persuade somebody, in percent, and the experience points for it.
    pub struct Persuasion {
        /// For each point of charisma, if it is easy.
        easy_factor: f32 = Game("fAVDCharismaMultEasy", 5.0),
        /// For any charisma, if it is easy.
        easy_base: f32 = Game("fAVDCharismaBaseEasy", 50.0),
        /// For each point of charisma, if it is neither easy nor hard.
        medium_factor: f32 = Game("fAVDCharismaMultMedium", 4.0),
        /// For any charisma, if it is neither easy nor hard.
        medium_base: f32 = Game("fAVDCharismaBaseMedium", 25.0),
        /// For each point of charisma, if it is hard.
        hard_factor: f32 = Game("fAVDCharismaMultHard", 3.0),
        /// For any charisma, if it is hard.
        hard_base: f32 = Game("fAVDCharismaBaseHard", 0.0),
        /// Least chance.
        min_chance: f32 = Game("fAVDCharismaMin", 5.0),
        /// Greatest chance.
        max_chance: f32 = Game("fAVDCharismaMax", 95.0),
        /// Experience points for something easy.
        easy_experience: f32 = Game("fAVDCharismaXPEasy", 5.0),
        /// Experience points for something in between.
        medium_experience: f32 = Game("fAVDCharismaXPMedium", 10.0),
        /// Experience points for something hard.
        hard_experience: f32 = Game("fAVDCharismaXPHard", 15.0),
    }
}

impl Persuasion {
    /// Chance of somebody with `charisma`, before perks. Without a challenge it always works, as far as
    /// the greatest chance allows.
    pub fn chance(&self, charisma: f32, challenge: Option<Challenge>) -> f32 {
        let chance = match challenge {
            None => 100.0,
            Some(Challenge::Easy) => self.easy_factor * charisma + self.easy_base,
            Some(Challenge::Medium) => self.medium_factor * charisma + self.medium_base,
            Some(Challenge::Hard) => self.hard_factor * charisma + self.hard_base,
        };
        let chance = if chance > self.min_chance { chance } else { self.min_chance };
        if chance >= self.max_chance { self.max_chance } else { chance }
    }

    /// Experience points for a success, before perks. What always works counts as easy. The game gives
    /// none for something that the player can try again and again.
    pub fn experience(&self, challenge: Option<Challenge>) -> f32 {
        match challenge {
            None | Some(Challenge::Easy) => self.easy_experience,
            Some(Challenge::Medium) => self.medium_experience,
            Some(Challenge::Hard) => self.hard_experience,
        }
    }
}
