//! `f4_ai::values`, `f4_ai::perks` and `f4_world::time` against the game.
//!
//! The game's own constructor makes the actor, whose values both sides then change in the same way. What a change lets
//! happen elsewhere in the game, such as in menus, is replaced by functions that only write down that they were called.

mod actor;
mod buffer;
mod changes;
mod costs;
mod people;
mod perks;
mod plugins;
mod sizes;
mod time;
