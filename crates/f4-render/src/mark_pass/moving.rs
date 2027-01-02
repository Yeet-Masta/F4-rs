//! Tells things that move apart from each other and from walls.

use std::{borrow::Cow, collections::HashMap};

use f4_core::maths::{Sphere, Transform};
use f4_formats::nif::shape::VertexPart;
use glam::{Mat4, Vec4};
use wgpu::*;

use super::Mark;
use crate::{
    View,
    depths::{self, DEPTH_FORMAT, depth_view, use_world_depths},
    geometry_pass::Targets,
    layer::seen_bound,
    mesh::{Drawing, Mesh, Pose},
    resources::{buffer, bytes},
    surface::matrix,
};

/// Something that moves, such as a door, a thing that lies around, or a body.
#[derive(Clone, Copy)]
pub struct Moving<'a> {
    /// Where it is. Its marks go along with this.
    pub place: &'a Transform,
    /// What it consists of, as the geometry pass has drawn it.
    pub parts: &'a [(&'a Mesh, Pose<'a>)],
}

/// Draws the corners where the geometry pass has drawn them, and keeps the pixels that are as far away as what is seen
/// there. Others are behind something, or holes.
const SHADER: &str = "\
struct About { to_picture: mat4x4<f32>, from_place: vec4<f32>, near: f32, far: f32, rest: vec2<f32> }
@group(0) @binding(0) var<uniform> about: About;
@group(0) @binding(1) var<storage, read> bones: array<mat4x4<f32>>;
@group(0) @binding(2) var depth: texture_2d<f32>;

fn in_picture(corner: vec4<f32>) -> vec4<f32> {
    let place = about.to_picture * corner;
    let depth = place.z * about.from_place.x + place.w * about.from_place.y + about.from_place.z;
    return vec4<f32>(place.xy, depth, place.w);
}

@vertex fn still(@location(0) corner: vec4<f32>) -> @builtin(position) vec4<f32> {
    return in_picture(bones[0] * vec4<f32>(corner.xyz, 1.0));
}

@vertex fn bent(@location(0) corner: vec4<f32>, @location(1) parts: vec4<f32>, @location(2) numbers: vec4<u32>)
    -> @builtin(position) vec4<f32> {
    var place = vec4<f32>();
    for (var bone = 0; bone < 4; bone++) {
        place += parts[bone] * (bones[numbers[bone]] * vec4<f32>(corner.xyz, 1.0));
    }
    return in_picture(vec4<f32>(place.xyz, 1.0));
}

fn distance_of(depth: f32) -> f32 {
    let part = depth / 0.99;
    return about.near * about.far / (about.near + part * (about.far - about.near));
}

@fragment fn main(@builtin(position) position: vec4<f32>) {
    let ours = distance_of(position.z);
    let seen = distance_of(textureLoad(depth, vec2<i32>(position.xy), 0).x);
    if abs(ours - seen) > 0.1 + ours * 0.001 { discard; }
}";

/// How the corners of a mesh are stored.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Corners {
    size: u64,
    has_full_precision: bool,
    /// Where the bones are, if it has any.
    bones: Option<u64>,
}

/// Gives each thing that moves a number, and writes it into the stencil where one sees the thing.
pub(super) struct Outliner {
    device: Device,
    module: ShaderModule,
    layout: BindGroupLayout,
    pipelines: HashMap<Corners, RenderPipeline>,
}

impl Outliner {
    /// The number of all things without marks.
    const UNMARKED: u8 = u8::MAX;

    pub fn new(device: &Device) -> Self {
        let source = ShaderSource::Wgsl(Cow::Borrowed(SHADER));
        let entry = |binding, visibility, ty| BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let buffer = |ty| BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, ShaderStages::VERTEX_FRAGMENT, buffer(BufferBindingType::Uniform)),
                entry(1, ShaderStages::VERTEX, buffer(BufferBindingType::Storage { read_only: true })),
                entry(
                    2,
                    ShaderStages::FRAGMENT,
                    BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: false },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(ShaderModuleDescriptor { label: None, source });
        Self { device: device.clone(), module, layout, pipelines: HashMap::new() }
    }

    /// Outlines the things, and gives the number of each. Those that no mark comes close to are left out.
    pub fn draw(
        &mut self,
        commands: &mut CommandEncoder,
        targets: &Targets,
        view: &View,
        moving: &[Moving<'_>],
        marks: &[(&Mark<'_>, Sphere)],
    ) -> Vec<u8> {
        let numbers = number(moving.len(), marks.iter().filter_map(|(mark, _)| mark.on));
        let depth = depth_view(&targets.depth);
        let mut drawings = Vec::new();
        for (thing, &number) in moving.iter().zip(&numbers) {
            for &(mesh, pose) in thing.parts {
                let around = seen_bound(mesh, pose);
                let touches = |mark: &Sphere| mark.center.distance(around.center) <= mark.radius + around.radius;
                if marks.iter().any(|(_, mark)| touches(mark)) {
                    drawings.push((self.prepare(mesh, pose, view, &depth), mesh, number));
                }
            }
        }
        let whole_depth = targets.depth.create_view(&TextureViewDescriptor::default());
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &whole_depth,
                depth_ops: None,
                stencil_ops: Some(Operations { load: LoadOp::Clear(0), store: StoreOp::Store }),
            }),
            ..RenderPassDescriptor::default()
        });
        use_world_depths(&mut pass, targets.depth.size());
        for (drawing, mesh, number) in &drawings {
            pass.set_stencil_reference((*number).into());
            drawing.run(&mut pass, mesh);
        }
        numbers
    }

    fn prepare(&mut self, mesh: &Mesh, pose: Pose<'_>, view: &View, depth: &TextureView) -> Drawing {
        let bones = if pose.bones.is_empty() { None } else { mesh.layout.offset(VertexPart::Bones) };
        let corners = Corners {
            size: mesh.layout.size() as u64,
            has_full_precision: mesh.layout.has_full_precision(),
            bones: bones.map(|offset| offset as u64),
        };
        let pipeline = self.pipeline(corners);
        let from_camera =
            |place: &Transform| matrix(&Transform { translation: place.translation - view.position, ..*place });
        let places: Vec<Mat4> = match bones {
            Some(_) => pose.bones.iter().map(from_camera).collect(),
            None => vec![from_camera(pose.place)],
        };
        let places = places.iter().flat_map(Mat4::to_cols_array).collect::<Vec<_>>();
        let places = buffer(&self.device, &bytes(&places), BufferUsages::STORAGE);
        let [near, far] = view.depths;
        let about = [
            &view.combined().to_cols_array()[..],
            &depths::from_place(view).to_array(),
            &Vec4::new(near, far, 0.0, 0.0).to_array(),
        ]
        .concat();
        let about = buffer(&self.device, &bytes(&about), BufferUsages::UNIFORM);
        let group = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: about.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: places.as_entire_binding() },
                BindGroupEntry { binding: 2, resource: BindingResource::TextureView(depth) },
            ],
        });
        Drawing { pipeline, groups: vec![group] }
    }

    fn pipeline(&mut self, corners: Corners) -> RenderPipeline {
        let Self { device, module, layout, pipelines } = self;
        pipelines.entry(corners).or_insert_with(|| outline_pipeline(device, module, layout, corners)).clone()
    }
}

fn outline_pipeline(
    device: &Device,
    module: &ShaderModule,
    layout: &BindGroupLayout,
    corners: Corners,
) -> RenderPipeline {
    /// How many bytes the parts of four bones have, which their numbers follow.
    const PARTS: u64 = 8;
    let position = if corners.has_full_precision { VertexFormat::Float32x4 } else { VertexFormat::Float16x4 };
    let attribute = |shader_location, offset, format| VertexAttribute { format, offset, shader_location };
    let mut attributes = vec![attribute(0, 0, position)];
    if let Some(bones) = corners.bones {
        attributes.push(attribute(1, bones, VertexFormat::Float16x4));
        attributes.push(attribute(2, bones + PARTS, VertexFormat::Uint8x4));
    }
    let keep = StencilFaceState {
        compare: CompareFunction::Always,
        pass_op: StencilOperation::Replace,
        ..StencilFaceState::IGNORE
    };
    let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        bind_group_layouts: &[Some(layout)],
        ..PipelineLayoutDescriptor::default()
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: Some(&pipeline_layout),
        vertex: VertexState {
            module,
            entry_point: Some(if corners.bones.is_some() { "bent" } else { "still" }),
            compilation_options: PipelineCompilationOptions::default(),
            buffers: &[Some(VertexBufferLayout {
                array_stride: corners.size,
                step_mode: VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        },
        fragment: Some(FragmentState {
            module,
            entry_point: Some("main"),
            compilation_options: PipelineCompilationOptions::default(),
            targets: &[],
        }),
        primitive: PrimitiveState::default(),
        depth_stencil: Some(DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            // The shader compares.
            depth_compare: Some(CompareFunction::Always),
            stencil: StencilState { front: keep, back: keep, read_mask: !0, write_mask: !0 },
            bias: DepthBiasState::default(),
        }),
        multisample: MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// A number for each thing, from 1. Those without marks share the last one, and if more than 254 have marks, so do some of
/// these the one before. 0 is for what does not move.
fn number(count: usize, marked: impl Iterator<Item = usize>) -> Vec<u8> {
    let mut numbers = vec![Outliner::UNMARKED; count];
    let mut next = 1;
    for thing in marked {
        if numbers[thing] == Outliner::UNMARKED {
            numbers[thing] = next;
            next = (next + 1).min(Outliner::UNMARKED - 1);
        }
    }
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_with_marks_have_their_own_numbers() {
        assert_eq!(number(5, [3, 1, 3].into_iter()), [255, 2, 255, 1, 255]);
        let many = number(300, 0..299);
        assert_eq!((many[0], many[253], many[298], many[299]), (1, 254, 254, 255));
    }
}
