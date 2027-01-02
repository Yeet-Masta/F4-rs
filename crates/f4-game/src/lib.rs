//! The running game: everything that there is of it, and the order in which a frame goes through it.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod game;
pub mod load;
pub mod stage;

pub use self::{game::Game, stage::Stage};
