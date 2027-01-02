//! Whose saves there are.

use std::fmt;

/// The longest name that the game shows for a character, in bytes.
const LONGEST_NAME: usize = 25;

/// Whose save a file is.
///
/// A character gets a number with the name. The same character has other saves, with their own numbers and limits, as
/// soon as mods or the difficulty survival come or go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CharacterId {
    /// A random number. 0 only stands for a character who never got a name.
    pub number: u32,
    /// Whether the difficulty is survival.
    pub is_survival: bool,
    /// Whether the game runs with mods, or ever did with this character.
    pub is_modded: bool,
}

impl CharacterId {
    /// How many digits the number has in the name of a file.
    const DIGITS: usize = 8;

    /// An identity that nobody in `others` has, for a new game or a new name. `random` gives random numbers.
    ///
    /// The first save sets the other two fields.
    pub fn new(others: &[Character], mut random: impl FnMut() -> u32) -> Self {
        loop {
            let number = random();
            if number != 0 && others.iter().all(|other| other.id.number != number) {
                return Self { number, ..Self::default() };
            }
        }
    }

    /// Reads what [`Display`](fmt::Display) writes, whatever follows. Nothing if it is not there, or stands for nobody.
    pub fn parse(text: &str) -> Option<Self> {
        let (digits, rest) = text.split_at_checked(Self::DIGITS)?;
        // A number for Rust may begin with a sign.
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit())
            || rest.starts_with(|next: char| next.is_ascii_hexdigit())
        {
            return None;
        }
        let number = u32::from_str_radix(digits, 16).ok()?;
        let after_survival = rest.strip_prefix('S');
        let is_modded = after_survival.unwrap_or(rest).starts_with('M');
        Some(Self { number, is_survival: after_survival.is_some(), is_modded }).filter(|id| *id != Self::default())
    }
}

/// The number, and then a letter for each of the two others that is true, or a `_` if none is.
impl fmt::Display for CharacterId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let marks = match (self.is_survival, self.is_modded) {
            (false, false) => "_",
            (true, false) => "S",
            (false, true) => "M",
            (true, true) => "SM",
        };
        write!(formatter, "{:08X}{marks}", self.number)
    }
}

/// The words that tell characters with the same name apart, from the game settings of these names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameWords {
    /// `sModdedString`.
    pub modded: Vec<u8>,
    /// `sSurvivalString`.
    pub survival: Vec<u8>,
    /// `sDefaultPlayerName`: the name of who has none yet. Menus do not show such characters.
    pub nobody: Vec<u8>,
}

/// Somebody who has saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Character {
    /// Who it is.
    pub id: CharacterId,
    /// The name for menus, in the bytes that the save has.
    pub name: Vec<u8>,
}

impl Character {
    /// Somebody with a name. Nothing if it is no real one.
    ///
    /// Menus add in brackets whether there are mods and whether it is survival, and shorten the name for that.
    pub fn new(id: CharacterId, name: &[u8], words: &NameWords) -> Option<Self> {
        if name.is_empty() || name.eq_ignore_ascii_case(&words.nobody) {
            return None;
        }
        let marks: Vec<&[u8]> = [(id.is_modded, &words.modded), (id.is_survival, &words.survival)]
            .into_iter()
            .filter_map(|(is_shown, word)| is_shown.then_some(word.as_slice()))
            .collect();
        if marks.is_empty() {
            return Some(Self { id, name: name.to_owned() });
        }
        let marks = [b" [", marks.join(&b' ').as_slice(), b"]"].concat();
        let name = [shorten(name, LONGEST_NAME.saturating_sub(marks.len())), &marks].concat();
        Some(Self { id, name })
    }

    /// Whether the character stays the same one after the player typed a name. Another name begins another character.
    pub fn stays_with(&self, name: &[u8]) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

/// As much of a name as fits, without half a letter at the end.
fn shorten(name: &[u8], length: usize) -> &[u8] {
    match str::from_utf8(name) {
        Ok(name) => name[..name.floor_char_boundary(length)].as_bytes(),
        Err(_) => &name[..length.min(name.len())],
    }
}

#[cfg(test)]
mod tests {
    use super::{Character, CharacterId, NameWords};

    fn words() -> NameWords {
        let [modded, survival, nobody] = ["Modded", "Survival", "Player Name"].map(|word| word.as_bytes().to_vec());
        NameWords { modded, survival, nobody }
    }

    fn id(is_survival: bool, is_modded: bool) -> CharacterId {
        CharacterId { number: 0xab_cdef, is_survival, is_modded }
    }

    fn shown(name: &str, id: CharacterId) -> Option<String> {
        Character::new(id, name.as_bytes(), &words()).map(|character| String::from_utf8(character.name).unwrap())
    }

    #[test]
    fn an_identity_is_read_as_it_is_written() {
        let texts = ["00ABCDEF_", "00ABCDEFS", "00ABCDEFM", "00ABCDEFSM"];
        let ids = [id(false, false), id(true, false), id(false, true), id(true, true)];
        for (text, id) in texts.into_iter().zip(ids) {
            assert_eq!(id.to_string(), text);
            assert_eq!(CharacterId::parse(&format!("{text}4E6F7261_")), Some(id));
        }
        // Letters in the other order, too few digits, too many, a sign, and nobody.
        assert_eq!(CharacterId::parse("00ABCDEFMS"), Some(id(false, true)));
        for text in ["", "ABCDEF", "00ABCDEF0", "+0ABCDEF", "00000000", "Ünknown€"] {
            assert_eq!(CharacterId::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_new_character_is_like_no_other() {
        let other = Character { id: CharacterId { number: 5, is_modded: true, ..id(false, false) }, name: vec![] };
        let mut numbers = [0, 5, 7].into_iter();
        let new = CharacterId::new(&[other], || numbers.next().unwrap());
        assert_eq!(new, CharacterId { number: 7, is_survival: false, is_modded: false });
    }

    #[test]
    fn names_say_what_tells_characters_apart() {
        assert_eq!(shown("Nora", id(false, false)).as_deref(), Some("Nora"));
        assert_eq!(shown("Nora", id(true, true)).as_deref(), Some("Nora [Modded Survival]"));
        assert_eq!(shown("Bartholomew", id(true, false)).as_deref(), Some("Bartholomew [Survival]"));
        assert_eq!(shown("Bartholomew", id(true, true)).as_deref(), Some("Barthol [Modded Survival]"));
        assert_eq!(shown("player name", id(true, true)), None);
        assert_eq!(shown("", id(false, false)), None);
    }

    #[test]
    fn no_letter_is_cut_in_half() {
        // 7 bytes are left, and each letter has two.
        assert_eq!(shown("Светлана", id(true, true)).as_deref(), Some("Све [Modded Survival]"));
    }

    #[test]
    fn another_name_is_another_character() {
        let character = Character::new(id(false, false), b"Nora", &words()).unwrap();
        assert!(character.stays_with(b"NORA"));
        assert!(!character.stays_with(b"Nate"));
    }
}
