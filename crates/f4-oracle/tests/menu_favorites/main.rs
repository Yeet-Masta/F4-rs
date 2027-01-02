//! The cross with favorites, books, and programs on holotapes in their real movies: two movies of the same file run side
//! by side in the game's player. The game's own menus work on one, and ours on the other.
//!
//! What the menus want of the rest of the game ends in [`border`], which writes it down. Ours has to write the same.

mod book;
mod border;
mod cross;
mod holotape;
mod ours;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod shown;
mod theirs;
