//! Who is a legendary enemy.

use f4_core::{random::Random, settings::settings};

use crate::{cast::lowest_bytes, person::Templates};

settings! {
    /// How many enemies are legendary.
    pub struct LegendarySettings {
        /// How many others appear at least before the next legendary one, as far as the difficulty does not change it.
        rarity: u32 = Game("uLegendaryRarity", 200),
        /// What the chance is multiplied by on the difficulty "Very Easy".
        chance_very_easy: f32 = Game("fDiffMultLegendaryChance_VE", 0.5),
        /// What the chance is multiplied by on the difficulty "Easy".
        chance_easy: f32 = Game("fDiffMultLegendaryChance_E", 1.0),
        /// What the chance is multiplied by on the difficulty "Normal".
        chance_normal: f32 = Game("fDiffMultLegendaryChance_N", 2.0),
        /// What the chance is multiplied by on the difficulty "Hard".
        chance_hard: f32 = Game("fDiffMultLegendaryChance_H", 5.0),
        /// What the chance is multiplied by on the difficulty "Very Hard".
        chance_very_hard: f32 = Game("fDiffMultLegendaryChance_VH", 10.0),
        /// What the chance is multiplied by on the old difficulty "Survival".
        chance_old_survival: f32 = Game("fDiffMultLegendaryChance_SV", 20.0),
        /// What the chance is multiplied by on the difficulty "Survival".
        chance_survival: f32 = Game("fDiffMultLegendaryChance_TSV", 20.0),
        /// What `rarity` is multiplied by on the difficulty "Very Easy".
        rarity_very_easy: f32 = Game("fDiffMultLegendaryRarity_VE", 10.0),
        /// What `rarity` is multiplied by on the difficulty "Easy".
        rarity_easy: f32 = Game("fDiffMultLegendaryRarity_E", 5.0),
        /// What `rarity` is multiplied by on the difficulty "Normal".
        rarity_normal: f32 = Game("fDiffMultLegendaryRarity_N", 2.0),
        /// What `rarity` is multiplied by on the difficulty "Hard".
        rarity_hard: f32 = Game("fDiffMultLegendaryRarity_H", 1.0),
        /// What `rarity` is multiplied by on the difficulty "Very Hard".
        rarity_very_hard: f32 = Game("fDiffMultLegendaryRarity_VH", 0.5),
        /// What `rarity` is multiplied by on the old difficulty "Survival".
        rarity_old_survival: f32 = Game("fDiffMultLegendaryRarity_SV", 0.1),
        /// What `rarity` is multiplied by on the difficulty "Survival".
        rarity_survival: f32 = Game("fDiffMultLegendaryRarity_TSV", 0.1),
    }
}

/// How hard the player wants the game to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Difficulty {
    /// "Very Easy".
    VeryEasy,
    /// "Easy".
    Easy,
    /// "Normal".
    #[default]
    Normal,
    /// "Hard".
    Hard,
    /// "Very Hard".
    VeryHard,
    /// "Survival" as it was at first, which only made enemies stronger.
    OldSurvival,
    /// "Survival" with hunger, thirst and without quick saves.
    Survival,
}

impl Difficulty {
    /// The difficulty by its number in the setting `iDifficulty`.
    ///
    /// The setting `bStroud` decides which survival there is: it is on for the new one.
    pub fn from_setting(number: i32, has_new_survival: bool) -> Self {
        match number {
            ..=0 => Self::VeryEasy,
            1 => Self::Easy,
            2 => Self::Normal,
            3 => Self::Hard,
            4 => Self::VeryHard,
            5.. if has_new_survival => Self::Survival,
            5.. => Self::OldSurvival,
        }
    }
}

impl LegendarySettings {
    /// What the chance and the rarity are multiplied by.
    fn factors(&self, difficulty: Difficulty) -> (f32, f32) {
        match difficulty {
            Difficulty::VeryEasy => (self.chance_very_easy, self.rarity_very_easy),
            Difficulty::Easy => (self.chance_easy, self.rarity_easy),
            Difficulty::Normal => (self.chance_normal, self.rarity_normal),
            Difficulty::Hard => (self.chance_hard, self.rarity_hard),
            Difficulty::VeryHard => (self.chance_very_hard, self.rarity_very_hard),
            Difficulty::OldSurvival => (self.chance_old_survival, self.rarity_old_survival),
            Difficulty::Survival => (self.chance_survival, self.rarity_survival),
        }
    }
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

    /// Whether the next one who appears is legendary. Ask once for each who chooses templates and is alive.
    ///
    /// `chance` is the value that the global [`legendary_chance`](Templates::legendary_chance) has now, in percent,
    /// before the difficulty changes it. Only those can be legendary who have one, and a template for it.
    pub fn is_next(
        &mut self,
        templates: &Templates,
        chance: Option<f32>,
        difficulty: Difficulty,
        settings: &LegendarySettings,
        random: &mut Random,
    ) -> bool {
        let (chance_factor, rarity_factor) = settings.factors(difficulty);
        self.since_last = self.since_last.wrapping_add(1);
        // The original only keeps the lowest bytes.
        if self.since_last <= lowest_bytes(rarity_factor * settings.rarity as f32) || templates.legendary.is_none() {
            return false;
        }
        let Some(chance) = chance else { return false };
        let roll = random.index_between(0, 100) as f32;
        // If the chance is not a number, it always happens.
        let is_legendary = !(roll >= chance * chance_factor);
        if is_legendary {
            self.since_last = 0;
        }
        is_legendary
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;

    use super::{Difficulty, LegendaryOdds, LegendarySettings};
    use crate::{FormId, Link, person::Templates};

    fn after(since_last: u32, chance: Option<f32>, difficulty: Difficulty) -> (bool, u32) {
        let templates = Templates { legendary: Some(Link::new(FormId(1))), ..Templates::default() };
        let (mut odds, settings) = (LegendaryOdds::after(since_last), LegendarySettings::default());
        let is_legendary = odds.is_next(&templates, chance, difficulty, &settings, &mut Random::new(1));
        (is_legendary, odds.since_last())
    }

    #[test]
    fn there_is_a_while_between_them() {
        assert_eq!(after(199, Some(100.0), Difficulty::Hard), (false, 200));
        assert_eq!(after(200, Some(100.0), Difficulty::Hard), (true, 0));
        assert_eq!(after(399, Some(100.0), Difficulty::Normal), (false, 400));
        assert_eq!(after(400, Some(100.0), Difficulty::Normal), (true, 0));
        assert_eq!(after(20, Some(5.0), Difficulty::Survival), (true, 0));
    }

    #[test]
    fn who_has_no_chance_is_never_legendary() {
        assert_eq!(after(5000, None, Difficulty::Hard), (false, 5001));
        assert_eq!(after(5000, Some(0.0), Difficulty::Hard), (false, 5001));
        let mut odds = LegendaryOdds::after(5000);
        let (settings, mut random) = (LegendarySettings::default(), Random::new(1));
        assert!(!odds.is_next(&Templates::default(), Some(100.0), Difficulty::Hard, &settings, &mut random));
    }

    #[test]
    fn odd_settings_have_a_difficulty() {
        let of = |number| Difficulty::from_setting(number, true);
        assert_eq!(
            [-1, 0, 2, 4, 5, 6, 7].map(of),
            [
                Difficulty::VeryEasy,
                Difficulty::VeryEasy,
                Difficulty::Normal,
                Difficulty::VeryHard,
                Difficulty::Survival,
                Difficulty::Survival,
                Difficulty::Survival,
            ]
        );
        assert_eq!(Difficulty::from_setting(6, false), Difficulty::OldSurvival);
    }
}
