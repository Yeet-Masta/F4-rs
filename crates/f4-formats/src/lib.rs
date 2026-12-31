//! Readers for the files of the game. They know nothing about the running game.
//!
//! Each reader wants to use every byte of its input and reports what is left, so that nothing in a
//! file goes unnoticed.

#![forbid(unsafe_code)]

pub mod archive;
pub mod material;
pub mod nif;
pub mod plugin;
pub mod reader;
pub mod script;
pub mod strings;
pub mod texture;

mod error;

pub use error::{Error, Result};
