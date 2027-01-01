//! The kinds of forms that a save can have changes of.

use std::fmt;

use crate::plugin::Tag;

/// The kind of a [changed form](super::ChangedForm).
///
/// Saves have their own numbers for these, and only for kinds of forms that can change.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Kind(u8);

/// The kinds in the order of their numbers, by what their records are called.
const TAGS: [&[u8; 4]; 50] = [
    b"REFR", b"ACHR", b"PMIS", b"PGRE", b"PBEA", b"PFLA", b"CELL", b"INFO", b"QUST", b"NPC_", b"ACTI", b"TACT",
    b"ARMO", b"BOOK", b"CONT", b"DOOR", b"INGR", b"LIGH", b"MISC", b"STAT", b"MSTT", b"FURN", b"WEAP", b"AMMO",
    b"KEYM", b"ALCH", b"IDLM", b"NOTE", b"ECZN", b"CLAS", b"FACT", b"PACK", b"NAVM", b"WOOP", b"MGEF", b"SMQN",
    b"SCEN", b"LCTN", b"RELA", b"PHZD", b"PBAR", b"PCON", b"FLST", b"LVLN", b"LVLI", b"LVSP", b"PARW", b"ENCH",
    b"TERM", b"INNR",
];

impl Kind {
    /// The bits that the number has in a file. The two above them say how wide the sizes are.
    pub(super) const BITS: u8 = 0x3f;

    /// The kind with a number, if the game knows it.
    pub fn from_number(number: u8) -> Option<Self> {
        (usize::from(number) < TAGS.len()).then_some(Self(number))
    }

    /// The kind of the forms of a type of record, if a save can have changes of them.
    pub fn from_tag(tag: Tag) -> Option<Self> {
        (0..).zip(TAGS).find(|(_, known)| **known == tag.0).map(|(number, _)| Self(number))
    }

    /// The number that files have for it.
    pub const fn number(self) -> u8 {
        self.0
    }

    /// The type of record of such forms.
    pub const fn tag(self) -> Tag {
        Tag(*TAGS[self.0 as usize])
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.tag().fmt(formatter)
    }
}

impl fmt::Debug for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}
