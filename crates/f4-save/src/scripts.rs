//! What a save says about scripts: the machine with its objects and stacks, and whatever waits for something.
//!
//! [`Scripts`] has all that is in [`Part::Scripts`](crate::Part::Scripts), and gives the same bytes again. Names are
//! places in a list of texts. Objects, structs and arrays have numbers, by which everything else names them.
//! `f4_script` turns the machine into one that runs, and back.
//!
//! The original writes most lists in the order of its hash tables. Nothing depends on that order, but it stays as it is
//! in the file.

mod deed;
mod function;
mod machine;
mod stack;
#[cfg(test)]
mod tests;
mod texts;
mod value;
mod waiting;

use f4_formats::Result;

pub use self::{
    deed::{Callback, Deed, DelayedDeed, Destination, EventCallback, GameCallback, LatentCallback, Movable},
    function::{Argument, Function, Instruction, Local},
    machine::{
        Array, Attached, Class, EventTargets, Machine, Member, Object, ObjectFlags, Relay, Struct, StructFlags,
        StructType, Unbinding,
    },
    stack::{
        Call, CallKind, Errand, ErrandKind, Frame, Freezing, FunctionKind, Resumption, Return, Stack, StackKind,
        StackState, Suspended,
    },
    texts::Texts,
    value::{ArrayNumber, ElementType, ObjectNumber, StructNumber, TextId, Thing, Value},
    waiting::{
        AnimationEvent, AnimationEvents, CustomEvents, Distance, DistanceKind, Fading, HitFilter, HitFilters,
        Inventory, LatentAnimation, LongText, MagicFilter, MagicFilters, Menu, PathRequest, QuestStage, QuestStages,
        Registration, Sight, SightKind, Sound, StageItem, StageItems, StageWait, StageWaits, Statistic,
        StatisticTarget, Timer, Trinary, Wait, Waiting,
    },
};
use crate::{
    Reader, Writer,
    fields::{self, Field},
};

/// Everything that a save says about scripts.
#[derive(Clone, Debug, PartialEq)]
pub struct Scripts {
    /// The machine that runs them.
    pub machine: Machine,
    /// What waits for the game, and who wants to be told about what.
    pub waiting: Waiting,
}

impl Scripts {
    /// Reads all of it.
    ///
    /// # Errors
    ///
    /// If the data is broken, or has another layout than what 1.10.163 and 1.10.984 write.
    pub fn read(mut reader: Reader<'_>) -> Result<Self> {
        let scripts = Self { machine: Field::read(&mut reader)?, waiting: Field::read(&mut reader)? };
        reader.finish()?;
        Ok(scripts)
    }

    /// Writes all of it.
    pub fn write(&self, writer: &mut Writer<'_>) {
        self.machine.write(writer);
        self.waiting.write(writer);
    }
}

/// Reads the version of a layout, which has to be this one.
fn expect_version(reader: &mut Reader<'_>, what: &str, version: u16) -> fields::Result<()> {
    let found: u16 = reader.read()?;
    if found == version {
        Ok(())
    } else {
        // The original writes this if it could not stop its scripts before it saved.
        const INVALID: u16 = u16::MAX;
        let problem = if found == INVALID { "was not saved".into() } else { format!("has layout {found}") };
        Err(reader.invalid(format!("the part of {what} {problem}")).into())
    }
}

/// Declares an enum that is stored as one byte.
macro_rules! bytes {
    ($($(#[$about:meta])* pub enum $name:ident { $($(#[$one_about:meta])* $one:ident = $byte:literal,)* })*) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum $name { $($(#[$one_about])* $one = $byte,)* }

        impl $crate::fields::Field for $name {
            fn read(reader: &mut $crate::Reader<'_>) -> $crate::fields::Result<Self> {
                match reader.read::<u8>()? {
                    $($byte => Ok(Self::$one),)*
                    byte => Err(reader.invalid(format!("{byte} as a {}", stringify!($name))).into()),
                }
            }

            fn write(&self, writer: &mut $crate::Writer<'_>) {
                writer.bytes([*self as u8]);
            }
        }
    )*};
}
use bytes;
