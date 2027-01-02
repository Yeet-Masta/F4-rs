//! Meshes on the graphics card, and how shaders read and draw them.

use std::{
    collections::HashMap,
    hash::Hash,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::Tiling,
    nif::shape::{Geometry, SkinBones, TriShape, VertexLayout, VertexPart},
};
use half::f16;
use wgpu::*;

use crate::{
    FrameBuffer,
    depths::{DECAL_BIAS, DECAL_LEAD},
    grass::{self, Patch},
    resources::{Group, Stretch, buffer},
    shader::{Error, Program, Result, Signature, Stage, SystemValue, Translation},
};

/// Triangles on the graphics card. A clone is the same ones.
#[derive(Clone)]
pub struct Mesh {
    vertices: Stretch,
    indices: Stretch,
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
        let (indices, index_count) = indices(device, triangles);
        Self {
            vertices: buffer(device, corners, BufferUsages::VERTEX).into(),
            indices,
            index_count,
            layout,
            bound,
            bone_bounds: Box::default(),
        }
    }

    /// The same as [`from_corners`](Self::from_corners) for triangles that are others in each picture.
    pub(crate) fn for_picture(
        (device, frame): (&Device, &FrameBuffer),
        corners: &[u8],
        triangles: &[[u16; 3]],
        layout: VertexLayout,
        bound: Sphere,
    ) -> Self {
        let (indices, index_count) = index_bytes(triangles);
        let [vertices, indices] = [corners, &indices].map(|bytes| frame.stretch(device, bytes));
        Self { vertices, indices, index_count, layout, bound, bone_bounds: Box::default() }
    }

    /// Lets it know what each of its bones moves. Without that, a mesh with bones can be anywhere.
    #[must_use]
    pub fn with_bones(self, fitted: &SkinBones) -> Self {
        let bounds = fitted.bones.iter().map(|bone| bone.bound.transformed(&bone.transform.inverse()));
        Self { bone_bounds: bounds.collect(), ..self }
    }

    /// The same corners with other triangles, such as only some of them.
    #[must_use]
    pub fn with_triangles(&self, device: &Device, triangles: &[[u16; 3]]) -> Self {
        let Self { layout, bound, .. } = *self;
        let bone_bounds = self.bone_bounds.clone();
        let (indices, index_count) = indices(device, triangles);
        Self { vertices: self.vertices.clone(), indices, index_count, layout, bound, bone_bounds }
    }

    /// Whether it has no triangles.
    pub fn is_empty(&self) -> bool {
        self.index_count == 0
    }
}

/// The corners of triangles on the graphics card, and how many there are.
fn indices(device: &Device, triangles: &[[u16; 3]]) -> (Stretch, u32) {
    let (bytes, count) = index_bytes(triangles);
    (buffer(device, &bytes, BufferUsages::INDEX).into(), count)
}

fn index_bytes(triangles: &[[u16; 3]]) -> (Vec<u8>, u32) {
    let indices = triangles.as_flattened();
    (indices.iter().flat_map(|index| index.to_ne_bytes()).collect(), indices.len() as u32)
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
#[derive(Clone)]
pub(crate) struct Drawing {
    pub pipeline: RenderPipeline,
    pub groups: Vec<Group>,
}

impl Drawing {
    pub fn run(&self, pass: &mut RenderPass<'_>, mesh: &Mesh) {
        self.run_copies(pass, mesh, 1);
    }

    /// Draws the mesh so many times at once. The shader tells the copies apart by their numbers.
    pub fn run_copies(&self, pass: &mut RenderPass<'_>, mesh: &Mesh, copies: u32) {
        self.begin(pass, mesh);
        pass.draw_indexed(0..mesh.index_count, 0, 0..copies);
    }

    /// Draws the mesh once for each plant.
    pub fn run_for(&self, pass: &mut RenderPass<'_>, mesh: &Mesh, patches: &[&Patch]) {
        self.begin(pass, mesh);
        for patch in patches {
            pass.set_vertex_buffer(1, patch.plants.slice(..));
            pass.draw_indexed(0..mesh.index_count, 0, 0..patch.count);
        }
    }

    fn begin(&self, pass: &mut RenderPass<'_>, mesh: &Mesh) {
        pass.set_pipeline(&self.pipeline);
        for (number, group) in self.groups.iter().enumerate() {
            pass.set_bind_group(number as u32, group.ready(), &[]);
        }
        pass.set_vertex_buffer(0, mesh.vertices.slice());
        pass.set_index_buffer(mesh.indices.slice(), IndexFormat::Uint16);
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

/// Pipelines that are ready, by what they are for. Clones share them, so that somebody else can make one before it is
/// needed, as that takes longer than a picture may.
pub(crate) struct Pipelines<K>(Arc<Mutex<HashMap<K, Pipeline>>>);

// A derived one would want keys to have these too.
impl<K> Clone for Pipelines<K> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<K> Default for Pipelines<K> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<K: Eq + Hash> Pipelines<K> {
    /// One that was made already.
    pub fn get(&self, key: &K) -> Option<Pipeline> {
        self.lock().get(key).cloned()
    }

    /// Keeps a new one. If two made the same at once, either will do.
    pub fn insert(&self, key: K, pipeline: Pipeline) {
        self.lock().insert(key, pipeline);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<K, Pipeline>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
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
        let of_corners = VertexBufferLayout {
            array_stride: state.layout.size() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &attributes,
        };
        let of_plants = plant_attributes(vertex);
        let of_plants = (!of_plants.is_empty()).then_some(VertexBufferLayout {
            array_stride: (grass::NUMBERS * size_of::<f16>()) as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &of_plants,
        });
        let buffers: Vec<_> = [Some(of_corners), of_plants].into_iter().flatten().map(Some).collect();
        let targets: Vec<_> = state.targets.iter().cloned().map(Some).collect();
        let is_on_surface = state.depth.bias == DECAL_BIAS;
        let lead = [("lead", f64::from(DECAL_LEAD))];
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &modules[0],
                entry_point: None,
                compilation_options: PipelineCompilationOptions {
                    constants: if is_on_surface { &lead } else { &[] },
                    ..PipelineCompilationOptions::default()
                },
                buffers: &buffers,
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
pub(crate) fn new_sampler(device: &Device, tiling: Tiling) -> Sampler {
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

/// Which of the four vectors of a plant an input is, if it is one.
fn vector_of_plant(input: &Signature) -> Option<u32> {
    const FIRST: u32 = 4;
    const COUNT: u32 = 4;
    let is_texture = input.name == "TEXCOORD";
    input.index.checked_sub(FIRST).filter(|vector| is_texture && *vector < COUNT)
}

/// Where in the numbers of a plant the shader finds what it wants. Empty if it is not for grass.
fn plant_attributes(vertex: &Program) -> Vec<VertexAttribute> {
    let format = VertexFormat::Float16x4;
    let inputs = vertex.inputs.iter().filter_map(|input| {
        let offset = u64::from(vector_of_plant(input)?) * format.size();
        Some(VertexAttribute { format, offset, shader_location: input.register })
    });
    inputs.collect()
}

/// Where in a vertex the shader finds what it wants.
fn attributes(vertex: &Program, layout: VertexLayout) -> Result<Vec<VertexAttribute>> {
    let is_number =
        |input: &Signature| matches!(input.system, Some(SystemValue::VertexIndex | SystemValue::InstanceIndex));
    let inputs = vertex.inputs.iter().filter(|input| !is_number(input) && vector_of_plant(input).is_none());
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
