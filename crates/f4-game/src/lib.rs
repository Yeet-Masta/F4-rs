//! The running game: everything that there is of it, and the order in which a frame goes through it.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod calendar;
mod doors;
pub mod game;
pub mod hands;
pub mod load;
pub mod picture;
pub mod stage;
mod typing;
pub mod viewpoint;

pub use self::{
    game::Game,
    picture::{Picture, Screen},
    stage::Stage,
    typing::Typing,
    viewpoint::Viewpoint,
};
