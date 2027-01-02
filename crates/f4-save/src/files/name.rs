//! What the name of a file says about a save.
//!
//! The game makes names like `Save3_0012ABCDSM4E6F7261_Commonwealth_000102_20281023094700_12_2`. That is the
//! [kind](Kind) with its number, [whose](CharacterId) it is, the name of the character in hexadecimal digits, the place,
//! the [time played](PlayTime), when it was saved, the level, and the version of this pattern. Players can also give
//! names of their own, in the console or outside of the game.

use super::{CharacterId, Moment, PlayTime};

/// The longest name that the game gives, without the end that all files of saves have.
const LONGEST: usize = 255;

/// The version of the pattern.
const VERSION: u32 = 2;

/// Why a save was made. Each kind has names and limits of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The player asked for it in the menu, or a script did. None of these is ever replaced.
    Manual,
    /// The game made it by itself. The oldest of a few is replaced.
    Autosave,
    /// The player pressed the key for it. There is one.
    Quicksave,
    /// The player left the game. There is one.
    Exitsave,
}

impl Kind {
    /// All kinds.
    pub const ALL: [Self; 4] = [Self::Manual, Self::Autosave, Self::Quicksave, Self::Exitsave];

    /// What names of this kind begin with.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Manual => "Save",
            Self::Autosave => "Autosave",
            Self::Quicksave => "Quicksave",
            Self::Exitsave => "Exitsave",
        }
    }

    /// The kind of a save, by its name. Nothing if the player made the name up.
    pub fn of(name: &str) -> Option<Self> {
        Self::split(name).map(|(kind, _)| kind)
    }

    /// The kind, and what follows its word.
    fn split(name: &str) -> Option<(Self, &str)> {
        Self::ALL.into_iter().find_map(|kind| {
            let (word, rest) = name.split_at_checked(kind.word().len())?;
            word.eq_ignore_ascii_case(kind.word()).then_some((kind, rest))
        })
    }
}

/// The number behind the word for the [kind](Kind). 0 if there is none.
pub fn number(name: &str) -> u32 {
    let rest = Kind::split(name).map_or("", |(_, rest)| rest);
    let digits = rest.bytes().map_while(|byte| char::from(byte).to_digit(10));
    digits.fold(0, |number: u32, digit| number.saturating_mul(10).saturating_add(digit))
}

/// Whose save it is, if the name says so. Names of players can do so too.
pub fn character(name: &str) -> Option<CharacterId> {
    let (_, rest) = name.split_once(['-', '_'])?;
    CharacterId::parse(rest)
}

/// What goes into the name of a new save.
#[derive(Clone, Copy, Debug)]
pub struct NewName<'a> {
    /// Why it is made.
    pub kind: Kind,
    /// Its number among those of its kind. Quicksaves and exitsaves have 0.
    pub number: u32,
    /// Whose save it is.
    pub character: CharacterId,
    /// The name of the character.
    pub player: &'a [u8],
    /// What the editor calls the world, or indoors the cell.
    pub place: &'a [u8],
    /// How long the character was played.
    pub play_time: PlayTime,
    /// When it is made.
    pub moment: Moment,
    /// The level of the character.
    pub level: u16,
}

impl NewName<'_> {
    /// The name of the file, without the end that all saves have.
    ///
    /// What cannot be in the name of a file becomes a space, or an apostrophe if it is a quotation mark.
    pub fn file_name(&self) -> String {
        let Self { number, character, play_time, moment, level, .. } = self;
        let mut name = format!("{}{number}_{character}", self.kind.word()).into_bytes();
        name.extend(self.player.iter().flat_map(|byte| format!("{byte:02X}").into_bytes()));
        name.push(b'_');
        name.extend(self.place);
        name.extend(format!("_{}_{}_{level}_{VERSION}", play_time.digits(), moment.digits()).into_bytes());
        name.truncate(LONGEST);
        name.into_iter().map(allowed).collect()
    }
}

/// What stands for a byte in the name of a file.
fn allowed(byte: u8) -> char {
    match byte {
        b'"' => '\'',
        b',' | b'\t' | b'\\' | b'/' | b':' | b'*' | b';' | b'=' | b'<' | b'>' | b'?' | b'|' | 0x80.. => ' ',
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Kind, NewName, character, number};
    use crate::files::{CharacterId, Moment, PlayTime};

    fn new_name() -> NewName<'static> {
        NewName {
            kind: Kind::Manual,
            number: 3,
            character: CharacterId { number: 0x12_abcd, is_survival: true, is_modded: true },
            player: b"Nora",
            place: b"Commonwealth",
            play_time: PlayTime(Duration::from_secs(62 * 60)),
            moment: Moment(0),
            level: 12,
        }
    }

    #[test]
    fn a_name_follows_the_pattern() {
        let name = new_name().file_name();
        assert_eq!(name, "Save3_0012ABCDSM4E6F7261_Commonwealth_000102_16010101000000_12_2");
        assert_eq!((Kind::of(&name), number(&name)), (Some(Kind::Manual), 3));
        assert_eq!(character(&name), Some(new_name().character));
    }

    #[test]
    fn a_place_has_nothing_that_files_cannot_have() {
        let name = NewName { place: b"a\"b|c\xe9", ..new_name() }.file_name();
        assert!(name.contains("_a'b c _"), "{name}");
        assert_eq!(NewName { place: &[b'x'; 300], ..new_name() }.file_name().len(), 255);
    }

    #[test]
    fn players_make_up_names() {
        assert_eq!(Kind::of("before the boss"), None);
        assert_eq!(Kind::of("AUTOSAVE2"), Some(Kind::Autosave));
        assert_eq!(number("autosave12.old"), 12);
        assert_eq!(number("Save99999999999"), u32::MAX);
        assert_eq!(number("Save"), 0);
        assert_eq!(character("boss-00000007 or so").map(|id| id.number), Some(7));
        assert_eq!(character("boss_fight_00000007"), None);
        assert_eq!(character("boss"), None);
    }
}
