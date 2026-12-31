//! Draws things into the images of the geometry pass.

use std::{array, collections::HashMap};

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
    technique::is_decal,
};
use crate::{
    Features,
    blend::BlendMode,
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pose, sampler},
    resources::{FrameBuffer, Resources, group},
    shader::{BONES, Error, Program, Result, translate},
    surface::{Look, bone_matrices, pixel_geometry, vertex_geometry, vertex_material},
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

/// What a texture is for. The numbers are those that the pass's shaders have for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Colors.
    Diffuse = 0,
    /// Where the surface faces.
    Normal = 1,
    /// Strength of reflections and smoothness.
    SmoothSpecular = 2,
    /// Its own light.
    Glow = 3,
    /// Colors for the values of the diffuse texture.
    Palette = 5,
}

impl Slot {
    /// Whether the texture has colors, which graphics cards must convert.
    pub fn has_colors(self) -> bool {
        matches!(self, Self::Diffuse | Self::Palette)
    }

    /// The one pixel that is there instead if a material names no texture, or one that cannot be read.
    pub fn substitute(self) -> image::Texture {
        /// Blue, green, red and how solid it is.
        const PURPLE: [u8; 4] = [255, 0, 128, 255];
        const FLAT: [u8; 4] = [255, 128, 128, 255];
        const WHITE: [u8; 4] = [255; 4];
        let color = match self {
            Self::Diffuse | Self::Palette => PURPLE,
            Self::Normal | Self::Glow => FLAT,
            Self::SmoothSpecular => WHITE,
        };
        image::Texture { width: 1, height: 1, levels: 1, sides: 1, format: image::Format::Bgra8, data: color.to_vec() }
    }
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

    /// Brings what is on another surface a little closer, so that it is in front of that one.
    fn bias(self) -> DepthBiasState {
        if self.is_decal {
            DepthBiasState { constant: -3, slope_scale: -0.4, clamp: 0.0 }
        } else {
            DepthBiasState::default()
        }
    }
}

/// Something that is ready to be drawn.
pub struct Object<'a> {
    /// What draws its depth, if that comes first.
    depth: Option<Drawing>,
    drawing: Drawing,
    mesh: &'a Mesh,
    /// Whether it mixes with what is behind it, so that this must be there first.
    is_last: bool,
}

/// Draws solid things.
pub struct GeometryPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(Technique, u64, Mode), Pipeline>,
    depth: DepthPass,
    /// What does not change during a frame.
    frame: FrameBuffer,
    palette_sampler: Sampler,
}

impl<'a> GeometryPass<'a> {
    /// Takes all groups of the game's shaders.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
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
        Ok(Self {
            device: device.clone(),
            depth: DepthPass::new(device, [group(DEPTH)?, group(DEPTH_WITH_HOLES)?])?,
            shaders: [numbered(&shaders.vertex), numbered(&shaders.pixel)],
            pipelines: HashMap::new(),
            frame: frame.clone(),
            palette_sampler,
        })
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
        let &Material { technique, look, .. } = material;
        let [vertex, pixel] = self.shaders(technique)?;
        let mode = Mode::new(technique, look, material.two_sided);
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, technique, mode)?;
        let sampler = sampler(&self.device, material.tiling);
        let sampler = |slot| if slot == Slot::Palette as u32 { &self.palette_sampler } else { &sampler };
        let textures: Vec<_> = material.textures.iter().map(|&(slot, texture)| (slot as u32, texture)).collect();
        let resources = Resources { frame: &self.frame, constants: Vec::new(), textures: &textures, sampler: &sampler };
        let bind = |stage: usize, constants| {
            Resources { constants, ..resources }.bind(&self.device, &layouts[stage], &translations[stage])
        };
        let [bones_before, bones_now] = BONES;
        let of_corners = vec![
            (group::MATERIAL, vertex_material(vertex, look)),
            (group::GEOMETRY, vertex_geometry(vertex, now.place, before.place)),
            (bones_before, bone_matrices(before.bones)),
            (bones_now, bone_matrices(now.bones)),
        ];
        // The world gets wet only with the weather.
        let of_pixels = vec![(group::GEOMETRY, pixel_geometry(pixel, technique, look, false))];
        let groups = vec![bind(0, of_corners)?, bind(1, of_pixels)?];
        let depth = depth::is_first(technique)
            .then(|| self.depth.prepare(mesh, technique, (mode.two_sided, mode.bias()), look, now.place, resources))
            .transpose()?;
        let is_last = technique.contains(Technique::BLEND);
        Ok(Object { depth, drawing: Drawing { pipeline, groups }, mesh, is_last })
    }

    /// Clears the images and draws all objects: first the depth of most, then what they look like, and at last those that
    /// mix with what is behind them.
    pub fn draw(&self, commands: &mut CommandEncoder, targets: &Targets, objects: &[Object<'_>]) {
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
        for is_last in [false, true] {
            for object in objects.iter().filter(|object| object.is_last == is_last) {
                object.drawing.run(&mut pass, object.mesh);
            }
        }
    }

    fn shaders(&self, technique: Technique) -> Result<[&'a Shader<'a>; 2]> {
        let find = |stage: usize, number| {
            let shader = self.shaders[stage].get(&number).copied();
            shader.ok_or_else(|| Error::Unsupported(format!("{technique:?}, which the game has no shader for")))
        };
        Ok([find(0, technique.vertex_shader())?, find(1, technique.pixel_shader())?])
    }

    fn pipeline(&mut self, layout: VertexLayout, technique: Technique, mode: Mode) -> Result<Pipeline> {
        let key = (technique, layout.bits, mode);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline.clone());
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
