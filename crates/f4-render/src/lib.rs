//! Draws the game with `wgpu`.

#![forbid(unsafe_code)]

mod camera;
mod features;
pub mod frame;
pub mod geometry_pass;
pub mod shader;
pub mod surface;
pub mod texture;

pub use camera::View;
pub use features::Features;
pub use frame::Frame;

/// What a graphics card must be able to do.
pub const NEEDED: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_BC
    // For the image of normals. Without the second, `wgpu` does not let us draw into it.
    .union(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM)
    .union(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
    // Many of the game's shaders want it.
    .union(wgpu::Features::SHADER_EARLY_DEPTH_TEST);
