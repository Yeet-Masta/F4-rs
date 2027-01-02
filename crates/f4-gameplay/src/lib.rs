//! The rules of the game: magic, quests, dialogue, items, and the functions that scripts can call.
//!
//! The functions of each script class are in a file of their own, as [`f4_script::native`] shows, with
//! `Natives<Engine>` as the table.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod activate;
pub mod camera;
pub mod commands;
pub mod conditions;
pub mod controls;
pub mod crafting;
pub mod crime;
pub mod debris;
pub mod dialogue;
pub mod engine;
pub mod equipment;
pub mod explosion;
pub mod extra;
pub mod factions;
pub mod furnishings;
pub mod hacking;
pub mod hazard;
pub mod hit;
pub mod impact;
pub mod inventory;
pub mod magic;
pub mod player;
pub mod power_armor;
pub mod progress;
pub mod projectile;
pub mod quests;
pub mod radio;
pub mod saved;
pub mod scenes;
pub mod scripts;
pub mod settlement;
pub mod statistics;
pub mod talking;
pub mod vats;
pub mod workbench;
pub mod wounds;

pub use engine::Engine;
