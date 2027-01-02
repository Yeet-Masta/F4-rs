//! What every other part of the game builds on: rules and arithmetic without any engine state.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod crc;
pub mod debug;
pub mod formulas;
pub mod maths;
pub mod name;
pub mod profile;
pub mod random;
pub mod settings;
pub mod text;
pub mod wildcard;
