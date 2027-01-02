//! The made-up world: everything in it follows from a few numbers.
//!
//! The functions that stand in for those of the game and our traits both look things up here. A key says what is asked,
//! and is the address of the game's function, or the place of a field. So both sides know the same without knowing of
//! each other.

use std::cell::Cell;

thread_local! {
    /// Another number makes another world.
    static WORLD: Cell<u32> = const { Cell::new(0) };
}

/// Goes to another world.
pub fn set_world(number: u32) {
    WORLD.set(number);
}

/// 32 bits for something about one or two things.
pub fn bits(key: usize, about: u32, other: u32) -> u32 {
    let mut mixed = WORLD.get();
    for number in [key as u32, about, other] {
        mixed = (mixed ^ number).wrapping_mul(0x9e37_79b1).rotate_left(13);
        mixed ^= mixed >> 15;
    }
    mixed.wrapping_mul(0x85eb_ca6b) ^ mixed >> 11
}

pub fn whether(key: usize, about: u32, other: u32) -> bool {
    bits(key, about, other) >> 7 & 1 != 0
}

/// A number from 0 that is less than `count`.
pub fn below(key: usize, about: u32, other: u32, count: u32) -> u32 {
    (bits(key, about, other) >> 5) % count
}

/// Any number, which is 0 from time to time.
pub fn real(key: usize, about: u32, other: u32) -> f32 {
    let bits = bits(key, about, other);
    if bits.is_multiple_of(6) { 0.0 } else { (bits >> 8) as f32 / 65536.0 - 128.0 }
}

/// How many actors there are, of whom the first is the player, and how many objects after them.
const ACTORS: u32 = 5;
const OBJECTS: u32 = 5;
/// How many forms there are of each type.
const FORMS: u32 = 3;

pub const PLAYER: u32 = 1;

/// Types of forms, by their numbers in the game. Those of which the game does not look at the type have any number.
pub mod kind {
    pub const KEYWORD: u8 = 0x4;
    pub const CLASS: u8 = 0xd;
    pub const FACTION: u8 = 0xe;
    pub const RACE: u8 = 0x11;
    pub const SPELL: u8 = 0x19;
    pub const TALKING_ACTIVATOR: u8 = 0x1c;
    pub const FURNITURE: u8 = 0x2a;
    pub const WEAPON: u8 = 0x2b;
    pub const PERSON: u8 = 0x2d;
    pub const TERMINAL: u8 = 0x37;
    pub const REGION: u8 = 0x3d;
    pub const OBJECT: u8 = 0x40;
    pub const ACTOR: u8 = 0x41;
    pub const PACKAGE: u8 = 0x52;
    pub const LIST: u8 = 0x5e;

    pub const ENCHANTMENT: u8 = 0xa0;
    pub const ACTOR_VALUE: u8 = 0xa1;
    pub const EFFECT: u8 = 0xa2;
    pub const PERK: u8 = 0xa3;
    pub const IDLE: u8 = 0xa4;
    pub const SLOT: u8 = 0xa5;
    pub const ROLE: u8 = 0xa6;
    pub const LOCATION: u8 = 0xa7;
    pub const QUEST: u8 = 0xa8;
    pub const ZONE: u8 = 0xa9;
    pub const SCENE: u8 = 0xaa;
}

/// The type of whatever has this number.
pub fn kind_of(number: u32) -> u8 {
    match number {
        1..=ACTORS => kind::ACTOR,
        0..0x100 => kind::OBJECT,
        _ => (number >> 8) as u8,
    }
}

pub fn is_actor(number: u32) -> bool {
    kind_of(number) == kind::ACTOR
}

/// All actors and objects.
pub fn references() -> impl Iterator<Item = u32> {
    1..=ACTORS + OBJECTS
}

/// The form of a type with this index, which begins with 0.
pub const fn numbered(kind: u8, index: u32) -> u32 {
    ((kind as u32) << 8) | (index + 1)
}

/// All forms of a type.
pub fn forms(kind: u8) -> impl Iterator<Item = u32> {
    (0..FORMS).map(move |index| numbered(kind, index))
}

/// A form of a type, or 0 for none.
pub fn form(key: usize, about: u32, other: u32, kind: u8) -> u32 {
    match below(key, about, other, FORMS + 1) {
        0 => 0,
        index => numbered(kind, index - 1),
    }
}

/// Somebody or something, or 0 for nobody.
pub fn reference(key: usize, about: u32, other: u32) -> u32 {
    below(key, about, other, ACTORS + OBJECTS + 1)
}

/// Somebody, or 0 for nobody.
pub fn actor(key: usize, about: u32, other: u32) -> u32 {
    below(key, about, other, ACTORS + 1)
}
