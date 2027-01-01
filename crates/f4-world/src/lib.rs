//! The world: cells, the references in them, sky, water and weather.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod message;
pub mod references;
pub mod time;

pub use message::{Message, MessageKind, Payload};
pub use references::{ActorKey, Reference, ReferenceKey, References};
pub use time::{Clock, TimeStamp, Timer};
