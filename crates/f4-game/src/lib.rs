//! The running game: everything that there is of it, and the order in which a frame goes through it.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod body;
pub mod camera;
pub mod crew;
pub mod day;
mod doors;
pub mod footing;
pub mod game;
pub mod hands;
pub mod hits;
pub mod load;
pub mod picture;
pub mod saved;
pub mod solids;
pub mod stage;
mod steering;
pub mod things;
mod typing;
pub mod viewpoint;

pub use self::{
    body::Body,
    day::Day,
    game::{Game, Sources},
    picture::{Picture, Screen},
    saved::SavedGame,
    stage::Stage,
    typing::Typing,
    viewpoint::Viewpoint,
};
