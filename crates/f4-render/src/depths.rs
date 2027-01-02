//! How far away things are in a picture, as numbers that graphics cards compare.
//!
//! The game has 0 at the near limit of the camera and 1 at the far one. Nearly all of the world is close to 1 then, where
//! numbers are farthest apart, so that a sign and the wall behind it get the same one from afar. Here it is the other way
//! round: 1 is near, and 0 is far away, where numbers are as fine as distances need them. All passes that draw the world
//! take from here what that means for them. Images for shadows stay as in the game.

use glam::Vec4;
use wgpu::{
    CompareFunction, DepthBiasState, Extent3d, RenderPass, Texture, TextureAspect, TextureFormat, TextureView,
    TextureViewDescriptor,
};

use crate::View;

/// Numbers with a fraction, which are finer the closer they are to 0.
pub(crate) const DEPTH_FORMAT: TextureFormat = TextureFormat::Depth32FloatStencil8;
/// The depth where there is nothing.
pub(crate) const NOTHING: f32 = 0.0;

/// Draws what is nearer than what is there, or as near.
pub(crate) const NEARER_OR_SAME: CompareFunction = CompareFunction::GreaterEqual;
/// Draws what is behind what is there.
pub(crate) const BEHIND: CompareFunction = CompareFunction::Less;
/// Draws what is behind what is there, or as far away.
pub(crate) const BEHIND_OR_SAME: CompareFunction = CompareFunction::LessEqual;

/// Brings what is on another surface a little closer, so that it is in front of that one.
pub(crate) const DECAL_BIAS: DepthBiasState = DepthBiasState { constant: 3, slope_scale: 0.4, clamp: 0.0 };

/// Sets that what is drawn has the depths of the world. The rest from 0.99 to 1 is for what the player sees of themselves,
/// which is in front of everything. Later passes tell the two apart by this.
pub(crate) fn use_world_depths(pass: &mut RenderPass<'_>, size: Extent3d) {
    pass.set_viewport(0.0, 0.0, size.width as f32, size.height as f32, 0.0, 0.99);
}

/// The depth of what is drawn, for shaders.
pub(crate) fn depth_view(depth: &Texture) -> TextureView {
    depth.create_view(&TextureViewDescriptor { aspect: TextureAspect::DepthOnly, ..TextureViewDescriptor::default() })
}

/// The place for [`from_place`] among the constants of a shader for corners. The game uses less than 14 places.
pub(crate) const FROM_PLACE: u32 = 14;

/// What gives the depth of a corner: factors for the third and the fourth number of its place, and what is added.
///
/// The third number is the game's depth times the distance, and too coarse to start from. The fourth is the distance
/// itself, which is enough for a camera. Without a perspective it is always 1, and the third is as fine as it can be.
pub(crate) fn from_place(view: &View) -> Vec4 {
    let has_perspective = view.projection.w_axis.w == 0.0;
    if !has_perspective {
        return TURNED;
    }
    let [near, far] = view.depths;
    let scale = near / (far - near);
    Vec4::new(0.0, -scale, scale * far, 0.0)
}

/// Turns the game's depth around as it is.
pub(crate) const TURNED: Vec4 = Vec4::new(-1.0, 1.0, 0.0, 0.0);
