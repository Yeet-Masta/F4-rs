//! Darkens the light of the sun where somebody with a sharper shadow is in its way.

use f4_core::maths::Frustum;
use f4_formats::shader::Shader;
use wgpu::*;

use super::{LIGHT_FORMAT, Lamp, find, focus::Focus, light_slot, set_image, sun_shadows};
use crate::{
    View,
    frame::rows,
    resources::{Constants, Resources, group},
    screen_pass::{Area, Marker, ScreenPass},
    shader::Result,
    shadow_pass,
};

/// The constants of the shader for a sharper shadow. The image that it darkens has this many pixels.
pub fn sharper_shadow(shader: &Shader, size: [u32; 2], view: &View, focus: &Focus) -> Vec<f32> {
    const PLACE: usize = 9;
    const PIXEL: usize = 10;
    const SEEN: usize = 11;
    const REACH: usize = 12;
    const PIXEL_SIZE: f32 = 1.0 / shadow_pass::SIZE as f32;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    set_image(&mut constants, size);
    let [x, y, z, _] = rows(focus.image.lookup(view)).map(|row| row.to_array());
    constants.set(PLACE, [x, y, z].as_flattened());
    constants.set(PIXEL, &[0.0, 0.0, PIXEL_SIZE, PIXEL_SIZE]);
    let Frustum { left, right, top, bottom, near, far, .. } = focus.image.frustum;
    constants.set(SEEN, &[right - left, top - bottom, near, far]);
    constants.set(REACH, &[sun_shadows::DISTANCE.powi(2)]);
    constants.values
}

/// Draws sharper shadows into the light of the sun.
pub(super) struct FocusPass<'a> {
    shader: &'a Shader<'a>,
    marker: Marker,
    darken: ScreenPass,
}

impl<'a> FocusPass<'a> {
    /// Takes the shaders for light.
    pub fn new(device: &Device, shaders: &'a [Shader<'a>]) -> Result<Self> {
        /// Like that of the sun with shadows and their smoothest edges, but it only says how much light is left, and that
        /// inside of a box.
        const SHARPER_SHADOW: u32 = 0x202 | 1 << 16 | 1 << 18 | 1 << 21;
        let shader = find(shaders, SHARPER_SHADOW)?;
        let targets = &[LIGHT_FORMAT; 2];
        let darken = ScreenPass::new(device, shader, targets, Some(light_slot::DEPTH), Area::Shaded)?;
        Ok(Self { shader, marker: Marker::new(device, targets), darken })
    }

    /// Darkens what is behind somebody. `drawn` is for shaders of all lights, without their constants, and the first image
    /// for shadows shows the person.
    pub fn draw(
        &self,
        device: &Device,
        pass: &mut RenderPass<'_>,
        drawn: &Resources<'_>,
        (size, view): ([u32; 2], &View),
        focus: &Focus,
    ) -> Result<()> {
        let constants = vec![(group::GEOMETRY, sharper_shadow(self.shader, size, view, focus))];
        let area = view.combined() * Lamp { shape: focus.area, ..Lamp::default() }.reach(view.position);
        self.marker.draw((device, drawn.frame), pass, area);
        self.darken.draw(device, pass, Some(area), &Resources { constants, ..*drawn })
    }
}
