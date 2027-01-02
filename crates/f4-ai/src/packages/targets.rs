//! Who or what a package is about.

pub mod found;

use f4_formats::Result;
use f4_forms::{
    Link,
    package::{PackageTarget, TargetChoice},
};
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::places::{
    Finder, Surroundings,
    saves::{load_link, save_link},
};

impl<W: Surroundings> Finder<'_, W> {
    /// The reference that a target stands for.
    ///
    /// Objects, kinds of them and keywords stand for none: a search has to [find](found::FoundObjects) them first.
    pub fn target(&self, target: &PackageTarget) -> Option<ReferenceKey> {
        match target.who {
            TargetChoice::Reference(reference) => self.world.reference(reference?.id),
            TargetChoice::Linked(keyword) => {
                self.world.linked(self.person, keyword.map(|keyword| Link::new(keyword.id)))
            }
            TargetChoice::Alias(alias) => self.world.alias(self.quest?, alias),
            // No alias stands for so many that a negative one would be among them.
            TargetChoice::Aliases(alias) => {
                self.world.alias_member(self.quest?, alias, u32::try_from(target.value).ok()?)
            }
            // The original gives the person for what interrupts a package as well.
            TargetChoice::Interrupt(_) | TargetChoice::Myself => Some(self.person),
            TargetChoice::Object(_) | TargetChoice::Kind(_) | TargetChoice::Keyword(_) | TargetChoice::Nobody => None,
        }
    }
}

/// Writes a target of a package.
pub fn save_target(target: &PackageTarget, writer: &mut Writer<'_>) {
    let kind: u8 = match target.who {
        TargetChoice::Reference(_) => 0,
        TargetChoice::Object(_) => 1,
        TargetChoice::Kind(_) => 2,
        TargetChoice::Linked(_) => 3,
        TargetChoice::Alias(_) => 4,
        TargetChoice::Interrupt(_) => 5,
        TargetChoice::Myself => 6,
        TargetChoice::Keyword(_) => 7,
        TargetChoice::Aliases(_) => 8,
        TargetChoice::Nobody => u8::MAX,
    };
    writer.bytes([kind]);
    writer.bytes(target.value.to_le_bytes());
    match target.who {
        TargetChoice::Reference(link)
        | TargetChoice::Object(link)
        | TargetChoice::Linked(link)
        | TargetChoice::Keyword(link) => save_link(link, writer),
        TargetChoice::Kind(number)
        | TargetChoice::Alias(number)
        | TargetChoice::Interrupt(number)
        | TargetChoice::Aliases(number) => writer.bytes(number.to_le_bytes()),
        TargetChoice::Myself | TargetChoice::Nobody => {}
    }
}

/// Reads a target of a package.
///
/// # Errors
///
/// If the data ends too early or names a form that the save does not know.
pub fn load_target(reader: &mut Reader<'_>) -> Result<PackageTarget> {
    let kind: u8 = reader.read()?;
    let value = reader.read()?;
    let who = match kind {
        0 => TargetChoice::Reference(load_link(reader)?),
        1 => TargetChoice::Object(load_link(reader)?),
        2 => TargetChoice::Kind(reader.read()?),
        3 => TargetChoice::Linked(load_link(reader)?),
        4 => TargetChoice::Alias(reader.read()?),
        5 => TargetChoice::Interrupt(reader.read()?),
        6 => TargetChoice::Myself,
        7 => TargetChoice::Keyword(load_link(reader)?),
        8 => TargetChoice::Aliases(reader.read()?),
        _ => TargetChoice::Nobody,
    };
    Ok(PackageTarget { who, value })
}
