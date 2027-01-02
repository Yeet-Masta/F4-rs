//! Draws the game with `wgpu`.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod blend;
pub mod camera;
pub mod debris;
mod depths;
pub mod distant;
pub mod effect_pass;
pub mod falling_pass;
mod features;
pub mod finish_pass;
pub mod forward_pass;
pub mod frame;
pub mod geometry_pass;
pub mod grass;
mod layer;
pub mod light;
pub mod limb_cut;
pub mod mark_pass;
pub mod menus;
pub mod mesh;
mod resources;
mod screen_pass;
pub mod shader;
pub mod shadow_pass;
pub mod skin;
pub mod sky_pass;
pub mod surface;
pub mod sway;
pub mod texture;
pub mod thing_pass;
pub mod visibility;
pub mod water_pass;

pub use camera::View;
pub use features::Features;
pub use frame::Frame;
pub use layer::{Layer, draw_layers, is_seen};
pub use resources::{FrameBuffer, Held, Made, new_buffer};

/// What a graphics card must be able to do.
pub const NEEDED: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_BC
    // For the image of normals. Without the second, `wgpu` does not let us draw into it.
    .union(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM)
    .union(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
    // For the images of light, which have more than what a screen can show.
    .union(wgpu::Features::RG11B10UFLOAT_RENDERABLE)
    // Many of the game's shaders want it.
    .union(wgpu::Features::SHADER_EARLY_DEPTH_TEST)
    // For depths that are fine far away.
    .union(wgpu::Features::DEPTH32FLOAT_STENCIL8);
