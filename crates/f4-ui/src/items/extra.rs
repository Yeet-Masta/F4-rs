//! Questions about things that plugins ask.

use super::{KnownForms, Object, Thing};

impl KnownForms {
    /// Whether something is a fusion core.
    pub fn is_battery(&self, object: Object<'_>) -> bool {
        let can_be_one = matches!(object, Object::Ammo(_) | Object::Ingestible(_) | Object::Misc(_));
        can_be_one && self.battery.is_some_and(|label| object.labels().contains(&label))
    }

    /// The stacks of fusion cores among these things.
    pub fn batteries<'a, 'b>(&self, things: &'b [Thing<'a>]) -> impl Iterator<Item = &'b Thing<'a>> {
        things.iter().filter(|thing| self.is_battery(thing.object))
    }
}
