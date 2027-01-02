//! Blurs what is out of focus as a camera does: each bright point becomes a spot with six sides.

use f4_formats::shader::ShaderGroup;
use wgpu::*;

use super::{Focus, Moment, Parts, WaterFog};
use crate::{
    FrameBuffer, View,
    depths::depth_view,
    finish_pass::{
        SCREEN_FORMAT, Source,
        screens::shapes::{Given, SQUARE, ShapePass},
        view,
    },
    geometry_pass::new_target,
    screen_pass::begin,
    shader::Result,
};

/// The constants for the shaders, for a picture of this size. There are none if everything is sharp.
///
/// They are where the near and far parts begin and over how much distance they get softer, the directions in which
/// pixels are smeared, how strong all is, and what distances need.
pub fn bokeh(focus: &Focus, view: &View, [width, height]: [u32; 2]) -> Option<[[f32; 4]; 4]> {
    /// How much of the range is sharp on each side of the focus.
    const SHARP: f32 = 0.05;
    /// Spots stand on a corner that is turned by so much.
    const TURN: f32 = 35.0_f32.to_radians();
    let &Focus { strength, distance, range, vignette_radius, vignette_strength, .. } = focus;
    let parts = Parts::of(focus);
    let (has_vignette, has_blur) = (vignette_strength > 0.0, strength != 0.0 && (parts.near || parts.far));
    if !has_vignette && !has_blur {
        return None;
    }
    let [nearest, farthest] = view.depths;
    let range = range.max(1.0);
    let sharp = range * SHARP;
    let near = if !parts.near && parts.far { 0.0 } else { distance - sharp };
    let far = if parts.near && !parts.far { farthest } else { distance + sharp };
    let [right, down] = [width, height].map(|pixels| 2.0 / pixels as f32);
    let (sin, cos) = TURN.sin_cos();
    let has_sharp_sky = f32::from(u8::from(parts.has_sharp_sky));
    Some([
        [near, far, range, range],
        [right, right * sin, down * cos, parts.radius as f32],
        [vignette_radius * 0.01, vignette_strength, strength, has_sharp_sky],
        [nearest * 2.0 * farthest, farthest + nearest, farthest - nearest, farthest],
    ])
}

/// Blurs finished pictures.
pub struct BokehPass<'a> {
    device: Device,
    /// Finds out how soft each pixel has to be.
    measure: ShapePass<'a>,
    /// Smears to the sides, and then in two slanted directions at once.
    smear: [ShapePass<'a>; 2],
    /// Puts the soft parts into the picture, without and with the fog of water.
    join: [ShapePass<'a>; 2],
    /// Reads a pixel as it is.
    point: Sampler,
}

impl<'a> BokehPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const MEASURE: usize = 27;
        const SMEAR: [usize; 2] = [28, 29];
        const JOIN: [usize; 2] = [30, 31];
        const DEPTH_SLOT: Option<u32> = Some(2);
        /// The last part says how soft a pixel is, which can be below 0.
        const SOFT_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
        let pass =
            |group, format: TextureFormat, depth| ShapePass::new(device, frame, groups, group, format.into(), depth);
        Ok(Self {
            device: device.clone(),
            measure: pass(MEASURE, SOFT_FORMAT, DEPTH_SLOT)?,
            smear: [pass(SMEAR[0], SOFT_FORMAT, None)?, pass(SMEAR[1], SOFT_FORMAT, None)?],
            join: [pass(JOIN[0], SCREEN_FORMAT, DEPTH_SLOT)?, pass(JOIN[1], SCREEN_FORMAT, DEPTH_SLOT)?],
            point: device.create_sampler(&SamplerDescriptor::default()),
        })
    }

    /// Blurs what is out of focus in a picture that already has its colors, and its borders. Edges must be smooth
    /// before, as a spot of light would flicker with them.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        picture: &Texture,
        depth: &Texture,
        (focus, moment): (&Focus, &Moment),
    ) -> Result<Texture> {
        let size = [picture.width(), picture.height()];
        let Some(constants) = bokeh(focus, &moment.view, size) else { return Ok(picture.clone()) };
        let fog = moment.water.iter().flat_map(WaterFog::constants);
        let constants: Vec<_> = constants.into_iter().chain(fog).enumerate().collect();
        let [width, height] = size.map(|pixels| pixels as f32);
        let for_corners = [(1, [width, height, width / 2.0, height / 2.0])];
        let mut run = |step: &ShapePass<'_>, to: &TextureView, sources: &[Source<'_>]| {
            let constants = [Given::Numbered(&for_corners), Given::Numbered(&constants)];
            step.draw(&mut begin(commands, &[to], None), &SQUARE, constants, sources, &self.point)
        };
        let new = |format| new_target(&self.device, size[0], size[1], format);
        let [one, other] = [(); 2].map(|()| view(&new(TextureFormat::Rgba16Float)));
        let (source, depth, done) = (view(picture), depth_view(depth), new(SCREEN_FORMAT));
        let (source, depth) = ((0, &source, &self.point), (2, &depth, &self.point));

        run(&self.measure, &one, &[source, depth])?;
        run(&self.smear[0], &other, &[(0, &one, &self.point)])?;
        run(&self.smear[1], &one, &[(0, &other, &self.point)])?;
        let [without_fog, with_fog] = &self.join;
        let join = if moment.water.is_some() { with_fog } else { without_fog };
        run(join, &view(&done), &[source, (1, &one, &self.point), depth])?;
        Ok(done)
    }
}
