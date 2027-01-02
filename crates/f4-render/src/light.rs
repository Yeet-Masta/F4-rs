//! Computes how much light falls on what the geometry pass has drawn, and what one sees then.

use f4_core::maths::Frustum;
use f4_formats::shader::{Shader, ShaderGroup};
use glam::{Mat4, Vec3};
use wgpu::*;

use crate::{
    FrameBuffer, View,
    depths::{depth_view, use_world_depths},
    frame::{linear, rows},
    geometry_pass::{Targets, new_target},
    resources::{Constants, Resources, group},
    screen_pass::{Area, ScreenPass, begin, resume},
    shader::{Error, Result},
    shadow_pass::{self, Caster, ShadowPass},
};
pub(crate) use lamps::CONE_WIDTH;
use lamps::LampPass;
pub use lamps::{Lamp, LampFeatures, LampShape, lamp};
pub use sun_shadows::SunPart;

pub mod brightness;
pub mod extra;
pub mod focus;
mod lamps;
pub mod reach;
mod sun_shadows;

/// A light that is so far away that it comes from the same direction everywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// Where its light goes, with length 1.
    pub direction: Vec3,
    /// Its color, as screens show it.
    pub color: Vec3,
    /// Its color on effects, such as smoke. Each weather has its own, and in rooms it is the other one.
    pub effect_color: Vec3,
    /// How strong it is.
    pub strength: f32,
    /// A factor for its strength from the look of the whole image (`IMGS`).
    pub image_strength: f32,
    /// How visible the glare is that it makes in a lens.
    pub glare: f32,
    /// How fast its color gets weaker in fog away from it.
    pub fog_power: f32,
    /// Whether things throw shadows.
    pub has_shadows: bool,
}

/// Light that comes from all sides, with colors as screens show them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ambient {
    /// The colors of the two sides along the x, y and z axes.
    pub sides: [[Vec3; 2]; 3],
}

/// All light in a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Lights {
    /// What shines on everything.
    pub sun: Sun,
    /// What comes from all sides.
    pub ambient: Ambient,
    /// What shines nearby.
    pub lamps: Vec<Lamp>,
    /// The pictures in front of lamps.
    pub masks: Vec<TextureView>,
}

impl Ambient {
    /// From a direction in the world, with 1 in the fourth place, to the color.
    fn matrix(&self) -> Mat4 {
        let [x, y, z] = self.sides.map(|[start, end]| ((end - start) * 0.5).extend(0.0));
        let sum: Vec3 = self.sides.as_flattened().iter().sum();
        Mat4::from_cols(x, y, z, (sum / 6.0).extend(1.0))
    }
}

/// The constants of a shader for the sun. The image has this many pixels.
pub fn sun(shader: &Shader, size: [u32; 2], view: &View, sun: &Sun, ambient: &Ambient) -> Vec<f32> {
    const DIRECTION: usize = 1;
    const COLOR: usize = 2;
    const AMBIENT: usize = 6;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    set_image(&mut constants, size);
    constants.set(DIRECTION, &(view.view * -sun.direction.extend(0.0)).to_array());
    let color = linear(sun.color) * sun.strength * sun.image_strength;
    constants.set(COLOR, &color.extend(0.0).to_array());
    constants.set_matrix(AMBIENT, ambient.matrix() * view.view.transpose());
    if sun.has_shadows {
        set_shadows(&mut constants, view, &sun.parts(view));
    }
    constants.values
}

/// What a shader for the sun knows about the images for its shadows.
fn set_shadows(constants: &mut Constants<'_>, view: &View, parts: &[SunPart; 2]) {
    const CHANGE: usize = 8;
    const PLACES: usize = 9;
    const PIXEL: usize = 10;
    const SEEN: usize = 11;
    const REACH: usize = 12;
    const PIXEL_SIZE: f32 = 1.0 / shadow_pass::SIZE as f32;
    let [near, far] = view.depths;
    let depth = |distance: f32| (distance * far - far * near) / (far - near) / distance;
    constants.set(CHANGE, &[depth(sun_shadows::FIRST_END), depth(sun_shadows::FIRST_END + sun_shadows::OVERLAP)]);
    let places = parts.map(|part| {
        let [x, y, z, _] = rows(part.lookup(view)).map(|row| row.to_array());
        [x, y, z]
    });
    constants.set(PLACES, places.as_flattened().as_flattened());
    constants.set(PIXEL, &[0.0, 0.0, PIXEL_SIZE, PIXEL_SIZE]);
    let seen = parts.map(|SunPart { frustum: Frustum { left, right, top, bottom, near, far, .. }, .. }| {
        [right - left, top - bottom, near, far]
    });
    constants.set(SEEN, seen.as_flattened());
    constants.set(REACH, &[sun_shadows::DISTANCE.powi(2)]);
}

/// What all shaders for light know about the image.
fn set_image(constants: &mut Constants<'_>, size: [u32; 2]) {
    const PIXEL: usize = 0;
    const RESOLUTION: usize = 15;
    constants.set(PIXEL, &size.map(|size| 1.0 / size as f32));
    // The game can draw into a part of the image only, when it is slow.
    constants.set(RESOLUTION, &[1.0, 1.0, 0.0, 0.0]);
}

/// The constants of a shader that puts all images together.
pub fn composite(shader: &Shader, size: [u32; 2], view: &View, sun: &Sun) -> Vec<f32> {
    const PIXEL: usize = 0;
    const DIRECTION: usize = 2;
    const COLOR: usize = 3;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    let [width, height] = size.map(|size| size as f32);
    constants.set(PIXEL, &[1.0 / width, 1.0 / height, width, height]);
    let direction = view.view * -sun.direction.extend(0.0);
    constants.set(DIRECTION, &direction.truncate().extend(sun.glare).to_array());
    constants.set(COLOR, &(linear(sun.color) * sun.strength).extend(sun.fog_power).to_array());
    constants.values
}

/// What the images after the geometry pass consist of.
pub const LIGHT_FORMAT: TextureFormat = TextureFormat::Rg11b10Ufloat;

/// The images for light, and the finished one.
pub struct LightTargets {
    /// Light that falls on things.
    pub light: Texture,
    /// Light that they reflect.
    pub reflection: Texture,
    /// What one sees. Its colors have no upper limit.
    pub image: Texture,
}

impl LightTargets {
    /// Makes images with this many pixels.
    pub fn new(device: &Device, width: u32, height: u32) -> Self {
        let image = || new_target(device, width, height, LIGHT_FORMAT);
        Self { light: image(), reflection: image(), image: image() }
    }
}

/// The place of the shaders for light among all groups.
const LIGHTS: usize = 9;

/// The shader with a number.
fn find<'a>(shaders: &'a [Shader<'a>], number: u32) -> Result<&'a Shader<'a>> {
    let found = shaders.iter().find(|shader| shader.number == number);
    found.ok_or_else(|| Error::Unsupported(format!("a package without the shader {number:#x}")))
}

/// Lights what the geometry pass has drawn: by the sun, by lamps, and from all sides.
pub struct LightPass<'a> {
    device: Device,
    frame: FrameBuffer,
    /// The sun without shadows, and with them.
    suns: [(&'a Shader<'a>, ScreenPass); 2],
    composite_shader: &'a Shader<'a>,
    lamps: LampPass<'a>,
    /// Prepares what throws shadows.
    pub shadows: ShadowPass<'a>,
    composite: ScreenPass,
    /// Reads a pixel as it is.
    point: Sampler,
    no_reflections: TextureView,
}

impl<'a> LightPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const COMPOSITES: usize = 10;
        /// The whole screen, a light with a direction, and light from all sides with it.
        const SUN: u32 = 0x201 | 1 << 17;
        /// The same with shadows, whose two images mix where they meet, and with their smoothest edges.
        const SUN_WITH_SHADOWS: u32 = 0x202 | 1 << 17 | 1 << 24 | 1 << 21;
        /// The whole image at once, with reflections of what is around, without decals.
        const COMPOSITE: u32 = 0x8 | 0x20 | 0x40;
        let pixel = |group: usize| groups.get(group).map_or(&[][..], |group| &group.pixel);
        let sun = |number| {
            let shader = find(pixel(LIGHTS), number)?;
            let pass = ScreenPass::new(device, shader, &[LIGHT_FORMAT; 2], Some(light_slot::DEPTH), Area::Things)?;
            Ok::<_, Error>((shader, pass))
        };
        let suns = [sun(SUN)?, sun(SUN_WITH_SHADOWS)?];
        let composite_shader = find(pixel(COMPOSITES), COMPOSITE)?;
        let composite =
            ScreenPass::new(device, composite_shader, &[LIGHT_FORMAT], Some(composite_slot::DEPTH), Area::Screen)?;
        let point = device.create_sampler(&SamplerDescriptor::default());
        let nothing = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        // New textures are black.
        let no_reflections = nothing.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::CubeArray),
            ..TextureViewDescriptor::default()
        });
        let (lamps, shadows) = (LampPass::new(device, groups), ShadowPass::new(device, groups)?);
        let (device, frame) = (device.clone(), frame.clone());
        Ok(Self { device, frame, suns, composite_shader, lamps, shadows, composite, point, no_reflections })
    }

    /// Draws the light and then the finished image. `casters` throw shadows.
    ///
    /// # Errors
    ///
    /// If a shader for it is missing or cannot be translated.
    pub fn draw<'casters>(
        &mut self,
        commands: &mut CommandEncoder,
        drawn: &Targets,
        lit: &LightTargets,
        view: &View,
        lights: &Lights,
        casters: impl IntoIterator<Item = &'casters Caster>,
    ) -> Result<()> {
        let casters: Vec<_> = casters.into_iter().collect();
        let Lights { sun, ambient, lamps, masks } = lights;
        let size = [lit.image.width(), lit.image.height()];
        let [color, normal, surroundings, material, own_light, _] = drawn.images.each_ref().map(view_of);
        let [light, reflection, image] = [&lit.light, &lit.reflection, &lit.image].map(view_of);
        let depth = depth_view(&drawn.depth);
        let sampler = |_| &self.point;
        if sun.has_shadows {
            self.shadows.draw_sun(&self.device, commands, &sun.parts(view), &casters);
        }

        let textures = [
            (light_slot::COLOR, &color),
            (light_slot::NORMAL, &normal),
            (light_slot::MATERIAL, &material),
            (light_slot::DEPTH, &depth),
        ];
        let with_shadows = [&textures[..], &[(light_slot::SHADOW, &self.shadows.image)]].concat();
        let (sun_shader, sun_pass) = &self.suns[usize::from(sun.has_shadows)];
        let constants = vec![(group::GEOMETRY, self::sun(sun_shader, size, view, sun, ambient))];
        let compare = self.lamps.compare.clone();
        let sampler_of_light = |slot| if slot == light_slot::SHADOW { &compare } else { &self.point };
        let of_sun = Resources { frame: &self.frame, constants, textures: &with_shadows, sampler: &sampler_of_light };
        let resources = Resources { constants: Vec::new(), textures: &textures, sampler: &sampler, ..of_sun };
        let stencil = view_of(&drawn.depth);
        let mut pass = begin(commands, &[&light, &reflection], Some(&stencil));
        use_world_depths(&mut pass, drawn.depth.size());
        sun_pass.draw(&self.device, &mut pass, None, &of_sun)?;
        for lamp in lamps.iter().filter(|lamp| lamp.shadow.is_none()) {
            self.lamps.draw(&self.device, &mut pass, &resources, (size, view), (lamp, masks))?;
        }
        drop(pass);
        // All lamps use the same images for their shadows, one after the other.
        let resources = Resources { constants: Vec::new(), textures: &with_shadows, ..resources };
        for lamp in lamps.iter().filter(|lamp| lamp.shadow.is_some() && lamp.is_near(view.position)) {
            self.shadows.draw(&self.device, commands, lamp, view.position, &casters);
            let mut pass = resume(commands, &[&light, &reflection], &stencil);
            use_world_depths(&mut pass, drawn.depth.size());
            self.lamps.draw(&self.device, &mut pass, &resources, (size, view), (lamp, masks))?;
        }

        let textures = [
            (composite_slot::COLOR, &color),
            (composite_slot::NORMAL, &normal),
            (composite_slot::SURROUNDINGS, &surroundings),
            (composite_slot::MATERIAL, &material),
            (composite_slot::OWN_LIGHT, &own_light),
            (composite_slot::LIGHT, &light),
            (composite_slot::REFLECTION, &reflection),
            (composite_slot::DEPTH, &depth),
            (composite_slot::REFLECTED, &self.no_reflections),
        ];
        let constants = vec![(group::GEOMETRY, composite(self.composite_shader, size, view, sun))];
        let resources = Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler };
        self.composite.draw(&self.device, &mut begin(commands, &[&image], None), None, &resources)
    }
}

/// Where shaders for light find which image.
mod light_slot {
    pub const COLOR: u32 = 0;
    pub const NORMAL: u32 = 1;
    pub const MATERIAL: u32 = 2;
    pub const DEPTH: u32 = 3;
    pub const SHADOW: u32 = 5;
    /// The picture in front of a lamp.
    pub const MASK: u32 = 7;
}

/// Where the last shader finds which image.
mod composite_slot {
    pub const COLOR: u32 = 0;
    pub const NORMAL: u32 = 1;
    pub const SURROUNDINGS: u32 = 2;
    pub const MATERIAL: u32 = 3;
    pub const OWN_LIGHT: u32 = 4;
    pub const LIGHT: u32 = 5;
    pub const REFLECTION: u32 = 6;
    pub const DEPTH: u32 = 7;
    /// What is around things, as cubes.
    pub const REFLECTED: u32 = 8;
}

fn view_of(texture: &Texture) -> TextureView {
    texture.create_view(&TextureViewDescriptor::default())
}
