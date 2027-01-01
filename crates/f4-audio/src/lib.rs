//! Sound: voices, effects and music, and how they are mixed and played.
//!
//! So far this decodes the game's sound files. [`Samples::decode`] takes what
//! [`Sound::read`](f4_formats::sound::Sound::read) found in one.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod error;
mod packed;
mod samples;

pub use self::{
    error::{Error, Result},
    samples::{Samples, stated_length},
};
