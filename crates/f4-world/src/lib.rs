//! The world: cells, the references in them, sky, water and weather.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod actor;
pub mod assembly;
pub mod body;
pub mod calendar;
pub mod cell;
pub mod cells;
pub mod command;
pub mod door;
pub mod enabling;
pub mod events;
pub mod extra;
pub mod furniture;
pub mod item;
pub mod links;
pub mod lock;
pub mod message;
pub mod ownership;
pub mod physics;
pub mod places;
pub mod placing;
pub mod references;
pub mod saved;
pub mod scale;
pub mod seen;
pub mod tags;
pub mod time;
pub mod weather;
pub mod world;

pub use command::CommandKind;
pub use extra::Extra;
pub use message::{Message, MessageKind, Payload};
pub use references::{ActorKey, Reference, ReferenceKey, References};
pub use scale::Scale;
pub use time::{Clock, TimeStamp, Timer};
