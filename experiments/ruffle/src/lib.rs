//! An experiment: can [Ruffle](https://github.com/ruffle-rs/ruffle) run the menus of the game?
//!
//! [`Movie`] runs a movie in Ruffle and answers the same questions as `f4_oracle::scaleform::Movie` does for the game's
//! own player, with the same types, so that [`compare`] can tell where the two differ.
//!
//! What Scaleform has beyond Flash, and the part that answers the questions, is ActionScript of our own (`actionscript`
//! here and in `f4-flash`), which is put into each movie before Ruffle gets it. Where Scaleform does something else than
//! Flash, Ruffle is changed, in a repository of ours that `Cargo.toml` names.

mod additions;
pub mod both;
mod canvas;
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

pub use canvas::{Canvas, canvas};
pub use movie::Movie;
