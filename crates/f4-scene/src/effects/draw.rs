//! What has to be drawn of effects, ready for the passes of [`f4_render`].
//!
//! - [`glow`]: how a glow looks at a moment, its textures, and on which shapes of somebody it is
//! - [`puppet`]: a model on somebody, with its animations and the places of all its parts
//! - [`sparks`]: particles from the skin of somebody
//! - [`light`]: the lights of magic
//! - [`fall`]: rain and snow around the camera
//! - [`picture`]: changes of the whole picture
//!
//! When effects begin and end is decided [elsewhere](super). Here is only what follows from that for a picture.

pub mod fall;
pub mod glow;
pub mod light;
pub mod picture;
pub mod puppet;
pub mod sparks;
