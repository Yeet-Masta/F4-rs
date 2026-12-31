//! Draws things into the images of the geometry pass.

use std::collections::HashMap;

use f4_core::maths::Transform;
use f4_formats::{
    material::Tiling,
    nif::shape::{TriShape, VertexLayout, VertexPart},
    shader::{Shader, ShaderGroup},
};
use glam::Vec4;
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt},
    *,
};

use super::Technique;
use crate::{
    Frame,
    shader::{BindingKind, Error, Program, Result, Stage, SystemValue, Translation, translate},
    surface::{Look, pixel_geometry, vertex_geometry, vertex_material},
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
const DEPTH_FORMAT: TextureFormat = TextureFormat::Depth24PlusStencil8;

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
        let image = |format| {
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
        };
        Self { images: TARGET_FORMATS.map(image), depth: image(DEPTH_FORMAT) }
    }
}

/// Triangles on the graphics card.
pub struct Mesh {
    vertices: Buffer,
    indices: Buffer,
    index_count: u32,
    layout: VertexLayout,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Something that is ready to be drawn.
pub struct Object<'a> {
    pipeline: RenderPipeline,
    groups: [BindGroup; 2],
    mesh: &'a Mesh,
}

/// Draws solid things.
pub struct GeometryPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(Technique, u64, bool), Pipeline>,
    /// What does not change during a frame.
    frame: Buffer,
    palette_sampler: Sampler,
}

#[derive(Clone)]
struct Pipeline {
    pipeline: RenderPipeline,
    layouts: [BindGroupLayout; 2],
    /// The shaders for corners and pixels.
    translations: [Translation; 2],
}

impl<'a> GeometryPass<'a> {
    /// The pass with the shaders of the game's package that belong to it.
    pub fn new(device: &Device, shaders: &'a ShaderGroup<'a>) -> Self {
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let frame = device.create_buffer(&BufferDescriptor {
            label: None,
            size: (Frame::SIZE * size_of::<Vec4>()) as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let palette_sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..SamplerDescriptor::default()
        });
        Self {
            device: device.clone(),
            shaders: [numbered(&shaders.vertex), numbered(&shaders.pixel)],
            pipelines: HashMap::new(),
            frame,
            palette_sampler,
        }
    }

    /// Sets what does not change during a frame, for everything that is drawn after this.
    pub fn set_frame(&self, queue: &Queue, frame: &Frame) {
        let numbers: Vec<f32> = frame.constants().iter().flat_map(|vector| vector.to_array()).collect();
        queue.write_buffer(&self.frame, 0, &bytes(&numbers));
    }

    /// Prepares an object to be drawn at a place, which was at another one in the last frame.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it, or one that needs something that is not there.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        material: &Material<'_>,
        [now, before]: [&Transform; 2],
    ) -> Result<Object<'mesh>> {
        let &Material { technique, look, .. } = material;
        let [vertex, pixel] = self.shaders(technique)?;
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, technique, material.two_sided)?;
        let vertex_constants = [Vec::new(), vertex_material(vertex, look), vertex_geometry(vertex, now, before)];
        // The world gets wet only with the weather.
        let pixel_constants = [Vec::new(), Vec::new(), pixel_geometry(pixel, technique, look, false)];
        let sampler = self.sampler(material.tiling);
        let group = |stage: usize, constants| {
            self.bind(&layouts[stage], &translations[stage], constants, material.textures, &sampler)
        };
        let groups = [group(0, &vertex_constants)?, group(1, &pixel_constants)?];
        Ok(Object { pipeline, groups, mesh })
    }

    /// Clears the images and draws all objects.
    pub fn draw<'mesh>(
        &self,
        commands: &mut CommandEncoder,
        targets: &Targets,
        objects: impl IntoIterator<Item = &'mesh Object<'mesh>>,
    ) {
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
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &attachments,
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Store }),
                stencil_ops: Some(Operations { load: LoadOp::Clear(0), store: StoreOp::Store }),
            }),
            ..RenderPassDescriptor::default()
        });
        for Object { pipeline, groups, mesh } in objects {
            pass.set_pipeline(pipeline);
            for (number, group) in groups.iter().enumerate() {
                pass.set_bind_group(number as u32, group, &[]);
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), IndexFormat::Uint16);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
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
        let attributes = attributes(&vertex, layout)?;
        let translations = [translate(&vertex, pixel.flat_inputs())?, translate(&pixel, 0)?];
        let pipeline = self.create_pipeline(&translations, layout, &attributes, two_sided);
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }

    fn create_pipeline(
        &self,
        translations: &[Translation; 2],
        layout: VertexLayout,
        attributes: &[VertexAttribute],
        two_sided: bool,
    ) -> Pipeline {
        let device = &self.device;
        let modules = translations.each_ref().map(|translation| {
            let source = ShaderSource::Wgsl(translation.source.as_str().into());
            device.create_shader_module(ShaderModuleDescriptor { label: None, source })
        });
        let group = |translation: &Translation, stage| {
            let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(stage)).collect();
            device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries })
        };
        let layouts = [group(&translations[0], Stage::Vertex), group(&translations[1], Stage::Pixel)];
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &layouts.each_ref().map(Some),
            ..PipelineLayoutDescriptor::default()
        });
        let buffer =
            VertexBufferLayout { array_stride: layout.size() as u64, step_mode: VertexStepMode::Vertex, attributes };
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &modules[0],
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[Some(buffer)],
            },
            fragment: Some(FragmentState {
                module: &modules[1],
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &TARGET_FORMATS.map(|format| Some(format.into())),
            }),
            primitive: PrimitiveState {
                front_face: FrontFace::Ccw,
                cull_mode: (!two_sided).then_some(Face::Back),
                ..PrimitiveState::default()
            },
            depth_stencil: Some(DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Pipeline { pipeline, layouts, translations: translations.clone() }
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

    /// Gives a shader all that it needs.
    fn bind(
        &self,
        layout: &BindGroupLayout,
        translation: &Translation,
        constants: &[Vec<f32>; 3],
        textures: &[(Slot, &TextureView)],
        sampler: &Sampler,
    ) -> Result<BindGroup> {
        /// The game keeps here what does not change during a frame.
        const FRAME: u32 = 12;
        let missing = |what: &str, slot| Error::Unsupported(format!("a surface without {what} {slot}"));
        let buffers = constants
            .each_ref()
            .map(|numbers| (!numbers.is_empty()).then(|| buffer(&self.device, &bytes(numbers), BufferUsages::UNIFORM)));
        let entries = translation.bindings.iter().map(|binding| {
            let slot = binding.slot;
            let resource = match binding.kind {
                BindingKind::Constants(_) if slot == FRAME => self.frame.as_entire_binding(),
                BindingKind::Constants(_) => {
                    let buffer = buffers.get(slot as usize).and_then(Option::as_ref);
                    buffer.ok_or_else(|| missing("constants", slot))?.as_entire_binding()
                }
                BindingKind::Texture { .. } => {
                    let texture = textures.iter().find(|(place, _)| *place as u32 == slot);
                    BindingResource::TextureView(texture.ok_or_else(|| missing("texture", slot))?.1)
                }
                BindingKind::Sampler { .. } if slot == Slot::Palette as u32 => {
                    BindingResource::Sampler(&self.palette_sampler)
                }
                BindingKind::Sampler { .. } => BindingResource::Sampler(sampler),
                _ => return Err(missing("buffer", slot)),
            };
            Ok(BindGroupEntry { binding: binding.number, resource })
        });
        let entries = entries.collect::<Result<Vec<_>>>()?;
        Ok(self.device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &entries }))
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
        let offset = (layout.offset(part).ok_or_else(missing)? + start) as u64;
        Ok(VertexAttribute { format, offset, shader_location: input.register })
    });
    attributes.collect()
}

fn buffer(device: &Device, contents: &[u8], usage: BufferUsages) -> Buffer {
    device.create_buffer_init(&BufferInitDescriptor { label: None, contents, usage })
}

fn bytes(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_ne_bytes()).collect()
}
