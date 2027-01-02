//! Places and targets of packages.

use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, Result, fields, kinds, named},
};

fields! {
    /// An area around something that may move.
    pub struct Around {
        /// What it is around.
        pub reference: FormId,
        /// How far it goes, in game units.
        pub radius: f32,
        /// How high it is.
        pub height: f32,
        /// How far somebody may be turned away from it, in radians.
        pub angle_tolerance: f32,
        /// Whether a path to it may end elsewhere if that is better.
        pub prefers_soft_path: bool,
    }

    /// An area around a place.
    pub struct Fixed {
        /// The place.
        pub position: [f32; 3],
        /// The cell, if it is indoors.
        pub cell: FormId,
        /// The world, if it is outdoors.
        pub world: FormId,
        /// How far it goes, in game units.
        pub radius: f32,
        /// How somebody is turned there, in radians.
        pub heading: f32,
        /// Whether the heading counts.
        pub has_heading: bool,
        /// Whether a path to it may end elsewhere if that is better.
        pub prefers_soft_path: bool,
    }

    /// A whole cell.
    pub struct Room {
        /// The cell.
        pub cell: FormId,
        /// Where one gets into it.
        pub entrance: [f32; 3],
    }

    /// The inside of a trigger.
    pub struct Trigger {
        /// The trigger.
        pub reference: FormId,
        /// Whether the ground in it was looked for.
        pub was_ground_sought: bool,
    }

    /// An alias for several references.
    pub struct OneOfAliases {
        /// The alias.
        pub alias: u32,
        /// Which of its references.
        pub place: u32,
    }

    /// Something that somebody found.
    pub struct Found {
        /// Where it is, or what it is.
        pub reference: FormId,
        /// What it is, if the reference contains it.
        pub item: FormId,
        /// How many there are.
        pub count: u32,
        /// How one gets at it, by the numbers of the original.
        pub access: u32,
        /// How far away it is, in game units.
        pub distance: f32,
        /// How near one has to come.
        pub radius: f32,
    }
}

/// A place as a package names it.
#[derive(Clone, Debug, PartialEq)]
pub struct PackagePlace {
    /// How far it reaches, in game units.
    pub radius: u32,
    /// Where it is.
    pub at: PlaceChoice,
}

kinds! {
    /// Where a place of a package is. Three kinds have room for a form that they never have.
    pub enum PlaceChoice: i8 {
        /// Nowhere.
        Nowhere = -1,
        /// Near a reference.
        Reference(FormId) = 0,
        /// In a cell.
        Cell(FormId) = 1,
        /// Where the person is.
        Here(FormId) = 2,
        /// Where the person is put at the start of the game.
        Start(FormId) = 3,
        /// Near any reference to an object.
        Object(FormId) = 4,
        /// Near anything of a kind, by the numbers of the original.
        Kind(u32) = 5,
        /// Near what the person is linked to. A save does not have the keyword of the link.
        Linked = 6,
        /// At the place of the package itself.
        First = 7,
        /// Near an alias of the quest.
        Alias(u32) = 8,
        /// In an alias for a location.
        PlaceAlias(u32) = 9,
        /// Near the subject of an interruption.
        Interrupt(u32) = 10,
        /// As an input of the package says.
        Input(u8) = 11,
        /// Near the person.
        Myself = 12,
        /// In the cell where the person is put at the start of the game.
        StartCell(FormId) = 13,
        /// Near one of the references of an alias.
        Aliases(OneOfAliases) = 14,
    }
}

/// Who or what a package is about.
#[derive(Clone, Debug, PartialEq)]
pub struct PackageTarget {
    /// How many, or how far away. This depends on the package.
    pub value: i32,
    /// Who or what.
    pub who: TargetChoice,
}

kinds! {
    /// Whom or what a target of a package means.
    pub enum TargetChoice: u8 {
        /// A reference.
        Reference(FormId) = 0,
        /// Any reference to an object.
        Object(FormId) = 1,
        /// Anything of a kind, by the numbers of the original.
        Kind(u32) = 2,
        /// What the person is linked to, by the keyword of the link.
        Linked(FormId) = 3,
        /// An alias of the quest.
        Alias(u32) = 4,
        /// The subject of an interruption.
        Interrupt(u32) = 5,
        /// The person.
        Myself = 6,
        /// Any reference with a keyword.
        Keyword(FormId) = 7,
        /// An alias for several references.
        Aliases(u32) = 8,
        /// Nobody.
        Nobody = u8::MAX,
    }
}

/// Stores a number in front of a choice between its kind and its contents.
macro_rules! kind_then_number {
    ($($name:ident { $number:ident, $choice:ident: $type:ident })*) => {$(
        impl Field for $name {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                let (kind, $number) = (Field::read(reader)?, Field::read(reader)?);
                Ok(Self { $number, $choice: $type::read_contents(kind, reader)? })
            }

            fn write(&self, writer: &mut Writer<'_>) {
                self.$choice.number().write(writer);
                self.$number.write(writer);
                self.$choice.write_contents(writer);
            }
        }
    )*};
}
kind_then_number! { PackagePlace { radius, at: PlaceChoice } PackageTarget { value, who: TargetChoice } }

named! {
    /// An area as somebody uses it, once a package said where it is.
    pub enum Area {
        /// Around something that may move.
        Around(Around) = "LocRef",
        /// Around a place.
        Fixed(Fixed) = "LocPt",
        /// A whole cell.
        Room(Room) = "LocCell",
        /// The inside of a trigger.
        Trigger(Trigger) = "Prim",
    }
}
