//! Draws surfaces that one can see through over the finished picture, such as clear plastic. Their light is computed
//! while they are drawn.

mod draw;
mod look;
mod technique;

pub use draw::{ForwardPass, Material};
pub use look::{pixel_geometry, pixel_material, vertex_geometry};
pub use technique::{Kind, Parts, Technique};
