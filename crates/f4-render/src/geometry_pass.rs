//! The first pass over all solid things. It stores color, normals and so on of what is seen; light is computed later.

mod draw;
mod technique;

pub use draw::{GeometryPass, Material, Mesh, Object, Slot, TARGET_FORMATS, Targets};
pub use technique::{Layout, Shape, Technique};
