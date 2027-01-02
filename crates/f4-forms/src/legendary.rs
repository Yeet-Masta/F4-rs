//! Who is a legendary enemy.

use f4_core::{
    formulas::difficulty::{Difficulty, DifficultyFactors},
    random::Random,
    settings::settings,
};

use crate::cast::lowest_bytes;

settings! {
    /// How many enemies are legendary.
    pub struct LegendarySettings {
        /// How many others appear at least before the next legendary one. The difficulty changes it.
        rarity: u32 = Game("uLegendaryRarity", 200),
    }
}

/// The difficulty by its number in the setting `iDifficulty`.
///
/// The setting `bStroud` decides which survival there is: it is on for the newer one.
pub fn difficulty_from_setting(number: i32, has_true_survival: bool) -> Difficulty {
    match number {
        ..=0 => Difficulty::VeryEasy,
        1 => Difficulty::Easy,
        2 => Difficulty::Normal,
        3 => Difficulty::Hard,
        4 => Difficulty::VeryHard,
        5.. if has_true_survival => Difficulty::TrueSurvival,
        5.. => Difficulty::Survival,
    }
}

/// What decides how many people are legendary.
#[derive(Clone, Copy, Debug)]
pub struct LegendaryRules<'a> {
    /// How hard the player wants the game to be.
    pub difficulty: Difficulty,
    /// What that changes.
    pub factors: &'a DifficultyFactors,
    /// The settings.
    pub settings: &'a LegendarySettings,
}

/// Decides who is legendary. There is a while between one and the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegendaryOdds {
    /// How many appeared since the last legendary one. Only those count who choose templates from leveled lists.
    since_last: u32,
}

impl LegendaryOdds {
    /// Begins after this many who were not legendary.
    pub fn after(since_last: u32) -> Self {
        Self { since_last }
    }

    /// How many appeared since the last legendary one.
    pub fn since_last(self) -> u32 {
        self.since_last
    }

    /// Whether the next one who appears is legendary. Ask once for each who takes templates from leveled lists and is
    /// alive.
    ///
    /// `chance` is the value that the global [`legendary_chance`](crate::person::Templates::legendary_chance) has now,
    /// in percent, before the difficulty changes it. It is nothing for those who cannot be legendary, because they have
    /// no such global or no template for it. They count as well.
    pub fn is_next(&mut self, chance: Option<f32>, rules: LegendaryRules<'_>, random: &mut Random) -> bool {
        let LegendaryRules { difficulty, factors, settings } = rules;
        let of_difficulty = |factors: [f32; 7]| factors[difficulty as usize];
        self.since_last = self.since_last.wrapping_add(1);
        // The original only keeps the lowest bytes.
        if self.since_last <= lowest_bytes(of_difficulty(factors.legendary_rarity) * settings.rarity as f32) {
            return false;
        }
        let Some(chance) = chance else { return false };
        let roll = random.index_between(0, 100) as f32;
        // If the chance is not a number, it always happens.
        let is_missed = roll >= chance * of_difficulty(factors.legendary_chance);
        if !is_missed {
            self.since_last = 0;
        }
        !is_missed
    }
}

#[cfg(test)]
mod tests {
    use f4_core::{
        formulas::difficulty::{Difficulty, DifficultyFactors},
        random::Random,
    };

    use super::{LegendaryOdds, LegendaryRules, LegendarySettings, difficulty_from_setting};

    fn after(since_last: u32, chance: Option<f32>, difficulty: Difficulty) -> (bool, u32) {
        let (factors, settings) = (&DifficultyFactors::default(), &LegendarySettings::default());
        let mut odds = LegendaryOdds::after(since_last);
        let is_legendary = odds.is_next(chance, LegendaryRules { difficulty, factors, settings }, &mut Random::new(1));
        (is_legendary, odds.since_last())
    }

    #[test]
    fn there_is_a_while_between_them() {
        assert_eq!(after(199, Some(100.0), Difficulty::Hard), (false, 200));
        assert_eq!(after(200, Some(100.0), Difficulty::Hard), (true, 0));
        assert_eq!(after(399, Some(100.0), Difficulty::Normal), (false, 400));
        assert_eq!(after(400, Some(100.0), Difficulty::Normal), (true, 0));
        assert_eq!(after(20, Some(5.0), Difficulty::TrueSurvival), (true, 0));
    }

    #[test]
    fn who_has_no_chance_is_never_legendary() {
        assert_eq!(after(5000, None, Difficulty::Hard), (false, 5001));
        assert_eq!(after(5000, Some(0.0), Difficulty::Hard), (false, 5001));
    }

    #[test]
    fn odd_settings_have_a_difficulty() {
        let of = |number| difficulty_from_setting(number, true);
        assert_eq!([-1, 0, 1].map(of), [Difficulty::VeryEasy, Difficulty::VeryEasy, Difficulty::Easy]);
        assert_eq!([2, 3, 4].map(of), [Difficulty::Normal, Difficulty::Hard, Difficulty::VeryHard]);
        assert_eq!([5, 6, 7].map(of), [Difficulty::TrueSurvival; 3]);
        assert_eq!(difficulty_from_setting(6, false), Difficulty::Survival);
    }
}
