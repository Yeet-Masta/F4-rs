//! The rules of the game: magic, quests, dialogue, items, and the functions that scripts can call.
//!
//! The functions of each script class are in a file of their own, as [`f4_script::native`] shows, with
//! `Natives<Engine>` as the table.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod activate;
pub mod controls;
pub mod engine;
pub mod furnishings;
pub mod hacking;
pub mod impact;
pub mod inventory;
pub mod magic;
pub mod progress;
pub mod scripts;
pub mod statistics;

pub use engine::Engine;
