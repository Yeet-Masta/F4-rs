//! The virtual machine for Papyrus: it runs the compiled scripts of the game and of mods.
//!
//! The machine knows nothing about the game. Three things lie between them:
//!
//! - **[Natives](native)** are functions of the game that scripts call. Each script class has its own in a file of
//!   its own, and everyone who has the table can add more, also for classes that the game does not have.
//! - **[Requests](request)** are what the game wants from scripts: an event, a function to run, or the end of a wait.
//!   The game puts them in a list, and the machine takes them in that order.
//! - **[Handles](handle)** name what a script is on. They are numbers of saves and plugins, never keys.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod handle;
pub mod native;
pub mod request;
pub mod value;

pub use self::{
    handle::Handle,
    native::{Call, Native, Natives, Waiting},
    request::{Event, Request, StackId},
    value::{Class, Object, Value, ValueType},
};
