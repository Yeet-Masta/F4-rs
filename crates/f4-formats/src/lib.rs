//! Readers for the files of the game. They know nothing about the running game.
//!
//! Each reader wants to use every byte of its input and reports what is left, so that nothing in a
//! file goes unnoticed.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod archive;
pub mod body;
pub mod combined;
pub mod face;
pub mod hkx;
pub mod json;
pub mod material;
pub mod nif;
pub mod plugin;
pub mod reader;
pub mod save;
pub mod script;
pub mod shader;
pub mod sound;
pub mod strings;
pub mod terrain;
pub mod texture;
pub mod visibility;
pub mod voice;

mod error;

pub use error::{Error, Result};
