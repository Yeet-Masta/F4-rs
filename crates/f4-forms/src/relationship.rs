//! What people are to each other.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Link, record::Field};

/// What two people are to each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Relationship {
    /// The two people. The association may give the first another role than the second, such as parent and child.
    pub people: [Option<Link<Any>>; 2],
    /// The kind of family or other bond.
    pub association: Option<Link<Any>>,
    /// How well they like each other. A lower number is better.
    pub level: u32,
    /// Whether others do not know about it.
    pub is_secret: bool,
}

impl Default for Relationship {
    fn default() -> Self {
        Self { people: [None; 2], association: None, level: 3, is_secret: false }
    }
}

impl FormType for Relationship {
    const TAG: Tag = Tag(*b"RELA");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DATA" {
            self.people = [field.link(), field.link()];
            let packed: u32 = field.number().unwrap_or(0);
            self.level = packed & 0x7fff_ffff;
            self.is_secret = packed >> 31 != 0;
            self.association = field.link();
        }
    }
}
