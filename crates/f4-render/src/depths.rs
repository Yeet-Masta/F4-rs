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

/// Brings what is on another surface a little closer, so that it is in front of that one: by a part of how its depth
/// changes from pixel to pixel, and by [`DECAL_LEAD`].
pub(crate) const DECAL_BIAS: DepthBiasState = DepthBiasState { constant: 0, slope_scale: 0.4, clamp: 0.0 };
/// What the depth of everything with [`DECAL_BIAS`] grows by: three steps of the game's depths, as in the game.
///
/// It is 0.01 units at a distance of 1000 and 1.2 at 10,000. At the near limit it has three steps of ours too, and farther
/// away ever more, so it is always more than what rounding does. The constant of a bias cannot do this, as its steps depend
/// on the nearest corner of a triangle: what reaches from the camera far away would shine through things.
pub(crate) const DECAL_LEAD: f32 = 3.0 / (1 << 24) as f32;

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

#[cfg(test)]
mod tests {
    use f4_core::maths::{Frustum, Transform};
    use glam::Vec3;

    use super::*;

    /// The depth of something so far ahead of a camera that sees from 15 to 1500.
    fn depth(distance: f32, orthographic: bool) -> f32 {
        let frustum = Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 15.0, far: 1500.0, orthographic };
        let view = View::new(&Transform::IDENTITY, &frustum);
        let place = view.combined() * (Vec3::X * distance).extend(1.0);
        let factors = from_place(&view);
        (place.z * factors.x + place.w * factors.y + factors.z) / place.w
    }

    #[test]
    fn depths_go_from_one_to_nothing() {
        let close = |ours: f32, expected: f32| assert!((ours - expected).abs() < 1e-6, "{ours} is not {expected}");
        close(depth(15.0, false), 1.0);
        close(depth(1500.0, false), NOTHING);
        // 15 * (1500 - 150) / (1500 - 15) / 150.
        close(depth(150.0, false), 0.090_909);
        close(depth(15.0, true), 1.0);
        close(depth(757.5, true), 0.5);
        close(depth(1500.0, true), NOTHING);
    }

    #[test]
    fn what_is_nearer_wins() {
        let (near, far) = (depth(100.0, false), depth(101.0, false));
        assert!(near > far && far > NOTHING);
        assert_eq!(NEARER_OR_SAME, CompareFunction::GreaterEqual);
        // 3 / 2^24 brings something at 10,000 units closer by 10,000 * 10,000 * 3 / 2^24 / 15.
        let (at, before) = (10_000.0, 1.192);
        let lead = DECAL_LEAD * at * at / 15.0;
        assert!((lead - before).abs() < 0.001, "{lead}");
    }
}
