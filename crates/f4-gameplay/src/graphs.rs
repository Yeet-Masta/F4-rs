//! A person and their behavior graph: which graphs they have, and what these are told.

pub mod channels;
pub mod files;
pub mod parts;

pub use self::{
    channels::{Channels, Moving},
    parts::Parts,
};
