//! Meshes on the graphics card, and how shaders read and draw them.

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::Tiling,
    nif::shape::{Geometry, SkinBones, TriShape, VertexLayout, VertexPart},
};
use wgpu::*;

use crate::{
    resources::buffer,
    shader::{Error, Program, Result, Stage, SystemValue, Translation},
};

/// Triangles on the graphics card.
pub struct Mesh {
    vertices: Buffer,
    indices: Buffer,
    index_count: u32,
    pub(crate) layout: VertexLayout,
    /// The sphere around it.
    pub(crate) bound: Sphere,
    /// The spheres around what each bone moves, where these are before the bones move them. Empty if that is not known.
    pub(crate) bone_bounds: Box<[Sphere]>,
}

impl Mesh {
    /// Puts triangles on the graphics card.
    pub fn new(device: &Device, shape: &TriShape) -> Self {
        let Geometry { layout, bound, .. } = shape.geometry;
        Self::from_corners(device, &shape.vertices, &shape.triangles, layout, bound)
    }

    /// Puts triangles on the graphics card that are not from a file. `bound` is a sphere around them.
    pub fn from_corners(
        device: &Device,
        corners: &[u8],
        triangles: &[[u16; 3]],
        layout: VertexLayout,
        bound: Sphere,
    ) -> Self {
        let indices = triangles.as_flattened();
        let index_bytes: Vec<u8> = indices.iter().flat_map(|index| index.to_ne_bytes()).collect();
        Self {
            vertices: buffer(device, corners, BufferUsages::VERTEX),
            indices: buffer(device, &index_bytes, BufferUsages::INDEX),
            index_count: indices.len() as u32,
            layout,
            bound,
            bone_bounds: Box::default(),
        }
    }

    /// Lets it know what each of its bones moves. Without that, a mesh with bones can be anywhere.
    #[must_use]
    pub fn with_bones(self, fitted: &SkinBones) -> Self {
        let bounds = fitted.bones.iter().map(|bone| bone.bound.transformed(&bone.transform.inverse()));
        Self { bone_bounds: bounds.collect(), ..self }
    }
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

/// How to draw a mesh.
pub(crate) struct Drawing {
    pub pipeline: RenderPipeline,
    pub groups: Vec<BindGroup>,
}

impl Drawing {
    pub fn run(&self, pass: &mut RenderPass<'_>, mesh: &Mesh) {
        pass.set_pipeline(&self.pipeline);
        for (number, group) in self.groups.iter().enumerate() {
            pass.set_bind_group(number as u32, group, &[]);
        }
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), IndexFormat::Uint16);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
    }
}

/// What there is to decide about a pipeline besides its shaders.
pub(crate) struct PipelineState<'a> {
    pub layout: VertexLayout,
    pub two_sided: bool,
    pub targets: &'a [ColorTargetState],
    pub depth: DepthStencilState,
    /// The texture of the shader for pixels that has the depth of the picture, which cannot be smoothed.
    pub depth_slot: Option<u32>,
}

/// Shaders that are ready to be run.
#[derive(Clone)]
pub(crate) struct Pipeline {
    pub pipeline: RenderPipeline,
    pub layouts: Vec<BindGroupLayout>,
    /// The shaders for corners and, if there is one, for pixels.
    pub translations: Vec<Translation>,
}

impl Pipeline {
    /// Prepares translated shaders, of which `vertex` is the one for corners before it was translated.
    pub fn new(
        device: &Device,
        vertex: &Program,
        translations: Vec<Translation>,
        state: PipelineState<'_>,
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
                let depth_slot = state.depth_slot.filter(|_| stage == Stage::Pixel);
                let entries: Vec<_> =
                    translation.bindings.iter().map(|binding| binding.layout_with_depth(stage, depth_slot)).collect();
                device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries })
            })
            .collect();
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &layouts.iter().map(Some).collect::<Vec<_>>(),
            ..PipelineLayoutDescriptor::default()
        });
        let attributes = attributes(vertex, state.layout)?;
        let buffer = VertexBufferLayout {
            array_stride: state.layout.size() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &attributes,
        };
        let targets: Vec<_> = state.targets.iter().cloned().map(Some).collect();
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
                cull_mode: (!state.two_sided).then_some(Face::Back),
                ..PrimitiveState::default()
            },
            depth_stencil: Some(state.depth),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self { pipeline, layouts, translations })
    }
}

/// Reads textures as a material wants it.
pub(crate) fn sampler(device: &Device, tiling: Tiling) -> Sampler {
    let mode = |repeats| if repeats { AddressMode::Repeat } else { AddressMode::ClampToEdge };
    device.create_sampler(&SamplerDescriptor {
        address_mode_u: mode(tiling.u),
        address_mode_v: mode(tiling.v),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        anisotropy_clamp: 16,
        ..SamplerDescriptor::default()
    })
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
