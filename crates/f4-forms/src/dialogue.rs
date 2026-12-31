//! What people say.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Link, record::Field};

/// A part of a conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct DialogueBranch {
    /// The quest that it belongs to.
    pub quest: Option<Link<Any>>,
    /// What is said first.
    pub first_topic: Option<Link<Any>>,
    /// Bits that say how it begins.
    pub flags: u32,
    /// A number for its kind.
    pub kind: u32,
}

impl Default for DialogueBranch {
    fn default() -> Self {
        Self { quest: None, first_topic: None, flags: 1, kind: 0 }
    }
}

impl FormType for DialogueBranch {
    const TAG: Tag = Tag(*b"DLBR");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"QNAM" => self.quest = field.link(),
            b"SNAM" => self.first_topic = field.link(),
            b"DNAM" => field.set(&mut self.flags),
            b"TNAM" => self.kind = field.number().unwrap_or(0),
            _ => {}
        }
    }
}
