//! `f4_ai::combat::actor` and `f4_ai::combat::fighter` against the game: who fights whom, how people begin to fight and
//! stop, and what an attack makes them do.
//!
//! The game constructs the people and the player itself, and they are in the factions of the owner's plugins. What it
//! would ask the rest of the world about comes from stand-ins that both sides ask.

mod company;
mod crowd;
mod enmity;
mod entries;
mod facing;
mod frames;
mod hands;
#[path = "../factions/player.rs"]
mod player;
mod status;
#[path = "../factions/town.rs"]
#[expect(dead_code, reason = "fights need less of it than crimes")]
mod town;
