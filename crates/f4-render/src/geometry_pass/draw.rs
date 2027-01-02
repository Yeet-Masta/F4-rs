//! Draws things into the images of the geometry pass.

use std::{array, collections::HashMap};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::Tiling,
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
    texture as image,
};
use wgpu::*;

use super::{
    Technique,
    depth::{self, DepthPass},
    far::FarLand,
    technique::is_decal,
};
use crate::{
    Features, View,
    blend::BlendMode,
    camera::sees,
    grass::Patch,
    layer::seen_bound,
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pipelines, Pose},
    resources::{FrameBuffer, Resources, group},
    shader::{BONES, Error, Program, Result, translate},
    surface::{Look, bone_matrices, pixel_geometry, vertex_geometry, vertex_material},
    texture::upload,
};

/// What the images of the pass consist of: color, normal, environment, material, own light, and movement since the
/// last frame.
pub const TARGET_FORMATS: [TextureFormat; 6] = [
    TextureFormat::Rgba8UnormSrgb,
    TextureFormat::Rg16Unorm,
    TextureFormat::Rgba8Unorm,
    TextureFormat::Rgba8Unorm,
    TextureFormat::Rgba8UnormSrgb,
    TextureFormat::Rg16Float,
];
pub(crate) const DEPTH_FORMAT: TextureFormat = TextureFormat::Depth24PlusStencil8;

/// The images that the pass draws into.
pub struct Targets {
    /// One for each of [`TARGET_FORMATS`].
    pub images: [Texture; 6],
    /// How far away things are.
    pub depth: Texture,
}

impl Targets {
    /// Makes images with this many pixels.
    pub fn new(device: &Device, width: u32, height: u32) -> Self {
        let image = |format| new_target(device, width, height, format);
        Self { images: TARGET_FORMATS.map(image), depth: image(DEPTH_FORMAT) }
    }
}

/// Sets that what is drawn has the depths of the world. The rest from 0 to 0.01 is for what the player sees of themselves,
/// which is in front of everything. Later passes tell the two apart by this.
pub(crate) fn use_world_depths(pass: &mut RenderPass<'_>, size: Extent3d) {
    pass.set_viewport(0.0, 0.0, size.width as f32, size.height as f32, 0.01, 1.0);
}

/// The depth of what is drawn, for shaders.
pub(crate) fn depth_view(depth: &Texture) -> TextureView {
    depth.create_view(&TextureViewDescriptor { aspect: TextureAspect::DepthOnly, ..TextureViewDescriptor::default() })
}

/// An image that is drawn into, and read by later passes.
pub(crate) fn new_target(device: &Device, width: u32, height: u32, format: TextureFormat) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// What a texture is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Colors.
    Diffuse,
    /// Where the surface faces.
    Normal,
    /// Strength of reflections and smoothness.
    SmoothSpecular,
    /// Its own light.
    Glow,
    /// Colors for the values of the diffuse texture.
    Palette,
    /// Colors of one of up to four sorts of ground. The first one is below the others.
    GroundDiffuse(u8),
    /// Where that sort of ground faces.
    GroundNormal(u8),
    /// Strength of its reflections and smoothness.
    GroundSmoothSpecular(u8),
    /// Spots that make distant land less even.
    DistantNoise,
    /// Where small parts of distant land face.
    DistantDetail,
}

impl Slot {
    /// The number that the pass's shaders have for it.
    pub(crate) fn number(self) -> u32 {
        match self {
            Self::Diffuse => 0,
            Self::Normal => 1,
            Self::SmoothSpecular => 2,
            Self::Glow => 3,
            Self::Palette => 5,
            Self::GroundDiffuse(ground) => ground.into(),
            Self::GroundNormal(ground) => 4 + u32::from(ground),
            Self::GroundSmoothSpecular(ground) => 8 + u32::from(ground),
            Self::DistantNoise => 13,
            // Distant land never fades, so this is free.
            Self::DistantDetail => FADING_SLOT,
        }
    }

    /// Whether the texture has colors, which graphics cards must convert.
    pub fn has_colors(self) -> bool {
        matches!(self, Self::Diffuse | Self::Palette | Self::GroundDiffuse(_))
    }

    /// The one pixel that is there instead if a material names no texture, or one that cannot be read.
    pub fn substitute(self) -> image::Texture {
        /// Blue, green, red and how solid it is.
        const PURPLE: [u8; 4] = [255, 0, 128, 255];
        const FLAT: [u8; 4] = [255, 128, 128, 255];
        const WHITE: [u8; 4] = [255; 4];
        let color = match self {
            Self::Diffuse | Self::Palette | Self::GroundDiffuse(_) => PURPLE,
            // The original has the same for the spots.
            Self::Normal | Self::Glow | Self::GroundNormal(_) | Self::DistantNoise | Self::DistantDetail => FLAT,
            Self::SmoothSpecular | Self::GroundSmoothSpecular(_) => WHITE,
        };
        image::Texture { width: 1, height: 1, levels: 1, sides: 1, format: image::Format::Bgra8, data: color.to_vec() }
    }
}

/// The place of the pattern for what fades.
const FADING_SLOT: u32 = 15;
/// The place of a texture of an effect that leaves out pixels. No effect is there yet, and then shaders do not read it.
const EFFECT_MASK_SLOT: u32 = 12;

/// Says for a square of 4 by 4 pixels how solid something must be so that it covers each. This is the usual pattern of
/// an ordered dither, as in the game's `CreateDefaultTextures`.
fn fading_pattern(device: &Device, queue: &Queue) -> TextureView {
    const SIZE: u32 = 4;
    let pixels = (0..SIZE * SIZE).flat_map(|place| {
        let (x, y) = (place % SIZE, place / SIZE);
        // Each bit of the place decides about half of what is left.
        let order = (0..2).fold(0, |order, bit| {
            let [x, y] = [x, y].map(|part| part >> bit & 1);
            order * 4 + (x ^ y) * 2 + y
        });
        [(order * 17) as u8; 4]
    });
    let data = pixels.collect();
    let pattern = image::Texture { width: SIZE, height: SIZE, levels: 1, sides: 1, format: image::Format::Bgra8, data };
    upload(device, queue, &pattern, false)
}

/// All about the surface of an object.
pub struct Material<'a> {
    /// Which shaders to use.
    pub technique: Technique,
    /// How it looks.
    pub look: &'a Look,
    /// Its textures. The technique decides which it needs.
    pub textures: &'a [(Slot, &'a TextureView)],
    /// What is past the edges of its textures.
    pub tiling: Tiling,
    /// Whether it is seen from behind too.
    pub two_sided: bool,
}

/// Brings what is on another surface a little closer, so that it is in front of that one.
pub(crate) const DECAL_BIAS: DepthBiasState = DepthBiasState { constant: -3, slope_scale: -0.4, clamp: 0.0 };

/// What there is to decide about drawing something, besides the technique.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Mode {
    two_sided: bool,
    is_decal: bool,
    /// How its color mixes, and then the rest of what the images have.
    blend: [BlendMode; 2],
    /// Whether it changes the last part of what the images have.
    writes_alpha: bool,
}

impl Mode {
    fn new(technique: Technique, look: &Look, two_sided: bool) -> Self {
        let blend = if look.features.contains(Features::WEAPON_BLOOD) {
            [BlendMode::Multiplied, BlendMode::Standard]
        } else if technique.contains(Technique::MASK) && !technique.contains(Technique::LANDSCAPE) {
            [BlendMode::Off; 2]
        } else {
            [BlendMode::new(look.blend, look.alpha); 2]
        };
        let is_blended_hair = technique.contains(Technique::HAIR) && look.blend.is_some();
        Self {
            two_sided,
            is_decal: is_decal(look.features, look.blend),
            blend,
            writes_alpha: !technique.contains(Technique::BLEND) || is_blended_hair,
        }
    }

    fn targets(self) -> [ColorTargetState; 6] {
        let write_mask = if self.writes_alpha { ColorWrites::ALL } else { ColorWrites::COLOR };
        let blend = self.blend.map(BlendMode::state);
        array::from_fn(|image| ColorTargetState {
            format: TARGET_FORMATS[image],
            blend: blend[usize::from(image > 0)],
            write_mask,
        })
    }

    fn bias(self) -> DepthBiasState {
        if self.is_decal { DECAL_BIAS } else { DepthBiasState::default() }
    }
}

/// When something is drawn. What is on or behind it must be there first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Solid,
    /// It is on the surface of something else, and hides it.
    OnSurface,
    /// It mixes with what is behind it.
    Mixed,
}

/// Something that is ready to be drawn.
pub struct Object<'a> {
    /// What draws its depth, if that comes first.
    pub(crate) depth: Option<Drawing>,
    pub(crate) drawing: Drawing,
    pub(crate) mesh: &'a Mesh,
    /// The plants to draw it for. Empty if it is no grass.
    pub(crate) patches: Vec<&'a Patch>,
    pub(crate) stage: Stage,
    /// The sphere around it.
    pub(crate) bound: Sphere,
}

/// Draws solid things.
pub struct GeometryPass<'a> {
    pub(super) device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: Pipelines<(Technique, u64, Mode)>,
    depth: DepthPass,
    /// What does not change during a frame.
    frame: FrameBuffer,
    palette_sampler: Sampler,
    /// Which pixels are left out of what fades.
    fading: TextureView,
    pub(super) far: FarLand<'a>,
}

impl<'a> GeometryPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, queue: &Queue, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const COLORS: usize = 8;
        const DEPTH: usize = 177;
        const DEPTH_WITH_HOLES: usize = 178;
        let group = |number| {
            groups.get(number).ok_or_else(|| Error::Unsupported(format!("a package without the group {number}")))
        };
        let shaders = group(COLORS)?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let palette_sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..SamplerDescriptor::default()
        });
        frame.write_with(queue);
        Ok(Self {
            device: device.clone(),
            depth: DepthPass::new(device, [group(DEPTH)?, group(DEPTH_WITH_HOLES)?])?,
            shaders: [numbered(&shaders.vertex), numbered(&shaders.pixel)],
            pipelines: Pipelines::default(),
            frame: frame.clone(),
            palette_sampler,
            fading: fading_pattern(device, queue),
            far: FarLand::default(),
        })
    }

    /// The same pass for another thread, which prepares things near the player there. Shaders that one of them has made
    /// ready, both have.
    #[must_use]
    pub fn beside(&self) -> Self {
        Self {
            device: self.device.clone(),
            shaders: self.shaders.clone(),
            pipelines: self.pipelines.clone(),
            depth: self.depth.clone(),
            frame: self.frame.clone(),
            palette_sampler: self.palette_sampler.clone(),
            fading: self.fading.clone(),
            // What is far away changes with the camera, and only the first one is told.
            far: FarLand::default(),
        }
    }

    /// Prepares an object to be drawn as it is now, and as it was in the last frame.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it, or one that needs something that is not there.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        material: &Material<'_>,
        [now, before]: [Pose<'_>; 2],
    ) -> Result<Object<'mesh>> {
        let [vertex, _] = self.shaders(material.technique)?;
        let [bones_before, bones_now] = BONES;
        let of_corners = vec![
            (group::GEOMETRY, vertex_geometry(vertex, now.place, before.place)),
            (bones_before, bone_matrices(before.bones)),
            (bones_now, bone_matrices(now.bones)),
        ];
        self.prepare_with(mesh, material, (now.place, seen_bound(mesh, now)), of_corners, Vec::new())
    }

    /// Prepares an object with the constants for its corners that depend on where it is, and with others that can still
    /// change.
    pub(super) fn prepare_with<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        material: &Material<'_>,
        (place, bound): (&Transform, Sphere),
        mut of_corners: Vec<(u32, Vec<f32>)>,
        mut shared: Vec<(u32, Buffer)>,
    ) -> Result<Object<'mesh>> {
        let &Material { technique, look, .. } = material;
        let shaders = self.shaders(technique)?;
        let [vertex, pixel] = shaders;
        let mode = Mode::new(technique, look, material.two_sided);
        let mut shared_by_pixels = Vec::new();
        if technique.contains(Technique::DISTANT_LAND) {
            let [for_corners, for_pixels] = self.far.buffers(&self.device, technique, shaders);
            shared.push((group::TECHNIQUE, for_corners));
            shared_by_pixels.push((group::TECHNIQUE, for_pixels));
        }
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, technique, mode)?;
        let sampler = self.frame.sampler(&self.device, material.tiling);
        let repeated = self.frame.sampler(&self.device, Tiling { u: true, v: true });
        let has = |wanted: Slot| material.textures.iter().any(|(slot, _)| *slot == wanted);
        let [has_palette, is_far_land] = [Slot::Palette, Slot::DistantNoise].map(has);
        let sampler = |slot| {
            if has_palette && slot == Slot::Palette.number() {
                &self.palette_sampler
            } else if is_far_land && [Slot::DistantNoise, Slot::DistantDetail].map(Slot::number).contains(&slot) {
                &repeated
            } else {
                &sampler
            }
        };
        // The first texture for a slot counts.
        let textures = material.textures.iter().map(|&(slot, texture)| (slot.number(), texture));
        let textures: Vec<_> =
            textures.chain([FADING_SLOT, EFFECT_MASK_SLOT].map(|slot| (slot, &self.fading))).collect();
        let resources = Resources { frame: &self.frame, constants: Vec::new(), textures: &textures, sampler: &sampler };
        let bind = |stage: usize, constants, shared: &[(u32, Buffer)]| {
            let shared: Vec<_> = shared.iter().map(|(slot, buffer)| (*slot, buffer)).collect();
            let resources = Resources { constants, ..resources };
            resources.bind_with(&shared, &self.device, &layouts[stage], &translations[stage])
        };
        of_corners.push((group::MATERIAL, vertex_material(vertex, look)));
        // The world gets wet only with the weather.
        let of_pixels = vec![(group::GEOMETRY, pixel_geometry(pixel, technique, look, false))];
        let groups = vec![bind(0, of_corners, &shared)?, bind(1, of_pixels, &shared_by_pixels)?];
        let depth = depth::is_first(technique)
            .then(|| self.depth.prepare(mesh, technique, (mode.two_sided, mode.bias()), look, place, resources))
            .transpose()?;
        let stage = match mode.is_decal {
            _ if technique.contains(Technique::BLEND) => Stage::Mixed,
            true => Stage::OnSurface,
            false => Stage::Solid,
        };
        let drawing = Drawing { pipeline, groups };
        Ok(Object { depth, drawing, mesh, patches: Vec::new(), stage, bound })
    }

    /// Clears the images and draws all objects that the camera sees: first the depth of most, then what they look like,
    /// then what is on their surfaces, and at last what mixes with what is behind it.
    pub fn draw<'mesh>(
        &self,
        commands: &mut CommandEncoder,
        targets: &Targets,
        view: &View,
        objects: impl IntoIterator<Item = &'mesh Object<'mesh>>,
    ) {
        let planes = view.planes();
        let objects: Vec<_> = objects.into_iter().filter(|object| sees(&planes, object.bound)).collect();
        let views = targets.images.each_ref().map(|image| image.create_view(&TextureViewDescriptor::default()));
        let attachments = views.each_ref().map(|view| {
            Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
            })
        });
        let depth = targets.depth.create_view(&TextureViewDescriptor::default());
        let mut begin = |color_attachments: &[_], depth_load, stencil_load| {
            let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
                color_attachments,
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(Operations { load: depth_load, store: StoreOp::Store }),
                    stencil_ops: Some(Operations { load: stencil_load, store: StoreOp::Store }),
                }),
                ..RenderPassDescriptor::default()
            });
            use_world_depths(&mut pass, targets.depth.size());
            pass.forget_lifetime()
        };
        let mut pass = begin(&[], LoadOp::Clear(1.0), LoadOp::Clear(0));
        for (drawing, mesh) in objects.iter().filter_map(|object| Some((object.depth.as_ref()?, object.mesh))) {
            drawing.run(&mut pass, mesh);
        }
        drop(pass);
        let mut pass = begin(&attachments, LoadOp::Load, LoadOp::Load);
        for stage in [Stage::Solid, Stage::OnSurface, Stage::Mixed] {
            for object in objects.iter().filter(|object| object.stage == stage) {
                let Object { drawing, mesh, patches, .. } = object;
                if patches.is_empty() {
                    drawing.run(&mut pass, mesh);
                } else {
                    drawing.run_for(&mut pass, mesh, patches);
                }
            }
        }
    }

    pub(super) fn shaders(&self, technique: Technique) -> Result<[&'a Shader<'a>; 2]> {
        let find = |stage: usize, number| {
            let shader = self.shaders[stage].get(&number).copied();
            shader.ok_or_else(|| Error::Unsupported(format!("{technique:?}, which the game has no shader for")))
        };
        Ok([find(0, technique.vertex_shader())?, find(1, technique.pixel_shader())?])
    }

    fn pipeline(&mut self, layout: VertexLayout, technique: Technique, mode: Mode) -> Result<Pipeline> {
        let key = (technique, layout.bits, mode);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline);
        }
        let [vertex, pixel] = self.shaders(technique)?;
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        let translations = vec![translate(&vertex, pixel.flat_inputs())?, translate(&pixel, 0)?];
        let depth = DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(!depth::is_first(technique) && !technique.contains(Technique::BLEND)),
            depth_compare: Some(CompareFunction::LessEqual),
            stencil: StencilState::default(),
            bias: mode.bias(),
        };
        let mut targets = mode.targets();
        for (register, target) in targets.iter_mut().enumerate() {
            if !pixel.outputs.iter().any(|output| output.register as usize == register) {
                target.write_mask = ColorWrites::empty();
            }
        }
        let state = PipelineState { layout, two_sided: mode.two_sided, targets: &targets, depth, depth_slot: None };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}
