//! The first pass over all solid things. It stores color, normals and so on of what is seen; light is computed later.

mod depth;
mod draw;
mod far;
mod grass;
mod technique;

pub use draw::{GeometryPass, Material, Object, Slot, TARGET_FORMATS, Targets};
pub(crate) use draw::{Shared, Stage, new_target};
pub use far::Kept;
pub use grass::Grass;
pub use technique::{Layout, Shape, Technique, is_decal};
