//! Draws water, and what is under it as one sees it through the water.

use std::collections::HashMap;

use bitflags::bitflags;
use f4_core::maths::Transform;
use f4_formats::{
    nif::shape::{VertexLayout, VertexPart},
    shader::{Shader, ShaderGroup},
};
use glam::{Vec2, Vec3, Vec4};
use wgpu::*;

use crate::{
    FrameBuffer, View,
    blend::BlendMode,
    depths::{DEPTH_FORMAT, NEARER_OR_SAME, depth_view},
    frame::{linear, rows},
    geometry_pass::{TARGET_FORMATS, Targets},
    layer::{Layer, bound, distance, draw_layers, near_lamps},
    light::{LIGHT_FORMAT, Lamp, Lights, Sun},
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pose},
    resources::{Constants, Resources, group},
    shader::{Error, Program, Result, translate_for_picture},
    surface::matrix,
};

bitflags! {
    /// What the game's shaders for water do. Their numbers have these bits.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Technique: u32 {
        /// Its corners have colors.
        const VERTEX_COLORS = 1;
        /// Its corners have places in textures.
        const TEXTURE_COORDINATES = 2;
        /// It reflects.
        const REFLECTIONS = 4;
        /// One sees through it, and its waves bend what is behind it.
        const REFRACTIONS = 8;
        /// What is behind it says how deep it is.
        const DEPTH = 0x10;
        /// It is in a room, where it does not reflect the sky.
        const ROOM = 0x20;
        /// The colors of its corners say how deep it is.
        const DEPTH_IN_COLORS = 0x80;
    }
}

bitflags! {
    /// What a mesh file says about its water.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct WaterFlags: u32 {
        /// It is beyond the loaded cells. One sees nothing under it.
        const DISTANT = 2;
        /// What is behind it says how deep it is.
        const DEPTH = 4;
        /// It reflects.
        const REFLECTIONS = 0x40;
        /// One sees through it.
        const REFRACTIONS = 0x80;
        /// Its waves go by the places that the mesh has in textures, and not by those in the world. Its corners have
        /// colors.
        const OWN_COORDINATES = 0x100;
        /// The colors of its corners say how deep it is.
        const DEPTH_IN_COLORS = 0x200;
    }
}

impl Technique {
    /// How the game draws water that one sees from above.
    ///
    /// This is without what the picture itself reflects in water (`bScreenSpaceReflections`), and without the rings of
    /// what falls into it.
    pub fn new(flags: WaterFlags, layout: VertexLayout, is_in_room: bool) -> Self {
        let mut technique = Self::empty();
        let has = |flag| flags.contains(flag);
        technique.set(Self::VERTEX_COLORS, flags.intersects(WaterFlags::OWN_COORDINATES | WaterFlags::DEPTH_IN_COLORS));
        technique.set(Self::TEXTURE_COORDINATES, layout.offset(VertexPart::Texture).is_some());
        technique.set(Self::REFLECTIONS, has(WaterFlags::REFLECTIONS));
        technique.set(Self::REFRACTIONS, has(WaterFlags::REFRACTIONS));
        technique.set(Self::DEPTH, has(WaterFlags::DEPTH));
        technique.set(Self::ROOM, is_in_room);
        technique.set(Self::DEPTH_IN_COLORS, has(WaterFlags::DEPTH_IN_COLORS));
        technique
    }

    /// The number of the shader for a part of water like this.
    pub fn number(self, part: Part) -> u32 {
        const KIND: u32 = 13;
        const MARK: u32 = 9;
        const TINT: u32 = 12;
        const DISTANT: u32 = 8;
        let colors = self & Self::VERTEX_COLORS;
        match part {
            Part::Mark => MARK << KIND,
            Part::Tint => (colors | Self::DEPTH).bits() | TINT << KIND,
            Part::Surface => self.bits(),
            Part::Distant => (self & Self::REFLECTIONS).bits() | DISTANT << KIND,
            Part::Shine(lamps) => (colors | Self::TEXTURE_COORDINATES).bits() | (lamps as u32) << KIND,
        }
    }
}

/// What the game draws one after the other for water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Marks where it covers something, as its waves only bend that.
    Mark,
    /// The color that things under it get, by how deep they are.
    Tint,
    /// Its surface.
    Surface,
    /// The surface of water beyond the loaded cells, which is all there is of it.
    Distant,
    /// What it reflects of so many lamps.
    Shine(usize),
}

/// How water looks. All colors are as shaders compute with them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Its color where it is shallow, and how small the sparkles of the sun are.
    pub shallow: Vec4,
    /// Its color where it is deep, and how bright the reflection of the sun is.
    pub deep: Vec4,
    /// The color of deep water far away, and how much it reflects.
    pub far: Vec4,
    /// What it reflects: the sky at the horizon, above that, and at the top.
    pub reflected: [Vec4; 3],
    /// The color of light dirt, and how much dirt is in it.
    pub light_silt: Vec4,
    /// The color of dark dirt.
    pub dark_silt: Vec4,
    /// How small the reflection of the sun is, how much it reflects, how much it hides, and a number that is always the
    /// same.
    pub surface: Vec4,
    /// Four numbers for its surface and depth.
    ///
    /// Where waves end, a number that is always the same, how bright the sparkles of the sun are, and how deep it is
    /// where it has the colors of deep water.
    pub distances: Vec4,
    /// Four numbers for its waves.
    ///
    /// How much weaker the effects on its surface are far away, how strong its waves are, and how much weaker they are
    /// where it is shallow and where it is deep.
    pub waves: Vec4,
    /// Where it stops to look shallow and where it begins to look deep, and how much it hides in both.
    pub alpha: Vec4,
    /// Four numbers for its colors and reflections.
    ///
    /// Where its shallow color stops and where its deep color begins, how much less it reflects if one looks straight
    /// down, and how small the reflections of lamps are.
    pub colors: Vec4,
    /// How high the waves of each layer are, and how much rings on it are held back.
    pub amplitudes: Vec4,
    /// How large the texture of each layer of waves is.
    pub scales: Vec3,
    /// How far each layer of waves has moved.
    pub offsets: [Vec2; 3],
}

/// The constants of the shader for pixels for the picture and the sun.
pub fn technique(pixel: &Shader<'_>, sun: &Sun, view: &View, [width, height]: [u32; 2]) -> Vec<f32> {
    const TO_SUN: usize = 13;
    const SUN_COLOR: usize = 14;
    const PICTURE: usize = 23;
    let mut constants = Constants::new(pixel, group::TECHNIQUE);
    constants.set(PICTURE, &[1.0 / width as f32, 1.0 / height as f32, 1.0, 1.0]);
    let to_sun = view.view.transform_vector3(-sun.direction);
    constants.set(TO_SUN, &to_sun.extend(sun.glare).to_array());
    constants.set(SUN_COLOR, &(linear(sun.color) * sun.strength).extend(sun.fog_power).to_array());
    constants.values
}

/// The constants of the shaders for corners and for pixels for the look.
pub fn material([vertex, pixel]: [&Shader<'_>; 2], look: &Look) -> [Vec<f32>; 2] {
    const OFFSETS: usize = 4;
    const LAST_OFFSET: usize = 5;
    const SCALES: usize = 6;
    let mut of_corners = Constants::new(vertex, group::MATERIAL);
    let [first, second, third] = look.offsets.map(|offset| offset.to_array());
    of_corners.set(OFFSETS, [first, second].as_flattened());
    of_corners.set(LAST_OFFSET, &third);
    of_corners.set(SCALES, &look.scales.to_array());
    let mut of_pixels = Constants::new(pixel, group::MATERIAL);
    let [horizon, lower, upper] = look.reflected;
    for (constant, values) in [
        (1, look.shallow),
        (2, look.deep),
        (3, look.far),
        (4, horizon),
        (5, lower),
        (6, upper),
        (7, look.light_silt),
        (8, look.dark_silt),
        (12, look.surface),
        (18, look.distances),
        (19, look.waves),
        (20, look.alpha),
        (21, look.colors),
        (22, look.amplitudes),
    ] {
        of_pixels.set(constant, &values.to_array());
    }
    [of_corners.values, of_pixels.values]
}

/// The constants of the shaders for corners and for pixels for the place, and for the lamps that it reflects.
pub fn geometry(
    [vertex, pixel]: [&Shader<'_>; 2],
    has_own_coordinates: bool,
    place: &Transform,
    view: &View,
    lamps: &[Lamp],
) -> [Vec<f32>; 2] {
    const PLACE_IN_PICTURE: usize = 0;
    const WORLD: usize = 1;
    const OWN_COORDINATES: usize = 3;
    const PLANE: usize = 10;
    const PROJECTION: usize = 11;
    const LAMP_COUNT: usize = 15;
    const LAMP_PLACES: usize = 16;
    const LAMP_COLORS: usize = 17;
    let mut of_corners = Constants::new(vertex, group::GEOMETRY);
    let world = matrix(&Transform { translation: place.translation - view.position, ..*place });
    of_corners.set_matrix(PLACE_IN_PICTURE, view.combined() * world);
    let [x, y, z, _] = rows(world).map(|row| row.to_array());
    of_corners.set(WORLD, [x, y, z].as_flattened());
    of_corners.set(OWN_COORDINATES, &[f32::from(u8::from(has_own_coordinates))]);

    let mut of_pixels = Constants::new(pixel, group::GEOMETRY);
    let normal = place.rotation.z_axis;
    of_pixels.set(PLANE, &normal.extend(normal.dot(view.position - place.translation)).to_array());
    of_pixels.set(PROJECTION, &[view.projection.x_axis.x, view.projection.y_axis.y]);
    if !lamps.is_empty() {
        of_pixels.set(LAMP_COUNT, &[lamps.len() as f32]);
        let places: Vec<_> = lamps.iter().map(|lamp| lamp.position.extend(lamp.radius).to_array()).collect();
        of_pixels.set(LAMP_PLACES, places.as_flattened());
        let color = |lamp: &Lamp| {
            // The original leaves what was in the buffer before in the places of those that do not shine on water.
            let strength = if lamp.shines_on_water { lamp.strength * lamp.fade } else { 0.0 };
            (linear(lamp.color) * strength).extend(0.0).to_array()
        };
        let colors: Vec<_> = lamps.iter().map(color).collect();
        of_pixels.set(LAMP_COLORS, colors.as_flattened());
    }
    [of_corners.values, of_pixels.values]
}

/// Where the shaders want what is not a texture of waves.
mod slot {
    pub const IMAGE: u32 = 1;
    pub const DEPTH: u32 = 7;
    pub const MARKS: u32 = 11;
}

/// All about water that there is besides its mesh.
pub struct Material<'a> {
    /// How it looks.
    pub look: &'a Look,
    /// What the mesh says about it.
    pub flags: WaterFlags,
    /// Whether it is in a room.
    pub is_in_room: bool,
    /// The textures of its three layers of waves, which say where its surface faces.
    pub waves: [&'a TextureView; 3],
}

/// Water that is ready to be drawn.
pub struct Water<'a> {
    /// Nothing if it is distant, and the same for the tint.
    mark: Option<Layer<'a>>,
    tint: Option<Layer<'a>>,
    surface: Layer<'a>,
    shine: Option<Layer<'a>>,
}

/// The number of the image of a [`Targets`] with marks for sorts of things. Water has its own.
const MARKS: usize = 3;

/// Prepares and draws water.
pub struct WaterPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(u32, u64), Pipeline>,
    frame: FrameBuffer,
    repeated: Sampler,
    clamped: Sampler,
    sharp: Sampler,
    /// What one sees through the surface.
    behind: Texture,
}

/// An image that another one can be copied into.
fn copy_target(device: &Device, image: &Texture) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: None,
        size: image.size(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: image.format(),
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

impl<'a> WaterPass<'a> {
    /// The most lamps that water reflects.
    pub const LAMPS: usize = 6;

    /// Takes all groups of the game's shaders, and an image like those that water will be drawn into.
    ///
    /// # Errors
    ///
    /// If there are no shaders for water.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer, image: &Texture) -> Result<Self> {
        const WATER: usize = 7;
        let group = groups.get(WATER).ok_or_else(|| Error::Unsupported("a package without water".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let sampler = |mode, filter, anisotropy_clamp| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: if anisotropy_clamp > 1 { MipmapFilterMode::Linear } else { MipmapFilterMode::Nearest },
                anisotropy_clamp,
                ..SamplerDescriptor::default()
            })
        };
        Ok(Self {
            device: device.clone(),
            shaders: [numbered(&group.vertex), numbered(&group.pixel)],
            pipelines: HashMap::new(),
            frame: frame.clone(),
            repeated: sampler(AddressMode::Repeat, FilterMode::Linear, 16),
            clamped: sampler(AddressMode::ClampToEdge, FilterMode::Linear, 1),
            sharp: sampler(AddressMode::ClampToEdge, FilterMode::Nearest, 1),
            behind: copy_target(device, image),
        })
    }

    /// Changes the size to that of another image that water will be drawn into.
    pub fn resize(&mut self, image: &Texture) {
        self.behind = copy_target(&self.device, image);
    }

    /// Prepares water to be drawn. `targets` are the images with what is under it.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        material: &Material<'_>,
        place: &Transform,
        (view, lights): (&View, &Lights),
        targets: &Targets,
    ) -> Result<Water<'mesh>> {
        let technique = Technique::new(material.flags, mesh.layout, material.is_in_room);
        let bound = bound(mesh, Pose { place, bones: &[] });
        let scene = Scene { material, place, view, sun: &lights.sun, targets };
        let distance = Some(distance(view, bound));
        let mut layer = |part, lamps: &[Lamp]| -> Result<_> {
            let drawing = self.drawing(technique, part, mesh.layout, &scene, lamps)?;
            Ok(drawing.map(|drawing| Layer { drawing, mesh, distance }))
        };
        let missing = || Error::Unsupported(format!("water with {technique:?}"));
        if material.flags.contains(WaterFlags::DISTANT) {
            let surface = layer(Part::Distant, &[])?.ok_or_else(missing)?;
            return Ok(Water { mark: None, tint: None, surface, shine: None });
        }
        let mut lamps = near_lamps(&lights.lamps, bound);
        lamps.truncate(Self::LAMPS);
        Ok(Water {
            mark: Some(layer(Part::Mark, &[])?.ok_or_else(missing)?),
            tint: Some(layer(Part::Tint, &[])?.ok_or_else(missing)?),
            surface: layer(Part::Surface, &[])?.ok_or_else(missing)?,
            // The game has no shader for some numbers of lamps if corners have colors, and then draws nothing either.
            shine: if lamps.is_empty() { None } else { layer(Part::Shine(lamps.len()), &lamps)? },
        })
    }

    /// Marks what is under water and gives it the color of the water, before there is a sky.
    pub fn draw_below(&self, commands: &mut CommandEncoder, image: &Texture, targets: &Targets, waters: &[Water<'_>]) {
        draw_layers(
            commands,
            &targets.images[MARKS],
            &targets.depth,
            waters.iter().filter_map(|water| water.mark.as_ref()),
        );
        draw_layers(commands, image, &targets.depth, waters.iter().filter_map(|water| water.tint.as_ref()));
    }

    /// Draws the surface of water over what is in `image`, and what it reflects of lamps.
    pub fn draw_surface(&self, commands: &mut CommandEncoder, image: &Texture, depth: &Texture, waters: &[Water<'_>]) {
        if waters.is_empty() {
            return;
        }
        commands.copy_texture_to_texture(image.as_image_copy(), self.behind.as_image_copy(), image.size());
        draw_layers(commands, image, depth, waters.iter().map(|water| &water.surface));
        draw_layers(commands, image, depth, waters.iter().filter_map(|water| water.shine.as_ref()));
    }

    /// Nothing if the game does not have such a shader.
    fn drawing(
        &mut self,
        technique: Technique,
        part: Part,
        layout: VertexLayout,
        scene: &Scene<'_>,
        lamps: &[Lamp],
    ) -> Result<Option<Drawing>> {
        const WAVES: u32 = 4;
        let &Scene { material: of_water, place, view, sun, targets } = scene;
        let number = technique.number(part);
        let [Some(vertex), Some(pixel)] = self.shaders.each_ref().map(|known| known.get(&number).copied()) else {
            return Ok(None);
        };
        let shaders = [vertex, pixel];
        let Pipeline { pipeline, layouts, translations } = self.pipeline(number, part, shaders, layout)?;
        let depth = depth_view(&targets.depth);
        let [image, marks] =
            [&self.behind, &targets.images[MARKS]].map(|image| image.create_view(&TextureViewDescriptor::default()));
        let others = [(slot::IMAGE, &image), (slot::DEPTH, &depth), (slot::MARKS, &marks)];
        let textures: Vec<_> = (WAVES..).zip(of_water.waves).chain(others).collect();
        let sampler = |slot| match slot {
            slot::IMAGE => &self.clamped,
            slot::DEPTH | slot::MARKS => &self.sharp,
            _ => &self.repeated,
        };
        let [corner_material, pixel_material] = material(shaders, of_water.look);
        let has_own_coordinates = of_water.flags.contains(WaterFlags::OWN_COORDINATES);
        let [corner_place, pixel_place] = geometry(shaders, has_own_coordinates, place, view, lamps);
        let size = [self.behind.width(), self.behind.height()];
        let of_corners = vec![(group::MATERIAL, corner_material), (group::GEOMETRY, corner_place)];
        let of_pixels = vec![
            (group::TECHNIQUE, self::technique(pixel, sun, view, size)),
            (group::MATERIAL, pixel_material),
            (group::GEOMETRY, pixel_place),
        ];
        let groups =
            [of_corners, of_pixels].into_iter().zip(layouts.iter().zip(&translations)).map(|(constants, to)| {
                let resources = Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler };
                resources.bind(&self.device, to.0, to.1)
            });
        Ok(Some(Drawing { pipeline, groups: groups.collect::<Result<_>>()? }))
    }

    fn pipeline(
        &mut self,
        number: u32,
        part: Part,
        shaders: [&Shader<'_>; 2],
        layout: VertexLayout,
    ) -> Result<Pipeline> {
        let key = (number, layout.bits);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline.clone());
        }
        let [vertex, pixel] = [Program::read(shaders[0].code)?, Program::read(shaders[1].code)?];
        let translations = vec![
            translate_for_picture(&vertex, pixel.flat_inputs(), None)?,
            translate_for_picture(&pixel, 0, Some(slot::DEPTH))?,
        ];
        let (format, blend, write_mask) = match part {
            Part::Mark => (TARGET_FORMATS[MARKS], BlendMode::Off, ColorWrites::ALPHA),
            Part::Tint => (LIGHT_FORMAT, BlendMode::Standard, ColorWrites::ALL),
            Part::Surface | Part::Distant => (LIGHT_FORMAT, BlendMode::Off, ColorWrites::ALL),
            Part::Shine(_) => (LIGHT_FORMAT, BlendMode::Additive, ColorWrites::ALL),
        };
        let state = PipelineState {
            layout,
            two_sided: true,
            targets: &[ColorTargetState { format, blend: blend.state(), write_mask }],
            depth: DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(NEARER_OR_SAME),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            },
            depth_slot: Some(slot::DEPTH),
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}

/// Water with all that is around it.
struct Scene<'a> {
    material: &'a Material<'a>,
    place: &'a Transform,
    view: &'a View,
    sun: &'a Sun,
    targets: &'a Targets,
}
