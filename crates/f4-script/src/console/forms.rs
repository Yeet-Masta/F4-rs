//! What the console has to ask about forms.

use f4_formats::plugin::Tag;
use f4_forms::FormId;

/// A form that somebody has named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// Its number.
    pub id: FormId,
    /// Its type, such as `NPC_`. For what is in the world this is `REFR`, or `ACHR` for people.
    pub kind: Tag,
}

/// Whoever knows all forms, also those that are only in the running game.
pub trait Forms {
    /// The form with this name from the editor, in any case.
    fn named(&self, name: &str) -> Option<Found>;

    /// The form with this number.
    fn numbered(&self, id: FormId) -> Option<Found>;

    /// The player in the world, if there is one yet.
    fn player(&self) -> Option<FormId>;

    /// The name of a form for messages, or nothing if it has none.
    fn name_of(&self, form: FormId) -> String;

    /// Whether a cell is inside.
    fn is_interior(&self, cell: FormId) -> bool;

    /// Whether something in the world is a marker on the map.
    fn is_map_marker(&self, reference: FormId) -> bool;

    /// Whether something in the world can have other things in it.
    fn has_container(&self, reference: FormId) -> bool;

    /// The text of a message (`MESG`), in which `%` begins a place for a number.
    fn message(&self, message: FormId) -> String;

    /// The statistic of the player with this name in any case, such as `Locks Picked`, as the game spells it.
    fn statistic(&self, name: &str) -> Option<String>;

    /// The number that conditions have for a type of objects, by what the editor calls it, such as `Weapon`.
    fn object_type(&self, name: &str) -> Option<u8>;
}
