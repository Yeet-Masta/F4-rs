//! Draws things into the images of the geometry pass.

use std::collections::HashMap;

use f4_core::maths::Transform;
use f4_formats::{
    material::Tiling,
    nif::shape::{TriShape, VertexLayout, VertexPart},
    shader::{Shader, ShaderGroup},
    texture as image,
};
use wgpu::*;

use super::{
    Technique,
    depth::{self, DepthPass},
};
use crate::{
    resources::{FrameBuffer, Resources, buffer, group},
    shader::{BONES, Error, Program, Result, Stage, SystemValue, Translation, translate},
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

/// Triangles on the graphics card.
pub struct Mesh {
    vertices: Buffer,
    indices: Buffer,
    index_count: u32,
    pub(super) layout: VertexLayout,
}

impl Mesh {
    /// Puts triangles on the graphics card.
    pub fn new(device: &Device, shape: &TriShape) -> Self {
        let indices = shape.triangles.as_flattened();
        let index_bytes: Vec<u8> = indices.iter().flat_map(|index| index.to_ne_bytes()).collect();
        Self {
            vertices: buffer(device, &shape.vertices, BufferUsages::VERTEX),
            indices: buffer(device, &index_bytes, BufferUsages::INDEX),
            index_count: indices.len() as u32,
            layout: shape.geometry.layout,
        }
    }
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

/// Where an object is.
#[derive(Clone, Copy, Debug)]
pub struct Pose<'a> {
    /// Its place in the world. Bones replace it for what they move.
    pub place: &'a Transform,
    /// From the corners of the mesh to the world, for each bone. Empty if nothing in the mesh moves with bones.
    pub bones: &'a [Transform],
}

impl<'a> From<&'a Transform> for Pose<'a> {
    fn from(place: &'a Transform) -> Self {
        Self { place, bones: &[] }
    }
}

/// Something that is ready to be drawn.
pub struct Object<'a> {
    /// What draws its depth, if that comes first.
    depth: Option<Drawing>,
    drawing: Drawing,
    mesh: &'a Mesh,
}

/// How to draw a mesh.
pub(super) struct Drawing {
    pub pipeline: RenderPipeline,
    pub groups: Vec<BindGroup>,
}

impl Drawing {
    fn run(&self, pass: &mut RenderPass<'_>, mesh: &Mesh) {
        pass.set_pipeline(&self.pipeline);
        for (number, group) in self.groups.iter().enumerate() {
            pass.set_bind_group(number as u32, group, &[]);
        }
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), IndexFormat::Uint16);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
    }
}

/// Draws solid things.
pub struct GeometryPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(Technique, u64, bool), Pipeline>,
    depth: DepthPass,
    /// What does not change during a frame.
    frame: FrameBuffer,
    palette_sampler: Sampler,
}

#[derive(Clone)]
pub(super) struct Pipeline {
    pub pipeline: RenderPipeline,
    pub layouts: Vec<BindGroupLayout>,
    /// The shaders for corners and, if there is one, for pixels.
    pub translations: Vec<Translation>,
}

impl Pipeline {
    /// Runs translated shaders, of which `vertex` is the one for corners before it was translated.
    pub fn new(
        device: &Device,
        vertex: &Program,
        translations: Vec<Translation>,
        layout: VertexLayout,
        two_sided: bool,
        targets: &[TextureFormat],
        depth: DepthStencilState,
    ) -> Result<Self> {
        let modules: Vec<_> = translations
            .iter()
            .map(|translation| {
                let source = ShaderSource::Wgsl(translation.source.as_str().into());
                device.create_shader_module(ShaderModuleDescriptor { label: None, source })
            })
            .collect();
        let layouts: Vec<_> = translations
            .iter()
            .zip([Stage::Vertex, Stage::Pixel])
            .map(|(translation, stage)| {
                let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(stage)).collect();
                device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries })
            })
            .collect();
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &layouts.iter().map(Some).collect::<Vec<_>>(),
            ..PipelineLayoutDescriptor::default()
        });
        let attributes = attributes(vertex, layout)?;
        let buffer = VertexBufferLayout {
            array_stride: layout.size() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &attributes,
        };
        let targets: Vec<_> = targets.iter().map(|&format| Some(format.into())).collect();
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &modules[0],
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[Some(buffer)],
            },
            fragment: modules.get(1).map(|module| FragmentState {
                module,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            primitive: PrimitiveState {
                front_face: FrontFace::Ccw,
                cull_mode: (!two_sided).then_some(Face::Back),
                ..PrimitiveState::default()
            },
            depth_stencil: Some(depth),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self { pipeline, layouts, translations })
    }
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
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, technique, material.two_sided)?;
        let sampler = self.sampler(material.tiling);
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
            .then(|| self.depth.prepare(mesh, (technique, material.two_sided), look, now.place, resources))
            .transpose()?;
        Ok(Object { depth, drawing: Drawing { pipeline, groups }, mesh })
    }

    /// Clears the images and draws all objects: first the depth of most, then what they look like.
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
        for Object { drawing, mesh, .. } in objects {
            drawing.run(&mut pass, mesh);
        }
    }

    fn shaders(&self, technique: Technique) -> Result<[&'a Shader<'a>; 2]> {
        let find = |stage: usize, number| {
            let shader = self.shaders[stage].get(&number).copied();
            shader.ok_or_else(|| Error::Unsupported(format!("{technique:?}, which the game has no shader for")))
        };
        Ok([find(0, technique.vertex_shader())?, find(1, technique.pixel_shader())?])
    }

    fn pipeline(&mut self, layout: VertexLayout, technique: Technique, two_sided: bool) -> Result<Pipeline> {
        let key = (technique, layout.bits, two_sided);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline.clone());
        }
        let [vertex, pixel] = self.shaders(technique)?;
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        let translations = vec![translate(&vertex, pixel.flat_inputs())?, translate(&pixel, 0)?];
        let depth = DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(!depth::is_first(technique)),
            depth_compare: Some(CompareFunction::LessEqual),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, layout, two_sided, &TARGET_FORMATS, depth)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }

    /// Reads textures at an angle well.
    fn sampler(&self, tiling: Tiling) -> Sampler {
        let mode = |repeats| if repeats { AddressMode::Repeat } else { AddressMode::ClampToEdge };
        self.device.create_sampler(&SamplerDescriptor {
            address_mode_u: mode(tiling.u),
            address_mode_v: mode(tiling.v),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..SamplerDescriptor::default()
        })
    }
}

/// Where in a vertex the shader finds what it wants.
fn attributes(vertex: &Program, layout: VertexLayout) -> Result<Vec<VertexAttribute>> {
    let inputs = vertex
        .inputs
        .iter()
        .filter(|input| !matches!(input.system, Some(SystemValue::VertexIndex | SystemValue::InstanceIndex)));
    let attributes = inputs.map(|input| {
        let position = if layout.has_full_precision() { VertexFormat::Float32x4 } else { VertexFormat::Float16x4 };
        let (part, start, format) = match (input.name.as_str(), input.index) {
            ("POSITION", 0) => (VertexPart::Position, 0, position),
            ("TEXCOORD", 0) => (VertexPart::Texture, 0, VertexFormat::Float16x2),
            ("TEXCOORD", 1) => (VertexPart::SecondTexture, 0, VertexFormat::Float16x4),
            ("NORMAL", 0) => (VertexPart::Normal, 0, VertexFormat::Unorm8x4),
            ("BINORMAL", 0) => (VertexPart::Tangent, 0, VertexFormat::Unorm8x4),
            ("COLOR", 0) => (VertexPart::Color, 0, VertexFormat::Unorm8x4),
            ("BLENDWEIGHT", 0) => (VertexPart::Bones, 0, VertexFormat::Float16x4),
            ("BLENDINDICES", 0) => (VertexPart::Bones, 8, VertexFormat::Unorm8x4),
            ("TEXCOORD", 3) => (VertexPart::Land, 0, VertexFormat::Unorm8x4),
            ("TEXCOORD", 2) => (VertexPart::Eye, 0, VertexFormat::Float32),
            (name, index) => return Err(Error::Unsupported(format!("vertices with {name}{index}"))),
        };
        let missing = || Error::Unsupported(format!("vertices without {part:?}"));
        // The game's layouts have colors at the start then, and constants tell shaders to ignore them.
        let absent = (part == VertexPart::Color).then_some(0);
        let offset = (layout.offset(part).or(absent).ok_or_else(missing)? + start) as u64;
        Ok(VertexAttribute { format, offset, shader_location: input.register })
    });
    attributes.collect()
}
