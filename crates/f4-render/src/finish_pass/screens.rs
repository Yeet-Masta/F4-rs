//! What lies over the whole picture, or over that of a screen in the game: the lines of an old monitor, and the edges that
//! glow around what one has chosen.
//!
//! Black that hides everything is in [`super::Covers`], and the glass that menus are on in [`glass`].

use f4_core::settings::settings;
use f4_formats::shader::ShaderGroup;
use glam::Vec3;
use wgpu::*;

use super::{SCREEN_FORMAT, Step, view};
use crate::{FrameBuffer, frame::linear, geometry_pass::new_target, shader::Result};

pub mod glass;
pub mod look;
pub(super) mod shapes;

settings! {
    /// The colors of the Pip-Boy's screen.
    pub struct PipBoyColors {
        /// Red on the arm.
        red: f32 = Preferences("fPipboyEffectColorR:Pipboy", 0.08),
        /// Green on the arm.
        green: f32 = Preferences("fPipboyEffectColorG:Pipboy", 1.0),
        /// Blue on the arm.
        blue: f32 = Preferences("fPipboyEffectColorB:Pipboy", 0.09),
        /// Red in power armor.
        armor_red: f32 = Ini("fPAEffectColorR:Pipboy", 1.0),
        /// Green in power armor.
        armor_green: f32 = Ini("fPAEffectColorG:Pipboy", 0.82),
        /// Blue in power armor.
        armor_blue: f32 = Ini("fPAEffectColorB:Pipboy", 0.41),
    }

    /// How what one has chosen in V.A.T.S. looks.
    pub struct TargetLines {
        /// How many lines there are from the top of the picture to its bottom.
        lines: f32 = Ini("fVatsEffectScanlineFrequency:VATS", 180.0),
    }

    /// The colors of a part of a weapon or of armor that one has chosen at a workbench.
    pub struct PartColors {
        /// Red of its glow.
        red: f32 = Preferences("fModMenuEffectColorR:VATS", 0.49),
        /// Green of its glow.
        green: f32 = Preferences("fModMenuEffectColorG:VATS", 0.99),
        /// Blue of its glow.
        blue: f32 = Preferences("fModMenuEffectColorB:VATS", 0.42),
        /// Red of its surface.
        surface_red: f32 = Preferences("fModMenuEffectHighlightColorR:VATS", 0.0706),
        /// Green of its surface.
        surface_green: f32 = Preferences("fModMenuEffectHighlightColorG:VATS", 1.0),
        /// Blue of its surface.
        surface_blue: f32 = Preferences("fModMenuEffectHighlightColorB:VATS", 0.0824),
        /// Red of its glow in power armor.
        armor_red: f32 = Preferences("fModMenuEffectPAColorR:VATS", 1.0),
        /// Green of its glow in power armor.
        armor_green: f32 = Preferences("fModMenuEffectPAColorG:VATS", 0.82),
        /// Blue of its glow in power armor.
        armor_blue: f32 = Preferences("fModMenuEffectPAColorB:VATS", 0.41),
        /// Red of its surface in power armor.
        armor_surface_red: f32 = Preferences("fModMenuEffectHighlightPAColorR:VATS", 1.0),
        /// Green of its surface in power armor.
        armor_surface_green: f32 = Preferences("fModMenuEffectHighlightPAColorG:VATS", 0.82),
        /// Blue of its surface in power armor.
        armor_surface_blue: f32 = Preferences("fModMenuEffectHighlightPAColorB:VATS", 0.41),
    }
}

/// What an old monitor does at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    /// How much all glows for a moment, from 0. This also makes the glow wider.
    pub burst: f32,
    /// Where the bright bar is that runs over the screen. It is as high as a third of it, and at 0 begins at the top.
    pub bar: f32,
    /// How far the picture has slipped down, as a part of its height.
    pub slip: f32,
    /// How bright it is.
    pub brightness: f32,
    /// How many lines there are from the top to the bottom. Without any, there is no texture of them.
    pub lines: f32,
}

impl Default for Monitor {
    /// A quiet one.
    fn default() -> Self {
        Self { burst: 0.0, bar: -4.0, slip: 0.0, brightness: 1.0, lines: 180.0 }
    }
}

/// How the chosen part at a workbench glows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glow {
    /// How long there are glowing parts, in seconds. Their surface gets brighter and darker again in 1.3 seconds.
    pub seconds: f32,
    /// Everything is chosen, and not only what is marked.
    pub is_all: bool,
    /// The surface does not change.
    pub is_still: bool,
    /// It has no lines.
    pub is_plain: bool,
    /// It is the thing that turns while the game loads.
    pub is_loading: bool,
}

/// How large a pixel is, for a picture with this size.
fn pixel([width, height]: [u32; 2]) -> [f32; 4] {
    [1.0 / width as f32, 1.0 / height as f32, 0.0, 0.0]
}

/// The constants for the screen of the Pip-Boy, with this size.
pub fn pip_boy(size: [u32; 2], monitor: &Monitor, colors: &PipBoyColors, in_armor: bool) -> [[f32; 4]; 4] {
    let &Monitor { burst, bar, slip, brightness, lines } = monitor;
    let &PipBoyColors { red, green, blue, armor_red, armor_green, armor_blue } = colors;
    let color = if in_armor { [armor_red, armor_green, armor_blue, 0.0] } else { [red, green, blue, 0.0] };
    // The first of the third is how much it flickers, which is always 0: flickering changes the brightness.
    [pixel(size), [burst, bar, slip, brightness], [0.0, lines, 0.0, 0.0], color]
}

/// The constants for what one has chosen in V.A.T.S. or in a workshop, in a picture with this size. The color is as screens
/// show it.
pub fn targets(size: [u32; 2], monitor: &Monitor, color: Vec3) -> [[f32; 4]; 3] {
    let &Monitor { burst, bar, brightness, lines, .. } = monitor;
    [pixel(size), [burst, bar, brightness, lines], linear(color).extend(1.0).to_array()]
}

/// The constants for both steps for chosen parts, in a picture with this size.
pub fn parts(size: [u32; 2], glow: &Glow, colors: &PartColors, in_armor: bool) -> [[[f32; 4]; 4]; 2] {
    let PartColors { red, green, blue, surface_red, surface_green, surface_blue, .. } = *colors;
    let PartColors { armor_red, armor_green, armor_blue, .. } = *colors;
    let PartColors { armor_surface_red, armor_surface_green, armor_surface_blue, .. } = *colors;
    let (color, surface) = if in_armor {
        ([armor_red, armor_green, armor_blue], [armor_surface_red, armor_surface_green, armor_surface_blue])
    } else {
        ([red, green, blue], [surface_red, surface_green, surface_blue])
    };
    let [color, surface] = [color, surface].map(|color| linear(Vec3::from(color)).extend(1.0).to_array());
    let &Glow { seconds, is_all, is_still, is_plain, is_loading } = glow;
    let [is_all, is_still, is_plain, is_loading] =
        [is_all, is_still, is_plain, is_loading].map(|is_so| f32::from(u8::from(is_so)));
    let step = |last: [f32; 2]| [color, surface, [seconds, is_all, last[0], last[1]], pixel(size)];
    [step([is_still, 0.0]), step([is_plain, is_loading])]
}

/// The constant for the edges on the map of the surroundings, for a picture of them with this size.
pub fn map(size: [u32; 2]) -> [f32; 4] {
    pixel(size)
}

/// What marks the things in a picture that one has chosen.
#[derive(Clone, Copy)]
pub struct Marked<'a> {
    /// Where they are. Where its last part is not 0 is one of them, and the others say where its surface faces.
    pub mask: &'a TextureView,
    /// `Textures\VatsFX\VatsFX.dds`, whose red are the lines.
    pub lines: &'a TextureView,
    /// `Textures\AnimObjects\Pipboy\PipboyVScan.dds`, the bar that runs over them.
    pub bar: &'a TextureView,
}

/// The images of a thing at a workbench, all of the same size.
#[derive(Clone, Copy)]
pub struct Part<'a> {
    /// The picture so far.
    pub picture: &'a TextureView,
    /// Its red is above 0.1 where the chosen parts are.
    pub mask: &'a TextureView,
    /// Where surfaces face, as the geometry pass writes it.
    pub normals: &'a TextureView,
    /// What it looks like without anything around it.
    pub colors: &'a TextureView,
}

/// Draws over pictures.
pub struct ScreenEffects<'a> {
    device: Device,
    frame: FrameBuffer,
    pip_boy: Step<'a>,
    targets: Step<'a>,
    surface: Step<'a>,
    glow: Step<'a>,
    map: Step<'a>,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels.
    smooth: Sampler,
    /// Reads between pixels, and goes on with the other side of a texture beyond its border.
    repeated: Sampler,
    /// The same without reading between pixels.
    repeated_point: Sampler,
}

impl<'a> ScreenEffects<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const MAP: usize = 34;
        const PIP_BOY: usize = 99;
        const TARGETS: usize = 108;
        const SURFACE: usize = 109;
        const GLOW: usize = 110;
        let step = |group| Step::new(device, groups, group, SCREEN_FORMAT);
        let sampler = |filter, mipmap_filter, address_mode| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: address_mode,
                address_mode_v: address_mode,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter,
                ..SamplerDescriptor::default()
            })
        };
        let (nearest, linear) = (FilterMode::Nearest, FilterMode::Linear);
        let border = AddressMode::ClampToEdge;
        Ok(Self {
            device: device.clone(),
            frame: frame.clone(),
            pip_boy: step(PIP_BOY)?,
            targets: step(TARGETS)?,
            surface: step(SURFACE)?,
            glow: step(GLOW)?,
            map: step(MAP)?,
            point: sampler(nearest, MipmapFilterMode::Nearest, border),
            smooth: sampler(linear, MipmapFilterMode::Linear, border),
            repeated: sampler(linear, MipmapFilterMode::Linear, AddressMode::Repeat),
            repeated_point: sampler(nearest, MipmapFilterMode::Nearest, AddressMode::Repeat),
        })
    }

    /// Makes the screen of the Pip-Boy from a picture of its menu, by [`pip_boy`].
    ///
    /// `lines` is `Textures\AnimObjects\Pipboy\PipboyScan.dds` and `bar` `PipboyVScan.dds` beside it.
    ///
    /// # Errors
    ///
    /// If the shader needs something that it did not need in the game.
    pub fn draw_pip_boy(
        &self,
        commands: &mut CommandEncoder,
        menu: &Texture,
        [lines, bar]: [&TextureView; 2],
        constants: &[[f32; 4]; 4],
    ) -> Result<Texture> {
        let sources = [(0, &view(menu), &self.smooth), (1, lines, &self.repeated), (2, bar, &self.smooth)];
        self.run(commands, &self.pip_boy, menu.size(), constants, &sources)
    }

    /// Lets what one has chosen glow in a picture, by [`targets`].
    ///
    /// # Errors
    ///
    /// If the shader needs something that it did not need in the game.
    pub fn draw_targets(
        &self,
        commands: &mut CommandEncoder,
        picture: &Texture,
        Marked { mask, lines, bar }: &Marked<'_>,
        constants: &[[f32; 4]; 3],
    ) -> Result<Texture> {
        let point = &self.point;
        let sources = [(0, &view(picture), point), (1, mask, point), (2, lines, &self.repeated_point), (3, bar, point)];
        self.run(commands, &self.targets, picture.size(), constants, &sources)
    }

    /// Lets the chosen parts of a thing at a workbench glow, by [`parts`]. The image has only the thing.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw_parts(
        &self,
        commands: &mut CommandEncoder,
        size: [u32; 2],
        Part { picture, mask, normals, colors }: &Part<'_>,
        [surface, glow]: &[[[f32; 4]; 4]; 2],
    ) -> Result<Texture> {
        let [width, height] = size;
        let size = Extent3d { width, height, depth_or_array_layers: 1 };
        let point = &self.point;
        let sources = [(0, *picture, point), (1, *mask, point), (2, *normals, point), (3, *colors, point)];
        let chosen = self.run(commands, &self.surface, size, surface, &sources)?;
        let chosen = view(&chosen);
        let sources = [&sources[..], &[(4, &chosen, point)]].concat();
        self.run(commands, &self.glow, size, glow, &sources)
    }

    /// Draws the edges between light and dark in a picture of the surroundings, as the map on the Pip-Boy has them.
    ///
    /// # Errors
    ///
    /// If the shader needs something that it did not need in the game.
    pub fn draw_map(&self, commands: &mut CommandEncoder, picture: &Texture) -> Result<Texture> {
        let constant = map([picture.width(), picture.height()]);
        self.run(commands, &self.map, picture.size(), &[constant], &[(0, &view(picture), &self.point)])
    }

    fn run(
        &self,
        commands: &mut CommandEncoder,
        step: &Step<'_>,
        size: Extent3d,
        constants: &[[f32; 4]],
        sources: &[super::Source<'_>],
    ) -> Result<Texture> {
        let to = new_target(&self.device, size.width, size.height, SCREEN_FORMAT);
        let constants = constants.iter().copied().enumerate();
        step.run((&self.device, &self.frame, commands), &view(&to), constants, sources, &self.point)?;
        Ok(to)
    }
}
