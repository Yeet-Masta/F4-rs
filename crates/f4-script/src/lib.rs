//! The virtual machine for Papyrus: it runs the compiled scripts of the game and of mods.
//!
//! The machine knows nothing about the game. Four things lie between them:
//!
//! - **[Natives](native)** are functions of the game that scripts call. Each script class has its own in a file of
//!   its own, and everyone who has the table can add more, also for classes that the game does not have.
//! - **[Requests](request)** are what the game wants from scripts: an event, a function to run, or the end of a wait.
//!   The game puts them in a list, and hands them to the machine in that order with [`Machine::run`] and
//!   [`Machine::resume`], or all kinds of them with [`Machine::take`].
//! - **[Surroundings](Surroundings)** say where scripts come from, and what the things are that they are on.
//! - **[Handles](handle)** name what a script is on. They are numbers of saves and plugins, never keys.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod class;
pub mod console;
pub mod handle;
mod heap;
mod machine;
pub mod native;
pub mod profile;
pub mod registrations;
pub mod report;
pub mod request;
mod surroundings;
mod time;
pub mod timers;
pub mod value;

pub use self::{
    class::LinkProblem,
    handle::Handle,
    heap::ObjectId,
    machine::{
        Deaf, Given, Machine, ProfileError, PropertyError, add_scripts, happening,
        saved::{Keeper, LoadProblem, Loaded},
    },
    native::{Call, Native, Natives, Waiting},
    report::Report,
    request::{Event, Finished, Related, Request, Run, StackId, Ticket},
    surroundings::{NoScript, Surroundings},
    time::{Limits, Time},
    value::{Carried, Class, FormOrItem, Object, Reading, ReferenceOrItem, Scripted, Value, ValueType},
};
