//! The list of saves in the menu that stops the game and in the main menu.
//!
//! The movie makes an empty list and wants it [filled](SaveList::fill). The names of all saves are known at once, but what is in
//! them has to be read from each file. So every save has a line from the start, and a few of them get their texts
//! [at a time](SaveList::go_on). The [details](SaveList::show_details) with the picture come when the player has chosen a
//! save for a moment.
//!
//! Which saves there are, and what is in them, comes from whoever implements [`Host`].

use std::{sync::Arc, time::Duration};

use super::terminal::Word;
use crate::{
    menu::{Menu, Reach},
    movie::{Movie, Object, Value},
    objects,
};

/// What the list needs from the rest of the game.
pub trait Host {
    /// Whether there is any save, of whomever.
    fn has_saves(&self) -> bool;

    /// Everybody who has saves.
    fn characters(&self) -> Vec<Character>;

    /// Whose saves the list shows at first. In the main menu, and if nobody knows, that is [`CharacterKey::ALL`].
    fn played(&self) -> CharacterKey;

    /// The saves of a character, the newest first.
    fn saves_of(&mut self, character: CharacterKey) -> Vec<Save>;

    /// What is in a save.
    fn read(&mut self, save: &Save) -> Contents;

    /// Puts the picture of a save where the movie finds it, by the name in the setting `sSaveGameScreenshotName`. Without a
    /// save, there is none any more.
    fn show_picture(&mut self, save: Option<&Save>);

    /// Deletes the file of a save.
    fn delete(&mut self, save: &Save);

    /// The text of a game setting.
    fn word(&self, word: Word) -> Arc<str>;

    /// The setting for how fast the list is filled and how soon the picture comes.
    fn pace(&self) -> Pace;
}

f4_core::settings::settings! {
    /// How fast the list is filled, and how soon the picture comes. All of these are in thousandths of a second.
    pub struct Pace {
        /// The time between two groups of saves that get their texts.
        between: u32 = Ini("uUISaveBatchLoadInterval:Menu", 125),
        /// How long a save has to be chosen before its picture comes, if the file was not read yet.
        slow_picture: u32 = Ini("uScreenshotSlowDelayTimer:General", 5000),
        /// The same if it was.
        fast_picture: u32 = Ini("uScreenshotFastDelayTimer:General", 200),
    }
}

/// Who is played. The number means something only to the [`Host`], and movies pass it on.
///
/// It is at most 2^53, as movies keep it as a number with a fraction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CharacterKey(pub u64);

impl CharacterKey {
    /// Everybody.
    pub const ALL: Self = Self(0);

    fn read(value: &Value) -> Self {
        match *value {
            Value::Number(number) => Self(number as u64),
            _ => Self(value.unsigned().into()),
        }
    }

    pub(super) fn to_value(self) -> Value {
        (self.0 as f64).into()
    }
}

/// Somebody who has saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Character {
    /// Who it is.
    pub key: CharacterKey,
    /// The name, with what the game adds for mods and survival.
    pub name: Arc<str>,
}

/// A save, as far as the name of its file tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    /// The name of the file.
    pub file: Arc<str>,
    /// Whose it is.
    pub character: CharacterKey,
    /// What it was made for.
    pub kind: Kind,
    /// Whether the game ran with mods.
    pub is_modded: bool,
}

/// What a save was made for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// By the player in the menu, or by the game itself. The list shows the place.
    #[default]
    Usual,
    /// By the key for it.
    Quick,
    /// When the player left the game.
    Exit,
}

/// What is in a save, as the beginning of its file says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// Where the player was, or an empty text if that is not known.
    pub place: Arc<str>,
    /// For how long this character was played, as the file has it: days, hours and minutes, each with one short word and one
    /// whole word. Old files have six digits.
    pub play_time: Arc<str>,
    /// The name of the player.
    pub name: Arc<str>,
    /// Their level.
    pub level: u32,
    /// The experience since they reached it.
    pub experience: f32,
    /// How much experience they need for the next one.
    pub needed_experience: f32,
    /// Why the game cannot load it, if it cannot.
    pub problem: Option<Problem>,
}

/// Why a save cannot be loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The file is broken.
    Corrupt,
    /// It is from a version of the game that is too old.
    Obsolete,
}

mod words {
    use super::Word;

    macro_rules! words {
        ($($name:ident = $setting:literal, $default:literal;)*) => {
            $(pub const $name: Word = Word { setting: $setting, default: $default };)*
        };
    }
    words! {
        QUICK = "sMenuDisplayQuicksaveName", "Quicksave";
        EXIT = "sMenuDisplayExitsaveName", "Exitsave";
        UNKNOWN_PLACE = "sMenuDisplayUnknownLocationString", "Unknown Location";
        // The names of these settings are spelled like this.
        SHORT_DAY = "sMenuDispalyDayAbbreviation", "d";
        SHORT_HOUR = "sMenuDispalyHourAbbreviation", "h";
        SHORT_MINUTE = "sMenuDispalyMinuteAbbreviation", "m";
        DAYS = "sMenuDispalyDays", " days";
        HOURS = "sMenuDispalyHours", " hours";
        MINUTES = "sMenuDispalyMinutes", " minutes";
    }
}

/// The list of saves, as the game has it.
#[derive(Clone, Debug, Default)]
pub struct SaveList {
    /// The panel with the list in the movie, which hears how far the game is.
    panel: Option<Object>,
    /// The list in the movie.
    list: Option<Object>,
    /// How many saves get their texts at a time.
    at_once: u8,
    character: CharacterKey,
    /// The saves of this character, the newest first. Nothing if nobody has looked them up yet.
    saves: Option<Vec<Save>>,
    /// Whether the movie's list has a line for each save.
    has_lines: bool,
    /// Whether some lines have no texts yet.
    is_filling: bool,
    /// The save whose line gets its texts next.
    next: usize,
    /// When the last ones got theirs, since the menu is open.
    filled_at: Option<Duration>,
}

impl SaveList {
    /// The list for a menu that opens.
    pub fn new(host: &impl Host) -> Self {
        Self { character: host.played(), ..Self::default() }
    }

    /// The saves that the list shows, the newest first. They are looked up if nobody did so since the list was forgotten.
    fn saves(&mut self, host: &mut impl Host) -> &mut Vec<Save> {
        self.saves.get_or_insert_with(|| host.saves_of(self.character))
    }

    /// Asks which saves there are, if that is not known.
    pub fn read_again(&mut self, host: &mut impl Host) {
        self.saves(host);
    }

    /// Whose save is the newest one in the list.
    pub fn continued(&self) -> CharacterKey {
        self.find(0).map_or(CharacterKey::ALL, |save| save.character)
    }

    /// Shows the saves of somebody else from now on.
    pub fn show_character(&mut self, character: &Value, host: &mut impl Host) {
        self.forget();
        self.character = CharacterKey::read(character);
        self.saves(host);
    }

    /// Forgets which saves there are, and begins anew.
    pub fn forget(&mut self) {
        *self = Self {
            panel: self.panel.take(),
            at_once: self.at_once,
            character: self.character,
            has_lines: self.has_lines,
            ..Self::default()
        };
    }

    /// Whether there is a save at a place in the list, and can be loaded.
    pub fn is_intact(&self, index: i32, host: &mut impl Host) -> bool {
        self.find(index).is_some_and(|save| host.read(save).problem != Some(Problem::Corrupt))
    }

    /// The save at a place in the list.
    pub fn find(&self, index: i32) -> Option<&Save> {
        self.saves.as_ref()?.get(usize::try_from(index).ok()?)
    }

    /// The newest save, which the player goes on with.
    pub fn newest(&mut self, host: &mut impl Host) -> Option<&Save> {
        self.saves(host).first()
    }

    /// Deletes a save.
    pub fn delete(&mut self, index: i32, host: &mut impl Host) {
        if let Some(save) = self.find(index) {
            host.delete(save);
        }
        if let (Some(saves), Ok(index)) = (&mut self.saves, usize::try_from(index))
            && index < saves.len()
        {
            saves.remove(index);
            if self.is_filling {
                // The movie takes the line away as well.
                self.next = self.next.saturating_sub(1);
            }
        }
    }

    /// Lists everybody who has saves, after an entry for all of them.
    pub fn show_characters(list: &Object, host: &impl Host, movie: &mut dyn Movie) {
        objects::clear(movie, list);
        let all = Character { key: CharacterKey::ALL, name: "$Show All Saves".into() };
        let named = host.characters().into_iter().filter(|character| !character.name.is_empty());
        for character in [all].into_iter().chain(named) {
            let line = movie.create_object(None);
            if let Value::Object(line) = &line {
                movie.set_member(line, "text", character.name.into());
                movie.set_member(line, "id", character.key.to_value());
            }
            objects::push(movie, list, line);
        }
    }

    /// Writes what is known of a save into a line: where the player was, and for how long it was played.
    fn show_outline(save: &Save, contents: &Contents, line: &Object, host: &impl Host, movie: &mut dyn Movie) {
        const MODDED: &str = "[M] ";

        let place = match save.kind {
            Kind::Quick => host.word(words::QUICK),
            Kind::Exit => host.word(words::EXIT),
            Kind::Usual if contents.place.is_empty() => host.word(words::UNKNOWN_PLACE),
            Kind::Usual => Arc::clone(&contents.place),
        };
        let mark = if save.is_modded { MODDED } else { "" };
        movie.set_member(line, "text", (&*format!("{mark}{place}")).into());
        // There is no service that has saves which are not on the disk.
        movie.set_member(line, "loaded", true.into());
        movie.set_member(line, "playTime", play_time(&contents.play_time, |word| host.word(word)).into());
    }

    /// Writes all about a save into its line, and puts its picture where the movie finds it. Says whether there is such a
    /// save.
    fn show_save(&self, index: i32, line: &Object, host: &mut impl Host, movie: &mut dyn Movie) -> bool {
        let Some(save) = self.find(index) else { return false };
        host.show_picture(Some(save));
        let contents = host.read(save);
        movie.set_member(line, "corrupt", (contents.problem == Some(Problem::Corrupt)).into());
        movie.set_member(line, "obsolete", (contents.problem == Some(Problem::Obsolete)).into());
        movie.set_member(line, "name", Arc::clone(&contents.name).into());
        movie.set_member(line, "level", contents.level.into());
        movie.set_member(line, "progress", (contents.experience / contents.needed_experience).into());
        Self::show_outline(save, &contents, line, host, movie);
        true
    }
}

/// What a menu with this list does with it. The movie calls the menu while it is told something, so that the menu has to come
/// along.
pub(super) trait HasSaves<E: Host>: Menu<E> + Sized {
    /// The list.
    fn saves(&mut self) -> &mut SaveList;

    /// Tells the panel something.
    fn tell_panel(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        if let Some(panel) = self.saves().panel.clone() {
            reach.invoke(self, &panel, function, arguments);
        }
    }

    /// Takes the panel, which the movie gives when it is ready.
    fn take_panel(&mut self, panel: &Value, reach: &mut Reach<'_, E>) {
        self.saves().panel = panel.object().cloned();
        let pace = reach.engine.pace();
        let delays = [pace.slow_picture.into(), pace.fast_picture.into()];
        self.tell_panel("ConfigureScreenshotDelayTimer", &delays, reach);
    }

    /// Fills a list of the movie with saves, so many of them at a time. With `continues`, they are only those of the
    /// character who was played last, if the saves are known already.
    fn fill(&mut self, list: &Value, at_once: &Value, continues: bool, reach: &mut Reach<'_, E>) {
        let Some(list) = list.object() else { return };
        let saves = self.saves();
        saves.list = Some(list.clone());
        saves.at_once = at_once.unsigned() as u8;
        if reach.movie.member(list, "length").unsigned() == 0 {
            saves.has_lines = false;
        }
        if saves.has_lines || saves.at_once == 0 {
            self.tell_panel("onSaveLoadBatchComplete", &[true.into()], reach);
            return;
        }
        let character = saves.continued();
        if continues && character != CharacterKey::ALL {
            saves.saves = None;
            saves.character = character;
        }
        let count = saves.saves(reach.engine).len();
        objects::clear(reach.movie, list);
        for _ in 0..count {
            let line = reach.movie.create_object(None);
            objects::push(reach.movie, list, line);
        }
        saves.has_lines = true;
        saves.is_filling = true;
    }

    /// Gives the next lines their texts, if it is time for that. `now` is since the menu is open.
    fn go_on(&mut self, now: Duration, reach: &mut Reach<'_, E>) {
        let between = Duration::from_millis(reach.engine.pace().between.into());
        let saves = self.saves();
        if !saves.is_filling || saves.filled_at.is_some_and(|before| now.saturating_sub(before) <= between) {
            return;
        }
        let count = saves.saves.as_ref().map_or(0, Vec::len);
        // When the player saves, the movie puts a line for a new save in front of the others, after the first lines have
        // their texts.
        let lines = saves.list.as_ref().map_or(0, |list| reach.movie.member(list, "length").unsigned());
        let lines_before = (lines as usize).saturating_sub(count);
        let end = count.min(saves.next + usize::from(saves.at_once));
        for index in saves.next..end {
            let line = (index + lines_before).to_string();
            let line = saves.list.as_ref().map(|list| reach.movie.member(list, &line));
            if let (Some(Value::Object(line)), Some(save)) = (line, saves.find(index as i32)) {
                let contents = reach.engine.read(save);
                SaveList::show_outline(save, &contents, &line, reach.engine, reach.movie);
            }
        }
        saves.next = saves.next.max(end);
        saves.is_filling = saves.next != count;
        let is_first = count == 0 || saves.filled_at.is_none();
        saves.filled_at = Some(now);
        self.tell_panel("onSaveLoadBatchComplete", &[is_first.into()], reach);
    }

    /// Shows all about a save in its line, with its picture.
    fn show_details(&mut self, index: &Value, line: &Value, reach: &mut Reach<'_, E>) {
        let Some(line) = line.object() else { return };
        if self.saves().show_save(index.integer(), line, reach.engine, reach.movie) {
            self.tell_panel("ShowScreenshot", &[], reach);
        }
    }
}

/// The time that a character was played, as the movie shows it.
fn play_time(written: &str, word: impl Fn(Word) -> Arc<str>) -> Arc<str> {
    if written.is_empty() || written.contains('.') {
        return written.into();
    }
    let (pairs, []) = written.as_bytes().as_chunks::<2>() else { return "-d -h -m".into() };
    let &[days, hours, minutes] = pairs else { return "-d -h -m".into() };
    let parts = [
        (days, words::SHORT_DAY),
        (hours, words::SHORT_HOUR),
        (minutes, words::SHORT_MINUTE),
        (days, words::DAYS),
        (hours, words::HOURS),
        (minutes, words::MINUTES),
    ];
    let parts = parts.map(|(digits, unit)| format!("{}{}", number(digits), word(unit)));
    parts.join(".").into()
}

/// The number that a text begins with, or 0.
fn number(digits: [u8; 2]) -> u32 {
    let digits = digits.into_iter().take_while(u8::is_ascii_digit);
    digits.fold(0, |number, digit| number * 10 + u32::from(digit - b'0'))
}

#[cfg(test)]
mod tests {
    use super::play_time;

    #[test]
    fn old_files_have_digits_for_the_time() {
        let shown = |written| play_time(written, |word| word.default.into());
        assert_eq!(&*shown("011405"), "1d.14h.5m.1 days.14 hours.5 minutes");
        assert_eq!(&*shown("0d.2h.15m.0 days.2 hours.15 minutes"), "0d.2h.15m.0 days.2 hours.15 minutes");
        assert_eq!(&*shown(""), "");
        assert_eq!(&*shown("12"), "-d -h -m");
        assert_eq!(&*shown("1x3 zz"), "1d.3h.0m.1 days.3 hours.0 minutes");
    }
}
