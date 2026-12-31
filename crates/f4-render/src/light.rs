//! Computes how much light falls on what the geometry pass has drawn, and what one sees then.

use f4_formats::shader::{Shader, ShaderGroup};
use glam::{Mat4, Vec3};
use wgpu::*;

use crate::{
    FrameBuffer, View,
    frame::linear,
    geometry_pass::{Targets, new_target, use_world_depths},
    resources::{Constants, Resources, group},
    screen_pass::{Area, ScreenPass, begin},
    shader::{Error, Result},
};

/// A light that is so far away that it comes from the same direction everywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// Where its light goes, with length 1.
    pub direction: Vec3,
    /// Its color, as screens show it.
    pub color: Vec3,
    /// How strong it is.
    pub strength: f32,
    /// A factor for its strength from the look of the whole image (`IMAD`).
    pub image_strength: f32,
    /// How visible the glare is that it makes in a lens.
    pub glare: f32,
    /// How fast its color gets weaker in fog away from it.
    pub fog_power: f32,
}

/// A light that shines from one point in all directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// Where it is in the world.
    pub position: Vec3,
    /// How far its light goes.
    pub radius: f32,
    /// Its color, as screens show it.
    pub color: Vec3,
    /// How strong it is.
    pub strength: f32,
    /// How visible it is from the distance of the camera, from 0 to 1.
    pub fade: f32,
    /// How its light gets weaker: at a distance, from 0 to 1 at the radius, what is gone is the first number, and the second
    /// times the distance to the power of the third.
    pub falloff: [f32; 3],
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
}

impl Ambient {
    /// From a direction in the world, with 1 in the fourth place, to the color.
    fn matrix(&self) -> Mat4 {
        let [x, y, z] = self.sides.map(|[start, end]| ((end - start) * 0.5).extend(0.0));
        let sum: Vec3 = self.sides.as_flattened().iter().sum();
        Mat4::from_cols(x, y, z, (sum / 6.0).extend(1.0))
    }
}

/// The constants of a shader for the sun without shadows. The image has this many pixels.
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
    constants.values
}

/// The constants of a shader for a lamp without shadows. The image has this many pixels.
pub fn lamp(shader: &Shader, size: [u32; 2], view: &View, lamp: &Lamp) -> Vec<f32> {
    const PLACE: usize = 1;
    const COLOR: usize = 2;
    const FALLOFF: usize = 3;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    set_image(&mut constants, size);
    let place = view.view.transform_vector3(lamp.position - view.position);
    constants.set(PLACE, &place.extend(lamp.radius).to_array());
    constants.set(COLOR, &(linear(lamp.color) * lamp.fade * lamp.strength).extend(0.0).to_array());
    constants.set(FALLOFF, &lamp.falloff);
    constants.values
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

/// Lights what the geometry pass has drawn: by the sun and lamps without shadows, and from all sides.
pub struct LightPass<'a> {
    device: Device,
    frame: FrameBuffer,
    sun_shader: &'a Shader<'a>,
    lamp_shader: &'a Shader<'a>,
    composite_shader: &'a Shader<'a>,
    sun: ScreenPass,
    lamp: ScreenPass,
    composite: ScreenPass,
    /// Reads a pixel as it is.
    point: Sampler,
    no_reflections: TextureView,
}

impl<'a> LightPass<'a> {
    /// Takes the groups `DFLight` and `DFComposite` of the game's shaders.
    pub fn new(
        device: &Device,
        lights: &'a ShaderGroup<'a>,
        composites: &'a ShaderGroup<'a>,
        frame: &FrameBuffer,
    ) -> Result<Self> {
        /// The whole screen, a light with a direction, and light from all sides with it.
        const SUN: u32 = 0x201 | 1 << 17;
        const LAMP: u32 = 4;
        /// The whole image at once, with reflections of what is around, without decals.
        const COMPOSITE: u32 = 0x8 | 0x20 | 0x40;
        let find = |group: &'a ShaderGroup<'a>, number| {
            let found = group.pixel.iter().find(|shader| shader.number == number);
            found.ok_or_else(|| Error::Unsupported(format!("a package without the shader {number:#x}")))
        };
        let [sun_shader, lamp_shader] = [find(lights, SUN)?, find(lights, LAMP)?];
        let composite_shader = find(composites, COMPOSITE)?;
        let light = |shader, area| ScreenPass::new(device, shader, &[LIGHT_FORMAT; 2], light_slot::DEPTH, area);
        let (sun, lamp) = (light(sun_shader, Area::Things)?, light(lamp_shader, Area::Cube)?);
        let composite =
            ScreenPass::new(device, composite_shader, &[LIGHT_FORMAT], composite_slot::DEPTH, Area::Screen)?;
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
        let (device, frame) = (device.clone(), frame.clone());
        Ok(Self {
            device,
            frame,
            sun_shader,
            lamp_shader,
            composite_shader,
            sun,
            lamp,
            composite,
            point,
            no_reflections,
        })
    }

    /// Draws the light and then the finished image.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        drawn: &Targets,
        lit: &LightTargets,
        view: &View,
        lights: &Lights,
    ) -> Result<()> {
        let Lights { sun, ambient, lamps } = lights;
        let size = [lit.image.width(), lit.image.height()];
        let [color, normal, surroundings, material, own_light, _] = drawn.images.each_ref().map(view_of);
        let [light, reflection, image] = [&lit.light, &lit.reflection, &lit.image].map(view_of);
        let depth = drawn.depth.create_view(&TextureViewDescriptor {
            aspect: TextureAspect::DepthOnly,
            ..TextureViewDescriptor::default()
        });
        let sampler = |_| &self.point;

        let textures = [
            (light_slot::COLOR, &color),
            (light_slot::NORMAL, &normal),
            (light_slot::MATERIAL, &material),
            (light_slot::DEPTH, &depth),
        ];
        let constants = [Vec::new(), Vec::new(), self::sun(self.sun_shader, size, view, sun, ambient)];
        let resources = Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler };
        let mut pass = begin(commands, &[&light, &reflection], Some(&view_of(&drawn.depth)));
        use_world_depths(&mut pass, drawn.depth.size());
        self.sun.draw(&self.device, &mut pass, None, &resources)?;
        for lamp in lamps {
            let constants = [Vec::new(), Vec::new(), self::lamp(self.lamp_shader, size, view, lamp)];
            let place =
                Mat4::from_translation(lamp.position - view.position) * Mat4::from_scale(Vec3::splat(lamp.radius));
            let resources = Resources { constants, ..resources };
            self.lamp.draw(&self.device, &mut pass, Some(view.projection * view.view * place), &resources)?;
        }
        drop(pass);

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
        let constants = [Vec::new(), Vec::new(), composite(self.composite_shader, size, view, sun)];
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
