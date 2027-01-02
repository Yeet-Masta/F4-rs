//! Puts menus on glass: what they show has a shadow and glows, and then lies over the picture.
//!
//! The display in power armor and the one over the world are made like this.

use f4_core::settings::settings;
use f4_formats::shader::ShaderGroup;
use wgpu::*;

use super::{
    super::{SCREEN_FORMAT, square, view},
    shapes::{Corner, Given, SQUARE, ShapePass},
};
use crate::{FrameBuffer, blend::BlendMode, geometry_pass::new_target, shader::Result};

settings! {
    /// Where there is glass.
    pub struct GlassLook {
        /// Whether it is only around what menus show, and as solid as they say. Otherwise it is everywhere.
        is_in_panels: bool = Ini("bDoHUDQuads:Display", true),
        /// How many pixels it goes beyond what they show.
        border: f32 = Ini("fHUDQuadsOffset:Display", 10.0),
    }
}

/// A part of the picture in which a menu shows something. The picture goes from 0 at the left and the top to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    /// Its left and its right side.
    pub sides: [f32; 2],
    /// Its top and its bottom.
    pub ends: [f32; 2],
    /// How much one sees of it, from 0 to 1.
    pub opacity: f32,
}

/// Two triangles for each panel, which are larger than it by so many pixels on each side, in a picture with this size.
pub fn shapes(panels: &[Panel], border: f32, size: [u32; 2]) -> Vec<Corner> {
    /// What the game has room for. Menus do not show as many things.
    const MOST: usize = 256;
    let [aside, above] = size.map(|pixels| border / pixels as f32);
    let corners = panels.iter().take(MOST).flat_map(|&Panel { sides: [left, right], ends: [top, bottom], opacity }| {
        let [left, right] = [left - aside, right + aside].map(|place| place * 2.0 - 1.0);
        let [top, bottom] = [top - above, bottom + above].map(|place| 1.0 - place * 2.0);
        let corner = |x, y| [[x, y, 0.0, 1.0], [1.0, 1.0, 1.0, opacity]];
        let [left_top, right_top] = [corner(left, top), corner(right, top)];
        let [left_bottom, right_bottom] = [corner(left, bottom), corner(right, bottom)];
        [left_bottom, left_top, right_top, left_bottom, right_top, right_bottom]
    });
    corners.collect()
}

/// The first two constants for the shader that makes a picture with this size smaller. The others are in
/// [`square`](super::super::square).
pub fn shrink([width, height]: [u32; 2]) -> [[f32; 4]; 2] {
    let pixel = [width, height].map(|pixels| 1.0 / pixels as f32);
    [[1.0, 1.0, 2.0 * pixel[0], 2.0 * pixel[1]], [pixel[0], pixel[1], 0.0, 0.0]]
}

/// The constant for the shaders that blur, for a small image with this size.
pub fn blur([width, height]: [u32; 2]) -> [f32; 4] {
    [1.0 / width as f32, 1.0 / height as f32, 0.0, 0.0]
}

/// The size of the images that are blurred, for a picture with this size.
pub fn small(size: [u32; 2]) -> [u32; 2] {
    size.map(|pixels| (pixels / 4).max(1))
}

/// Puts menus on glass.
pub struct GlassPass<'a> {
    device: Device,
    frame: FrameBuffer,
    shadow: ShapePass<'a>,
    shrink: ShapePass<'a>,
    up_and_down: ShapePass<'a>,
    to_the_sides: ShapePass<'a>,
    join: ShapePass<'a>,
    lay_over: ShapePass<'a>,
    smooth: Sampler,
}

impl<'a> GlassPass<'a> {
    /// Takes all groups of the game's shaders. `over` is the format of the pictures that the glass lies over.
    ///
    /// # Errors
    ///
    /// If a shader is missing or cannot be translated.
    pub fn new(
        device: &Device,
        groups: &'a [ShaderGroup<'a>],
        frame: &FrameBuffer,
        over: TextureFormat,
    ) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const SHRINK: usize = 46;
        const JOIN: usize = 100;
        const SHADOW: usize = 101;
        const UP_AND_DOWN: usize = 102;
        const TO_THE_SIDES: usize = 103;
        const LAY_OVER: usize = 106;
        const SMALL_FORMAT: TextureFormat = TextureFormat::Rgb10a2Unorm;
        let pass = |group, format, blend| {
            ShapePass::new(
                device,
                groups,
                group,
                ColorTargetState { format, blend, write_mask: ColorWrites::ALL },
                None,
            )
        };
        Ok(Self {
            shadow: pass(SHADOW, SCREEN_FORMAT, None)?,
            shrink: pass(SHRINK, SMALL_FORMAT, None)?,
            up_and_down: pass(UP_AND_DOWN, SMALL_FORMAT, None)?,
            to_the_sides: pass(TO_THE_SIDES, SMALL_FORMAT, None)?,
            join: pass(JOIN, SCREEN_FORMAT, None)?,
            lay_over: pass(LAY_OVER, over, BlendMode::Standard.state())?,
            smooth: device.create_sampler(&SamplerDescriptor {
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..SamplerDescriptor::default()
            }),
            device: device.clone(),
            frame: frame.clone(),
        })
    }

    /// Gives menus a shadow and lets them glow. What they leave free in `menus` has to be clear.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        menus: &Texture,
        panels: &[Panel],
        look: &GlassLook,
    ) -> Result<Texture> {
        let size = [menus.width(), menus.height()];
        let (panels, wide_panels) = if look.is_in_panels && !panels.is_empty() {
            (shapes(panels, look.border, size), shapes(panels, look.border * 2.0, size))
        } else {
            (SQUARE.to_vec(), SQUARE.to_vec())
        };
        let new = |[width, height]: [u32; 2], format| new_target(&self.device, width, height, format);
        let [with_shadow, done] = [(); 2].map(|()| new(size, SCREEN_FORMAT));
        let [glow, half_blurred, blurred] = [(); 3].map(|()| view(&new(small(size), TextureFormat::Rgb10a2Unorm)));
        let (with_shadow, menus) = (view(&with_shadow), view(menus));

        self.run(commands, &self.shadow, &with_shadow, &panels, &[], &[&menus])?;
        let constants = shrink(size).into_iter().chain(square(2)).enumerate();
        self.run(commands, &self.shrink, &glow, &SQUARE, &constants.collect::<Vec<_>>(), &[&with_shadow])?;
        let constants = [(0, blur(small(size)))];
        self.run(commands, &self.up_and_down, &half_blurred, &wide_panels, &constants, &[&glow])?;
        self.run(commands, &self.to_the_sides, &blurred, &wide_panels, &constants, &[&half_blurred])?;
        self.run(commands, &self.join, &view(&done), &panels, &[], &[&with_shadow, &blurred])?;
        Ok(done)
    }

    /// Lays menus over a picture, in a color with its opacity. What is in them hides as much as its own opacity says.
    ///
    /// # Errors
    ///
    /// If the shader needs something that it did not need in the game.
    pub fn lay_over(
        &self,
        commands: &mut CommandEncoder,
        picture: &TextureView,
        menus: &TextureView,
        color: [f32; 4],
    ) -> Result<()> {
        self.start(commands, &self.lay_over, (picture, LoadOp::Load), &SQUARE, &[(0, color)], &[menus])
    }

    fn run(
        &self,
        commands: &mut CommandEncoder,
        step: &ShapePass<'_>,
        to: &TextureView,
        shapes: &[Corner],
        constants: &[(usize, [f32; 4])],
        sources: &[&TextureView],
    ) -> Result<()> {
        self.start(commands, step, (to, LoadOp::Clear(Color::TRANSPARENT)), shapes, constants, sources)
    }

    fn start(
        &self,
        commands: &mut CommandEncoder,
        step: &ShapePass<'_>,
        (view, load): (&TextureView, LoadOp<Color>),
        shapes: &[Corner],
        constants: &[(usize, [f32; 4])],
        sources: &[&TextureView],
    ) -> Result<()> {
        let ops = Operations { load, store: StoreOp::Store };
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops,
            })],
            ..RenderPassDescriptor::default()
        });
        let sources: Vec<_> = (0..).zip(sources).map(|(slot, &image)| (slot, image, &self.smooth)).collect();
        let constants = [Given::Numbered(&[]), Given::Numbered(constants)];
        step.draw(&self.device, &self.frame, &mut pass, shapes, constants, &sources, &self.smooth)
    }
}
