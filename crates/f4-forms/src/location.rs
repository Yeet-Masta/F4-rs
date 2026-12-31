//! Places where actors do something, as packages and factions say them.

use crate::{Any, Link, keyword::Keyword, record::Field};

/// A place, and how far around it something happens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    /// The place.
    pub place: Place,
    /// How far around it.
    pub radius: u32,
    /// Which one of a collection of references it is about.
    pub collection_index: u32,
}

/// Where something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Nowhere.
    None,
    /// At this object in the world.
    Reference(Option<Link<Any>>),
    /// Anywhere in this cell.
    Cell(Option<Link<Any>>),
    /// Where the actor is at the start.
    Current,
    /// Where the editor put the actor.
    Editor,
    /// At an object of this form.
    Object(Option<Link<Any>>),
    /// At an object of this kind.
    ObjectType(u32),
    /// At the object that the actor links to with this keyword.
    Linked(Option<Link<Keyword>>),
    /// At what an alias of the quest stands for.
    ReferenceAlias(u32),
    /// In the place that an alias of the quest stands for.
    LocationAlias(u32),
    /// Where an interruption happened.
    Interrupt(u32),
    /// At what this value of the package says.
    PackageData(u8),
    /// At the actor.
    Itself,
    /// In the cell where the editor put the actor.
    EditorCell,
    /// At something in a collection of the quest.
    Collection(u32),
}

impl Location {
    /// Reads a place from a field.
    pub fn read(field: &mut Field<'_>) -> Self {
        let [kind, _, _, _]: [u8; 4] = field.number().unwrap_or_default();
        let (number, form) = field.number_and_form();
        let mut radius = field.number().unwrap_or(0);
        let collection_index = field.number().unwrap_or(0);
        let place = match kind {
            0 => Place::Reference(form.link()),
            1 => {
                radius = 0;
                Place::Cell(form.link())
            }
            2 => Place::Current,
            3 => Place::Editor,
            4 => Place::Object(form.link()),
            5 => Place::ObjectType(number),
            6 => Place::Linked(form.link()),
            8 => Place::ReferenceAlias(number),
            9 => Place::LocationAlias(number),
            10 => Place::Interrupt(number),
            11 => Place::PackageData(number as u8),
            12 => Place::Itself,
            13 => Place::EditorCell,
            14 => Place::Collection(number),
            _ => Place::None,
        };
        Self { place, radius, collection_index }
    }
}
