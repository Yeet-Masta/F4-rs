//! An experiment: can [Ruffle](https://github.com/ruffle-rs/ruffle) run the menus of the game?
//!
//! [`Movie`] runs a movie in Ruffle and answers the same questions as `f4_oracle::scaleform::Movie` does for the game's
//! own player, with the same types, so that [`compare`] can tell where the two differ.
//!
//! Ruffle itself is not changed. What Scaleform has beyond Flash, and the part that answers the questions, is
//! ActionScript of our own (`actionscript`), which is put into each movie before Ruffle gets it.

mod additions;
pub mod both;
mod clock;
pub mod compare;
mod ear;
mod files;
mod fonts;
mod game;
mod keys;
pub mod mods;
mod movie;
mod texts;
mod values;

pub use movie::{Canvas, Movie, canvas};
