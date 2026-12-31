//! The first pass over all solid things. It stores color, normals and so on of what is seen; light is computed later.

mod depth;
mod draw;
mod technique;

pub(crate) use draw::{DEPTH_FORMAT, depth_view, new_target, use_world_depths};
pub use draw::{GeometryPass, Material, Object, Slot, TARGET_FORMATS, Targets};
pub use technique::{Layout, Shape, Technique, is_decal};
