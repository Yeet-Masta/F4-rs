//! What changed about factions, and about how people stand to each other.

use bitflags::bitflags;
use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Result, fields, read_part, write_part},
    form::{changed, is_created},
    reference::FormFlags,
};

bitflags! {
    /// What can change about a faction.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct FactionChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// Its own flags.
        const FLAGS = 1 << 1;
        /// What it thinks of others.
        const REACTIONS = 1 << 2;
        /// When its merchants got new goods. The game has no name for this bit.
        const RESTOCKED = 1 << 30;
        /// Crimes of the player against it.
        const CRIMES = 1 << 31;

        const _ = !0;
    }

    /// What can change about how two people stand to each other.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct RelationshipChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// How well they like each other.
        const LEVEL = 1 << 1;

        const _ = !0;
    }
}

changed! {
    /// What a save says about a faction. Each part is there if its bit is, see [`FactionChanges`].
    pub struct ChangedFaction if FactionChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// What it thinks of others.
        pub reactions: Vec<Reaction> => REACTIONS,
        /// Its own flags, those of its record. All of them are saved.
        pub flags: u32 => FLAGS,
        /// Crimes of the player against it.
        pub crimes: Crimes => CRIMES,
        /// The day on which its merchants last got new goods, or `FFFFFFFF`.
        pub restocked: u32 => RESTOCKED,
    }
}

fields! {
    /// What a faction thinks of another one.
    pub struct Reaction {
        /// The other one. It can be a race as well.
        pub other: FormId,
        /// How much it likes them, which is a number of older games.
        pub modifier: i32,
        /// What it does when they fight: 0 nothing, 1 it is their enemy, 2 their ally, 3 their friend.
        pub in_combat: u32,
    }

    /// Crimes of the player against a faction.
    pub struct Crimes {
        /// The bounty for violent crimes.
        pub violent: i32,
        /// The bounty for others.
        pub other: i32,
        /// When the player resisted arrest, in seconds from the moment of saving, or the lowest number.
        pub resisted_arrest: f32,
        /// When the player was marked as its enemy, or the highest number. In which unit is not known yet.
        pub enemy_time: f32,
    }

    /// The two people of a relationship that the game made.
    pub struct People {
        /// Both of them.
        pub people: [FormId; 2],
        /// The kind of family or other bond.
        pub association: FormId,
    }
}

/// What a save says about how two people stand to each other. Each part is there if its bit is, see
/// [`RelationshipChanges`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedRelationship {
    /// The flags of the form.
    pub form_flags: Option<FormFlags>,
    /// Who they are, if the game made it, so that there is no record.
    pub people: Option<People>,
    /// How well they like each other, as the record has it: the highest bit says that others do not know of it.
    pub level: Option<u32>,
}

impl ChangedRelationship {
    pub(crate) fn read(form: FormId, changes: u32, reader: &mut Reader<'_>) -> Result<Self> {
        let changes = RelationshipChanges::from_bits_retain(changes);
        Ok(Self {
            form_flags: read_part(reader, changes.contains(RelationshipChanges::FORM_FLAGS))?,
            people: read_part(reader, is_created(form))?,
            level: read_part(reader, changes.contains(RelationshipChanges::LEVEL))?,
        })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        write_part(&self.form_flags, writer);
        write_part(&self.people, writer);
        write_part(&self.level, writer);
    }
}
