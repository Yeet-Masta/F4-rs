//! The first pass over all solid things. It stores color, normals and so on of what is seen; light is computed later.

mod depth;
mod draw;
mod technique;

pub(crate) use draw::{DEPTH_FORMAT, new_target, use_world_depths};
pub use draw::{GeometryPass, Material, Mesh, Object, Pose, Slot, TARGET_FORMATS, Targets};
pub use technique::{Layout, Shape, Technique};
