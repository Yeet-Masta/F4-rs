//! Things of a fight that several others hold on to.

use super::{
    aim::{Aim, View},
    area::{Area, PlaceKeeper},
    search::{
        CoverLocation, CoverSearch, CoverSearchResult, SearchArea, SearchPattern, Stand, StandSearch, StandSearchResult,
    },
    selector::Selector,
    weapons::Item,
};
use crate::{
    Reader, Writer,
    fields::{Field, Kinds, Result},
};

/// Something of a fight that others can hold on to as well.
///
/// A save has all of it where it comes first, and later only its number. The original takes its address for that, so
/// the lowest bit of a number is always free. In a save it says that the whole thing follows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Held<T> {
    /// Nothing.
    #[default]
    Nothing,
    /// It is here, with its number.
    Here(u64, Box<T>),
    /// It was written before, with this number.
    Before(u64),
}

/// Stands beside the number of a thing that follows as a whole.
const IS_HERE: u64 = 1;

impl<T: Field> Field for Held<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(match reader.read()? {
            0 => Self::Nothing,
            number if number & IS_HERE != 0 => Self::Here(number & !IS_HERE, Field::read(reader)?),
            number => Self::Before(number),
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Nothing => 0u64.write(writer),
            Self::Here(number, thing) => {
                (number | IS_HERE).write(writer);
                thing.write(writer);
            }
            Self::Before(number) => number.write(writer),
        }
    }
}

/// What the original keeps in order to look for errors. Saves have a place for it, but never anything in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoDebugData;

impl Field for NoDebugData {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.read::<u64>()? {
            0 => Ok(Self),
            number => Err(reader.invalid(format!("something for errors with the number {number}")).into()),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        0u64.write(writer);
    }
}

/// Declares an enum for things whose kinds are declared elsewhere.
macro_rules! any_of {
    ($(#[$about:meta])* pub enum $name:ident { $($(#[$kind_about:meta])* $kind:ident,)* }) => {
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub enum $name { $($(#[$kind_about])* $kind($kind),)* }

        impl Field for $name {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                let number: u32 = reader.clone().read()?;
                $(if $kind::has(number) {
                    return Ok(Self::$kind(Field::read(reader)?));
                })*
                Err(reader.invalid(format!("{} of the unknown kind {number:#x}", stringify!($name))).into())
            }

            fn write(&self, writer: &mut Writer<'_>) {
                match self { $(Self::$kind(thing) => thing.write(writer),)* }
            }
        }
    };
}

any_of! {
    /// Something that lasts as long as its fighter.
    pub enum Kept {
        /// Says where they aim.
        Aim,
        /// Says where they look.
        View,
        /// They stay in it.
        Area,
        /// Chooses their target.
        Selector,
        /// Something that they can fight with.
        Item,
        /// Keeps a place for them.
        PlaceKeeper,
        /// A place behind cover.
        CoverLocation,
        /// Looks for cover.
        CoverSearch,
        /// What that found.
        CoverSearchResult,
        /// Looks for a place beside a target.
        StandSearch,
        /// What that found.
        StandSearchResult,
        /// A place beside a target.
        Stand,
        /// Where to look for a way.
        SearchArea,
        /// How they come near a target.
        SearchPattern,
    }
}
