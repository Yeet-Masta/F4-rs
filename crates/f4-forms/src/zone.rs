//! Areas with enemies.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link, faction::Faction, person::Person, record::Field, world_location::WorldLocation,
};

/// Areas whose enemies fit the level of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EncounterZone {
    /// Whose place it is: a person or a faction.
    pub owner: Option<Link<Any>>,
    /// The location.
    pub location: Option<Link<Any>>,
    /// The rank in the faction that is needed to belong there.
    pub owner_rank: i8,
    /// The least level of the enemies.
    pub least_level: u8,
    /// Bits that say how it works. What they mean is not known yet.
    pub flags: u8,
    /// The highest level of the enemies. 0 if there is none.
    pub highest_level: u8,
}

impl FormType for EncounterZone {
    const TAG: Tag = Tag(*b"ECZN");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DATA" {
            self.owner = field.link();
            self.location = field.link();
            field.set(&mut self.owner_rank);
            field.set(&mut self.least_level);
            field.set(&mut self.flags);
            field.set(&mut self.highest_level);
            // Older versions had something else there.
            if field.version < 39 {
                self.highest_level = 0;
            }
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.only(&mut self.owner, &[Person::TAG, Faction::TAG]);
        forms.only(&mut self.location, &[WorldLocation::TAG]);
    }
}
