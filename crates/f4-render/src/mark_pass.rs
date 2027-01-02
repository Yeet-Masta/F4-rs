//! Draws what is put on things while the game runs.
//!
//! - [`MarkPass`]: marks of hits on walls and on things that bones do not move. Each is a box, and its picture falls on
//!   every surface in it, before light does.
//! - [`skin`]: marks on what bones move, which have triangles of their own. The effect pass draws them.
//! - [`glow`]: what magic lays over somebody.

mod boxes;
pub mod glow;
mod moving;
pub mod skin;

pub use boxes::{
    Look, Mark, MarkPass, Material, Relief, Slot, light_from_lamps, pixel_geometry, placement, shaders, vertex_geometry,
};
pub use moving::Moving;
