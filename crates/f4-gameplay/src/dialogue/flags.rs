//! What the flags of answers, groups and topics mean for who says what.

use f4_formats::plugin::Tag;
use f4_forms::{answer::Answer, dialogue::Topic};

/// It starts its scene when it ends, and not when it begins.
pub const STARTS_SCENE_AT_END: u16 = 0x1;
/// One of several is chosen by chance.
pub const IS_RANDOM: u16 = 0x2;
/// It is said once only.
pub const IS_SAID_ONCE: u16 = 0x4;
/// The player has to speak to somebody to hear it.
pub const NEEDS_ACTIVATION: u16 = 0x8;
/// It is a refusal, which does not count as said.
pub const IS_REFUSAL: u16 = 0x10;
/// Nothing behind it is looked at.
pub const IS_LAST_RANDOM: u16 = 0x20;
/// The scene that the speaker is in ends with it.
pub const ENDS_SCENE: u16 = 0x40;
/// A group counts as said when something in it is.
pub const IS_SAID_WITH_MEMBERS: u16 = 0x100;
/// The name of the player is said first. Groups have [`IS_SAID_WITH_MEMBERS`] in this place.
pub const BEGINS_WITH_NAME: u16 = 0x100;
/// The lips do not move.
pub const HAS_NO_LIPS: u16 = 0x800;
/// A group can repeat something before all in it is said. Answers have [`HAS_NO_LIPS`] in this place.
pub const REPEATS_FREELY: u16 = 0x800;

/// What a quest has for idle moments is also good for a hello.
pub const ADDS_IDLE_TO_HELLO: u16 = 0x4;

/// The occasion of topics for scenes. They do not care for the conditions of their quest.
pub const SCENE: Tag = Tag(*b"SCEN");

/// The flag of records for groups.
const IS_GROUP: u32 = 0x40;

/// Whether a record with these flags is a group of answers.
pub fn is_group(record_flags: u32) -> bool {
    record_flags & IS_GROUP != 0
}

/// Whether an answer can only be said again after some time.
pub fn has_reset(answer: &Answer) -> bool {
    answer.reset_time != 0 || answer.reset_global.is_some()
}

/// Whether all answers of a topic are said before one is repeated.
pub fn says_all_first(topic: &Topic) -> bool {
    topic.flags & 1 != 0
}
