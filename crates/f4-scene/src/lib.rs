//! Puts together what there is to see in a cell, for [`f4_render`] to draw.

#![forbid(unsafe_code)]

pub mod cell;
pub mod facing;
pub mod image;
pub mod land;
pub mod light;
pub mod mesh;
pub mod model;
pub mod sky;
#[cfg(test)]
mod testing;
pub mod water;
