//! What the player did so far, in numbers. The Pip-Boy shows them, and scripts and conditions ask for them.
//!
//! - [`Stat`] has all that the game itself counts.
//! - [`Event`] is what the player can do, and [`Statistics::count`] says what raises which number.
//! - Scripts can [watch](Statistics::watch) a number until it is large enough. Achievements of the game are made that
//!   way, by scripts of its quests.
//! - [`script`] has the functions for scripts.
//!
//! Besides those of [`Stat`], there can be numbers with any name: the best score of each game on a holotape.

mod event;
pub mod script;
mod stat;
mod watch;

use std::borrow::Cow;

use f4_core::{crc::crc32, name::Name};
use f4_formats::{Result, reader};
use f4_forms::Forms;
use f4_save::{Part, Reader, Saved, Writer};
use f4_script::Request;

use self::watch::Watches;
pub use self::{
    event::{Event, Labels, Victim},
    stat::{Category, Stat},
    watch::Watcher,
};

/// All statistics with their numbers.
///
/// Names of statistics are the same in upper and lower case.
#[derive(Clone, Debug, PartialEq)]
pub struct Statistics {
    /// Those of [`Stat::ALL`] in that order, and then those that were added.
    numbers: Vec<Number>,
    watches: Watches,
}

/// One statistic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Number {
    /// The name that scripts use.
    pub name: Cow<'static, str>,
    /// The group that it is in.
    pub category: Category,
    /// How much it is.
    pub value: i32,
    /// Which one it is, if the game itself has it.
    pub stat: Option<Stat>,
}

impl Number {
    /// What the Pip-Boy calls it. Without plugins, that is its name.
    pub fn title<'a>(&'a self, forms: &'a Forms) -> &'a str {
        let setting = self.stat.and_then(Stat::title_setting);
        setting.and_then(|setting| forms.settings.text(Name::new(setting))).unwrap_or(&self.name)
    }

    /// Whether the Pip-Boy has a line for it now.
    pub fn is_shown(&self) -> bool {
        let is_secret = self.value == 0 && self.stat.is_some_and(Stat::is_secret_at_first);
        Category::SHOWN.contains(&self.category) && !is_secret
    }
}

impl Default for Statistics {
    /// Those of a new game.
    fn default() -> Self {
        let number = |&stat: &Stat| Number {
            name: Cow::Borrowed(stat.name()),
            category: stat.category(),
            value: 0,
            stat: Some(stat),
        };
        Self { numbers: Stat::ALL.iter().map(number).collect(), watches: Watches::default() }
    }
}

impl Statistics {
    /// All numbers, in the order of the Pip-Boy.
    pub fn numbers(&self) -> &[Number] {
        &self.numbers
    }

    /// How much one of the game's own is.
    pub fn get(&self, stat: Stat) -> i32 {
        self.numbers[stat as usize].value
    }

    /// How much the one with this name is, if there is one.
    pub fn named(&self, name: &str) -> Option<i32> {
        Some(self.numbers[self.place(name)?].value)
    }

    /// How much the one is whose name has this checksum. Conditions ask so, with `GetPCMiscStat`.
    ///
    /// Here, upper and lower case differ.
    pub fn with_checksum(&self, checksum: u32) -> Option<i32> {
        self.numbers.iter().find(|number| crc32(0, number.name.bytes()) == checksum).map(|number| number.value)
    }

    /// Adds to one of the game's own. Scripts that watch it hear of it through `requests`.
    pub fn change(&mut self, stat: Stat, amount: i32, requests: &mut Vec<Request>) {
        self.change_at(stat as usize, amount, requests);
    }

    /// Adds to the one with this name, and says whether there is one.
    pub fn change_named(&mut self, name: &str, amount: i32, requests: &mut Vec<Request>) -> bool {
        let place = self.place(name);
        if let Some(place) = place {
            self.change_at(place, amount, requests);
        }
        place.is_some()
    }

    /// Changes one of the game's own. No script hears of it.
    ///
    /// The game keeps in [`Stat::GameDifficulty`] the level of difficulty plus 1, and 1 in [`Stat::SurvivalDenied`] if
    /// the player turned survival mode off.
    pub fn set(&mut self, stat: Stat, value: i32) {
        self.numbers[stat as usize].value = value;
    }

    /// Notes that the player heard the holotape that the game keeps an eye on. Scripts hear of it each time.
    pub fn note_future_retro_holotape(&mut self, requests: &mut Vec<Request>) {
        self.set(Stat::PlayedFutureRetroHolotape, 1);
        self.tell(Stat::PlayedFutureRetroHolotape as usize, requests);
    }

    /// The best score of a game on a holotape so far, as the game shows it.
    ///
    /// For a game without one, the original takes the last of all numbers, which is mostly 0 or the score of another
    /// game. The same is done here.
    pub fn best_score(&self, game: &str) -> i32 {
        let last = self.numbers.last().map(|number| number.value);
        self.named(game).or(last).unwrap_or(0)
    }

    /// Keeps the score of a game on a holotape if it is better than the [one before](Self::best_score).
    ///
    /// Games of mods get a number of their own. It is saved, but the original only loads what it knows already: after
    /// a new start, the score is gone unless there was one before loading. The same is done here.
    pub fn note_score(&mut self, game: &str, score: i32, requests: &mut Vec<Request>) {
        if score <= self.best_score(game) {
            return;
        }
        let place = self.place(game).unwrap_or_else(|| {
            let name = Cow::Owned(game.to_owned());
            self.numbers.push(Number { name, category: Category::Hidden, value: 0, stat: None });
            self.numbers.len() - 1
        });
        self.numbers[place].value = score;
        self.tell(place, requests);
    }

    fn place(&self, name: &str) -> Option<usize> {
        self.numbers.iter().position(|number| number.name.eq_ignore_ascii_case(name))
    }

    fn change_at(&mut self, place: usize, amount: i32, requests: &mut Vec<Request>) {
        if amount != 0 {
            let value = &mut self.numbers[place].value;
            *value = value.wrapping_add(amount);
            self.tell(place, requests);
        }
    }

    /// Tells scripts how much a number is.
    fn tell(&mut self, place: usize, requests: &mut Vec<Request>) {
        let number = &self.numbers[place];
        self.watches.tell(&number.name, number.value, requests);
    }
}

/// The numbers themselves. What scripts watch is saved with the scripts, by [`Statistics::save_watches`].
impl Saved for Statistics {
    fn parts(&self) -> &'static [Part] {
        &[Part::Statistics]
    }

    fn save(&self, _part: Part, writer: &mut Writer<'_>) {
        writer.bytes((self.numbers.len() as u32).to_le_bytes());
        for number in &self.numbers {
            let name = &number.name.as_bytes()[..number.name.len().min(usize::from(u16::MAX))];
            writer.bytes((name.len() as u16).to_le_bytes());
            writer.bytes(name);
            writer.bytes([number.category.number()]);
            writer.bytes(number.value.to_le_bytes());
        }
    }

    /// Those that are not known are left out, as in the original.
    fn load(&mut self, _part: Part, reader: &mut Reader<'_>) -> Result<()> {
        for _ in 0..reader.read::<u32>()? {
            let length = reader.read::<u16>()?;
            let name = reader::text(reader.bytes(length.into())?);
            // The groups are those of the game, whatever a save says.
            let _category: u8 = reader.read()?;
            let value = reader.read()?;
            if let Some(place) = self.place(&name) {
                self.numbers[place].value = value;
            }
        }
        Ok(())
    }

    /// The numbers that were added stay, and are 0.
    fn revert(&mut self) {
        for number in &mut self.numbers {
            number.value = 0;
        }
    }
}

#[cfg(test)]
mod tests;
