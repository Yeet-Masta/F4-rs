//! More types of forms for the made-up world, and what both sides call them.

use f4_formats::plugin::Tag;

pub use crate::conditions_people::facts::kind::*;
use crate::conditions_people::facts::{self, below, form};

use super::keys as key;

pub const GLOBAL: u8 = 0xb;
pub const DAMAGE: u8 = 0xc;
pub const ARMOR: u8 = 0x1d;
pub const BOOK: u8 = 0x1e;
pub const CONTAINER: u8 = 0x1f;
pub const DOOR: u8 = 0x20;
pub const KEY: u8 = 0x2f;
pub const NOTE: u8 = 0x32;
pub const PROJECTILE: u8 = 0x33;
pub const WEATHER: u8 = 0x39;
pub const WORLDSPACE: u8 = 0x4a;
pub const VOICE: u8 = 0x65;
pub const CELL: u8 = 0xb0;
pub const ASSOCIATION: u8 = 0xb1;
pub const COMPONENT: u8 = 0xb2;

/// All types that only this test has.
pub const OWN: [u8; 15] = [
    GLOBAL,
    DAMAGE,
    ARMOR,
    BOOK,
    CONTAINER,
    DOOR,
    KEY,
    NOTE,
    PROJECTILE,
    WEATHER,
    WORLDSPACE,
    VOICE,
    CELL,
    ASSOCIATION,
    COMPONENT,
];

/// What something in the world can be one of, apart from people.
pub const OBJECTS: [u8; 11] =
    [WEAPON, FURNITURE, TERMINAL, DOOR, DOOR, BOOK, NOTE, CONTAINER, SPELL, TALKING_ACTIVATOR, ARMOR];

/// What lists of forms have in them.
const LISTED: [u8; 13] =
    [WEAPON, TERMINAL, DOOR, BOOK, ARMOR, KEYWORD, LOCATION, WEATHER, WORLDSPACE, VOICE, PERSON, SPELL, NOTE];

/// The number that the game has for a type, where the made-up world has another one.
pub fn number(kind: u8) -> u8 {
    match kind {
        CELL => 0x3f,
        QUEST => 0x50,
        LOCATION => 0x6b,
        SCENE => 0x7e,
        _ => kind,
    }
}

/// The type of a form in files, if it matters.
pub fn tag(form: u32) -> Option<Tag> {
    Some(Tag(*match facts::kind_of(form) {
        KEYWORD => b"KYWD",
        GLOBAL => b"GLOB",
        DAMAGE => b"DMGT",
        SPELL => b"SPEL",
        TALKING_ACTIVATOR => b"TACT",
        ARMOR => b"ARMO",
        BOOK => b"BOOK",
        CONTAINER => b"CONT",
        DOOR => b"DOOR",
        FURNITURE => b"FURN",
        WEAPON => b"WEAP",
        PERSON => b"NPC_",
        NOTE => b"NOTE",
        TERMINAL => b"TERM",
        WEATHER => b"WTHR",
        WORLDSPACE => b"WRLD",
        LIST => b"FLST",
        VOICE => b"VTYP",
        LOCATION => b"LCTN",
        ACTOR => b"ACHR",
        OBJECT => b"REFR",
        _ => return None,
    }))
}

/// Whether something in the world can be one of this, which the game wants to know of a form.
pub fn is_object(form: u32) -> bool {
    form == CAPS || OBJECTS.contains(&facts::kind_of(form)) || facts::kind_of(form) == PERSON
}

/// What something is one of.
pub fn base_of(number: u32) -> u32 {
    if facts::is_actor(number) {
        return crate::conditions_people::stage::base_of(number);
    }
    let kind = OBJECTS[below(key::KIND, number, 0, OBJECTS.len() as u32) as usize];
    facts::numbered(kind, below(key::KIND, number, 1, 3))
}

/// What is in a list of forms: some references, and forms of many types.
pub fn listed(list: u32) -> Vec<u32> {
    (0..below(key::LISTED, list, 0, 16))
        .map(|index| {
            let which = below(key::LISTED, list, index + 1, LISTED.len() as u32 + 2) as usize;
            let number = below(key::LISTED, list, index + 50, 9);
            LISTED.get(which).map_or(number + 1, |&kind| facts::numbered(kind, number % 3))
        })
        .collect()
}

/// The money of the game.
pub const CAPS: u32 = 0xf;

/// What something has in it, and how many of each, as the base says it.
pub fn contents(holder: u32) -> Vec<(u32, u32)> {
    (1..=below(key::CONTENTS, holder, 0, 7))
        .map(|index| {
            let kind = OBJECTS[below(key::CONTENTS, holder, index, OBJECTS.len() as u32) as usize];
            let item = match below(key::CONTENTS, holder, index + 20, 4) {
                3 => CAPS,
                number => facts::numbered(kind, number),
            };
            (item, below(key::CONTENTS, holder, index + 40, 5))
        })
        .collect()
}

/// Whether anybody has looked what somebody has. Then it is known by itself, and not only from the base.
pub fn has_inventory(holder: u32) -> bool {
    below(key::CONTENTS, holder, 99, 3) != 0
}

/// Whether the item with this index is worn.
pub fn is_worn(holder: u32, index: usize) -> bool {
    below(key::IS_WORN, holder, index as u32, 2) == 0
}

/// The cell that something is in.
pub fn cell(number: u32) -> u32 {
    form(key::CELL, number, 0, CELL)
}

/// The damage types that an entry of a perk is about. Other forms can be among them.
pub fn damage_types() -> Vec<u32> {
    let mut all = Vec::new();
    for index in 1..=below(key::DAMAGE_TYPES, 0, 0, 6) {
        let kind = [DAMAGE, DAMAGE, KEYWORD][below(key::DAMAGE_TYPES, index, 0, 3) as usize];
        let found = facts::numbered(kind, below(key::DAMAGE_TYPES, index, 1, 3));
        if !all.contains(&found) {
            all.push(found);
        }
    }
    all
}
