//! Levels, and the points for perks that come with them.

use f4_core::formulas::{difficulty::Difficulty, experience::Levels};
use f4_forms::{Link, perk::Perk};

use super::BookRead;

/// How far the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// The player's level.
    pub level: u16,
    /// Points for perks that are not used yet.
    pub perk_points: u8,
}

/// Something about the player's progress that others want to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// The player has more experience, which the screen shows.
    Experience {
        /// The level before.
        level: u16,
        /// The experience before.
        before: f32,
        /// What was added.
        added: f32,
        /// Whether it is shown together with a message that follows, such as that a quest is done.
        waits_for_message: bool,
    },
    /// The player reached this level. Quests can start with it, statistics count it, and it has a sound. If there are
    /// several at once, each of them is told.
    Level(u16),
    /// All new levels are reached. Health, action points and stamina become full, and people and items whose level
    /// follows the player's are worked out again.
    LevelsDone,
    /// There are now this many points for perks.
    PerkPoints(u8),
    /// The player got this rank of a perk.
    Perk(Link<Perk>, u8),
    /// The player read a book.
    Book(BookRead),
    /// The player found a bobblehead, which statistics count. What it gives comes from its script.
    Bobblehead,
    /// The difficulty changed.
    Difficulty {
        /// What it was.
        from: Difficulty,
        /// What it is now.
        to: Difficulty,
    },
}

/// A change of the player's experience.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExperienceChange {
    /// What it was.
    pub before: f32,
    /// What was added.
    pub added: f32,
    /// What it is now.
    pub now: f32,
    /// Whether it is shown together with a message that follows.
    pub waits_for_message: bool,
}

/// How much of a level is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelSpan {
    /// Experience since the level began. It is below 0 if the level does not fit the experience.
    pub gained: f32,
    /// Experience from the start of the level to the next.
    pub needed: f32,
}

/// What has to be added to the experience for a level that somebody asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CorrectedExperience {
    /// What is missing for the level that the player has, as [`Progress::missing_experience`] says.
    pub repair: Option<f32>,
    /// What is missing for the level that was asked for. The original works it out before the repair, so both together
    /// can be too much.
    pub award: Option<f32>,
}

impl Default for Progress {
    fn default() -> Self {
        Self { level: 1, perk_points: 0 }
    }
}

impl Progress {
    /// Lets the player rise as far as the experience allows. Each level brings a point for perks.
    ///
    /// More than 255 points do not fit: after them it begins at 0 again, as in the original.
    pub fn experience_changed(&mut self, change: ExperienceChange, levels: &Levels, news: &mut Vec<News>) {
        let ExperienceChange { before, added, now, waits_for_message } = change;
        let old_level = self.level;
        news.push(News::Experience { level: old_level, before, added, waits_for_message });
        if self.rise(now, levels, news) {
            self.set_perk_points(self.perk_points.wrapping_add((self.level - old_level) as u8), news);
        }
    }

    /// Raises the level as far as `experience` allows. Says whether it did.
    ///
    /// The original never ends if settings make levels cost nothing. Here the highest level is the last.
    fn rise(&mut self, experience: f32, levels: &Levels, news: &mut Vec<News>) -> bool {
        let old_level = self.level;
        while self.level < u16::MAX && experience >= levels.points(u32::from(self.level) + 1) {
            self.level += 1;
            news.push(News::Level(self.level));
        }
        let has_risen = self.level > old_level;
        if has_risen {
            news.push(News::LevelsDone);
        }
        has_risen
    }

    /// Changes how many points for perks there are.
    pub fn set_perk_points(&mut self, points: u8, news: &mut Vec<News>) {
        self.perk_points = points;
        news.push(News::PerkPoints(points));
    }

    /// Gives points for perks, up to 255, as scripts can. Less than one does nothing.
    pub fn add_perk_points(&mut self, points: i32, news: &mut Vec<News>) {
        if self.perk_points == u8::MAX || points <= 0 {
            return;
        }
        let points = i32::from(self.perk_points).saturating_add(points);
        self.set_perk_points(u8::try_from(points).unwrap_or(u8::MAX), news);
    }

    /// How much of the level is done with this experience.
    pub fn span(&self, experience: f32, levels: &Levels) -> LevelSpan {
        let level = u32::from(self.level);
        let start = levels.points(level);
        LevelSpan { gained: experience - start, needed: levels.points(level + 1) - start }
    }

    /// What is missing in `experience` for the level that the player has, as after loading a broken save.
    ///
    /// If the experience is enough for the next level, it is 1, as any change lets the player rise.
    pub fn missing_experience(&self, experience: f32, levels: &Levels) -> Option<f32> {
        let level = u32::from(self.level);
        let start = levels.points(level);
        if experience < start {
            Some(start - experience + 1.0)
        } else if experience >= levels.points(level + 1) {
            Some(1.0)
        } else {
            None
        }
    }

    /// What to add to `experience` so that the player reaches `level`, for the console. Levels never become lower.
    pub fn experience_for(&self, level: u32, experience: f32, levels: &Levels) -> CorrectedExperience {
        CorrectedExperience {
            repair: self.missing_experience(experience, levels),
            award: (level > u32::from(self.level)).then(|| levels.points(level) - experience + 1.0),
        }
    }
}

impl LevelSpan {
    /// The part of the level that is done, from 0 to 1. It is 0 if the level takes nothing.
    pub fn share(&self) -> f32 {
        let share = self.gained / self.needed;
        if self.needed <= 0.0 || share.is_nan() { 0.0 } else { share.clamp(0.0, 1.0) }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::experience::Levels;

    use super::{CorrectedExperience, ExperienceChange, LevelSpan, News, Progress};

    /// Level 2 takes 200 points, level 3 takes 475, and level 4 takes 825.
    const LEVELS: Levels = Levels { first: 200, growth: 75 };

    fn gain(progress: &mut Progress, before: f32, added: f32, levels: &Levels) -> Vec<News> {
        let mut news = Vec::new();
        let change = ExperienceChange { before, added, now: before + added, waits_for_message: false };
        progress.experience_changed(change, levels, &mut news);
        news
    }

    #[test]
    fn several_levels_at_once_are_told_one_by_one() {
        let mut progress = Progress { level: 1, perk_points: 2 };
        let shown = News::Experience { level: 1, before: 150.0, added: 325.0, waits_for_message: false };
        let expected = vec![shown, News::Level(2), News::Level(3), News::LevelsDone, News::PerkPoints(4)];
        assert_eq!(gain(&mut progress, 150.0, 325.0, &LEVELS), expected);
        assert_eq!(progress, Progress { level: 3, perk_points: 4 });
    }

    #[test]
    fn a_little_experience_changes_no_level() {
        let mut progress = Progress::default();
        assert_eq!(gain(&mut progress, 0.0, 199.0, &LEVELS).len(), 1);
        assert_eq!(progress, Progress::default());
    }

    #[test]
    fn levels_that_cost_nothing_end_at_the_highest() {
        let mut progress = Progress { level: 65_530, perk_points: 0 };
        gain(&mut progress, 0.0, 1.0, &Levels { first: 0, growth: 0 });
        assert_eq!(progress, Progress { level: 65_535, perk_points: 5 });
    }

    #[test]
    fn scripts_cannot_give_more_points_than_fit() {
        let give = |had, points| {
            let (mut progress, mut news) = (Progress { level: 1, perk_points: had }, Vec::new());
            progress.add_perk_points(points, &mut news);
            (progress.perk_points, news.len())
        };
        assert_eq!(give(250, 5), (255, 1));
        assert_eq!(give(250, i32::MAX), (255, 1));
        assert_eq!(give(255, 1), (255, 0));
        assert_eq!(give(3, -1), (3, 0));
    }

    #[test]
    fn a_level_is_done_in_parts() {
        let span = Progress { level: 2, perk_points: 0 }.span(255.0, &LEVELS);
        assert_eq!(span, LevelSpan { gained: 55.0, needed: 275.0 });
        assert_eq!(span.share(), 0.2);
        assert_eq!(LevelSpan { gained: -5.0, needed: 10.0 }.share(), 0.0);
        assert_eq!(LevelSpan { gained: 5.0, needed: 0.0 }.share(), 0.0);
    }

    #[test]
    fn the_console_raises_levels_but_never_lowers_them() {
        let progress = Progress { level: 2, perk_points: 0 };
        let correct = |level, experience| {
            let CorrectedExperience { repair, award } = progress.experience_for(level, experience, &LEVELS);
            (repair, award)
        };
        assert_eq!(correct(4, 300.0), (None, Some(526.0)));
        assert_eq!(correct(1, 300.0), (None, None));
        assert_eq!(correct(2, 50.0), (Some(151.0), None));
        assert_eq!(correct(2, 500.0), (Some(1.0), None));
    }
}
