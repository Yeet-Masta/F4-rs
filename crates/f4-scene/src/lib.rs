//! Puts together what there is to see in a cell, for [`f4_render`] to draw.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod actor;
pub mod cell;
pub mod cloth;
pub mod collision;
pub mod decals;
pub mod distant;
pub mod effects;
pub mod facing;
pub mod fade;
pub mod grass;
pub mod head;
pub mod image;
pub mod land;
pub mod light;
pub mod lightning;
pub mod limbs;
pub mod local_map;
pub mod menus;
pub mod mesh;
pub mod model;
pub mod moving;
pub mod particles;
pub mod parts;
pub mod ropes;
pub mod sky;
pub mod temporary;
#[cfg(test)]
mod testing;
pub mod visibility;
pub mod water;
pub mod wind;
