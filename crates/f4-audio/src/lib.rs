//! Sound: voices, effects and music, and how they are mixed and played.
//!
//! [`Samples::decode`] decodes a sound file that [`Sound::read`](f4_formats::sound::Sound::read) has read, and
//! [`Clip`] makes it ready to be played by a [`Mixer`]. That makes one stream of samples from all sounds, which an
//! [`Output`] plays.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod category;
mod clip;
pub mod effect;
mod error;
pub mod fade;
pub mod falloff;
pub mod loudness;
pub mod matrix;
mod mixer;
pub mod output;
mod packed;
mod playing;
pub mod reverb;
mod samples;
pub mod space;
pub mod speakers;
mod voice;

pub use self::{
    category::Categories,
    clip::Clip,
    error::{Error, Result},
    mixer::{Mixer, RATE, SoundKey},
    output::Output,
    playing::{Playing, Repeat, Route, Start, Surroundings, Then},
    samples::{Samples, stated_length},
    space::{Listener, Place},
    speakers::Speakers,
    voice::{Heard, Loudness},
};
