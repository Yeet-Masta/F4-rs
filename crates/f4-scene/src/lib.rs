//! Puts together what there is to see in a cell, for [`f4_render`] to draw.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod cell;
pub mod collision;
pub mod distant;
pub mod facing;
pub mod grass;
pub mod image;
pub mod land;
pub mod light;
pub mod mesh;
pub mod model;
pub mod particles;
pub mod sky;
#[cfg(test)]
mod testing;
pub mod visibility;
pub mod water;
