//! A person and their behavior graph: which graphs they have, what these are told, and which files their idles play.
//!
//! A [`Body`] has all of it for one person. What it cannot know comes from outside: [`Moving`] is what somebody does in a
//! frame, [`Look`](parts::Look) their labels and those of their weapons, and a [`Library`](parts::Library) reads graphs in
//! the background.

pub mod body;
pub mod channels;
pub mod files;
pub mod parts;
pub mod start;

pub use self::{
    body::Body,
    channels::{Channels, Moving},
    parts::Parts,
};
