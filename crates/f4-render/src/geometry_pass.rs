//! The first pass over all solid things. It stores color, normals and so on of what is seen; light is computed later.

mod depth;
mod draw;
mod far;
mod grass;
mod technique;

pub(crate) use draw::{DECAL_BIAS, DEPTH_FORMAT, Stage, depth_view, new_target, use_world_depths};
pub use draw::{GeometryPass, Material, Object, Slot, TARGET_FORMATS, Targets};
pub use far::Kept;
pub use grass::Grass;
pub use technique::{Layout, Shape, Technique, is_decal};
