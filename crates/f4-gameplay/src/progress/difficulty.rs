//! Which difficulty the player chose.

use f4_core::formulas::difficulty::Difficulty;

use super::News;

/// A new difficulty, and what others are told of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DifficultyChange {
    /// What it was.
    pub from: Difficulty,
    /// What it is now.
    pub to: Difficulty,
}

/// The difficulty of a save that was loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedDifficulty {
    /// The difficulty.
    pub difficulty: Difficulty,
    /// Whether the player has to be told that the old survival is now very hard.
    pub was_lowered: bool,
}

/// The difficulty for the number of the setting `iDifficulty:GamePlay`.
///
/// Numbers that are too low are very easy. 5 and more are survival, of the kind that `has_true_survival` says, which is
/// the setting `bStroud:Gameplay`.
pub fn chosen_difficulty(number: i32, has_true_survival: bool) -> Difficulty {
    match number {
        ..=0 => Difficulty::VeryEasy,
        1 => Difficulty::Easy,
        2 => Difficulty::Normal,
        3 => Difficulty::Hard,
        4 => Difficulty::VeryHard,
        _ if has_true_survival => Difficulty::TrueSurvival,
        _ => Difficulty::Survival,
    }
}

/// What the global variables in the list `HardcoreModeSettingsFormList` are set to.
pub fn survival_flag(difficulty: Difficulty) -> f32 {
    if difficulty == Difficulty::TrueSurvival { 1.0 } else { 0.0 }
}

impl DifficultyChange {
    /// The change when the player chooses another difficulty, or nothing if it is the same.
    pub fn new(from: Difficulty, to: Difficulty) -> Option<Self> {
        (from != to).then_some(Self { from, to })
    }

    /// The change at the start of a new game, which is always told.
    pub fn for_new_game(difficulty: Difficulty) -> Self {
        Self { from: difficulty, to: difficulty }
    }

    /// What others are told.
    pub fn news(self) -> News {
        News::Difficulty { from: self.from, to: self.to }
    }
}

impl LoadedDifficulty {
    /// The difficulty after loading. `saved` is the number that the save has among its statistics, which is
    /// [`Self::statistic`]. Old saves have 0, and keep the player's setting.
    pub fn new(saved: i32, setting: i32, has_true_survival: bool) -> Self {
        if saved > 0 {
            let difficulty = chosen_difficulty(saved - 1, has_true_survival);
            return Self { difficulty, was_lowered: false };
        }
        match chosen_difficulty(setting, has_true_survival) {
            Difficulty::TrueSurvival => Self { difficulty: Difficulty::VeryHard, was_lowered: true },
            difficulty => Self { difficulty, was_lowered: false },
        }
    }

    /// The number of a difficulty among the statistics.
    pub fn statistic(difficulty: Difficulty) -> i32 {
        difficulty as i32 + 1
    }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::difficulty::Difficulty;

    use super::{LoadedDifficulty, chosen_difficulty};

    #[test]
    fn numbers_beyond_the_ends_count_as_the_ends() {
        assert_eq!([-3, 2, 9].map(|number| chosen_difficulty(number, true) as i32), [0, 2, 6]);
        assert_eq!(chosen_difficulty(6, false), Difficulty::Survival);
    }

    #[test]
    fn a_save_wins_over_the_setting() {
        let load = |saved, setting| {
            let loaded = LoadedDifficulty::new(saved, setting, true);
            (loaded.difficulty, loaded.was_lowered)
        };
        assert_eq!(load(2, 4), (Difficulty::Easy, false));
        assert_eq!(load(0, 3), (Difficulty::Hard, false));
        // An old save never was in the new survival.
        assert_eq!(load(0, 6), (Difficulty::VeryHard, true));
    }
}
