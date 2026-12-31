//! Computes the pixels of an image from those of others.

use f4_formats::shader::Shader;
use glam::Mat4;
use wgpu::*;

use crate::{
    geometry_pass::DEPTH_FORMAT,
    resources::{Resources, buffer, bytes},
    shader::{Program, Result, Stage, Translation, translate},
};

/// One triangle that covers the whole screen, as far away as pixels where there is nothing.
const TRIANGLE: &str = "\
@vertex fn main(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u));
    return vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 1.0, 1.0);
}";

/// A cube from -1 to 1 as a strip of triangles, which the matrix puts somewhere. What would be too far away is as far away
/// as pixels where there is nothing.
const CUBE: &str = "\
@group(0) @binding(0) var<uniform> place: mat4x4<f32>;
@vertex fn main(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
    let sides = vec3<u32>(0x287a, 0x02af, 0x31e3) >> vec3<u32>(corner) & vec3<u32>(1);
    let position = place * vec4<f32>(vec3<f32>(sides) * 2.0 - 1.0, 1.0);
    return vec4<f32>(position.xy, min(position.z, position.w), position.w);
}";

/// The pixels that a pass computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// All.
    Screen,
    /// Those where there is something. The pass adds to what is there.
    Things,
    /// Those where something is in front of the far sides of a cube. The pass adds to what is there.
    Cube,
}

/// Runs a shader for pixels.
pub struct ScreenPass {
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
    /// For the matrix of a cube.
    place_layout: BindGroupLayout,
    translation: Translation,
}

impl ScreenPass {
    /// `depth_slot` is the texture with the depth.
    pub fn new(
        device: &Device,
        shader: &Shader,
        targets: &[TextureFormat],
        depth_slot: u32,
        area: Area,
    ) -> Result<Self> {
        let translation = translate(&Program::read(shader.code)?, 0)?;
        let entries = translation.bindings.iter().map(|binding| {
            let mut entry = binding.layout(Stage::Pixel);
            // Depth cannot be smoothed.
            if binding.slot == depth_slot {
                match &mut entry.ty {
                    BindingType::Texture { sample_type, .. } => {
                        *sample_type = TextureSampleType::Float { filterable: false };
                    }
                    BindingType::Sampler(kind) => *kind = SamplerBindingType::NonFiltering,
                    _ => {}
                }
            }
            entry
        });
        let entries: Vec<_> = entries.collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let place_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[(area == Area::Cube).then_some(&place_layout), Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let [vertex, pixel] = [if area == Area::Cube { CUBE } else { TRIANGLE }, &translation.source].map(|source| {
            let source = ShaderSource::Wgsl(source.into());
            device.create_shader_module(ShaderModuleDescriptor { label: None, source })
        });
        let add = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, ..Default::default() };
        let blend = (area != Area::Screen).then_some(BlendState { color: add, alpha: add });
        let targets: Vec<_> = targets
            .iter()
            .map(|&format| Some(ColorTargetState { format, blend, write_mask: ColorWrites::ALL }))
            .collect();
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &vertex,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &pixel,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            primitive: match area {
                Area::Cube => PrimitiveState {
                    topology: PrimitiveTopology::TriangleStrip,
                    cull_mode: Some(Face::Front),
                    ..PrimitiveState::default()
                },
                _ => PrimitiveState::default(),
            },
            depth_stencil: (area != Area::Screen).then(|| DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                // Not where there is nothing.
                depth_compare: Some(CompareFunction::Greater),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self { pipeline, layout, place_layout, translation })
    }

    /// Draws. A pass for a cube needs to know where it is in the picture.
    pub fn draw(
        &self,
        device: &Device,
        pass: &mut RenderPass<'_>,
        cube: Option<Mat4>,
        resources: &Resources<'_>,
    ) -> Result<()> {
        let group = resources.bind(device, &self.layout, &self.translation)?;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &group, &[]);
        if let Some(place) = cube {
            let place = buffer(device, &bytes(&place.to_cols_array()), BufferUsages::UNIFORM);
            let entries = &[BindGroupEntry { binding: 0, resource: place.as_entire_binding() }];
            let layout = &self.place_layout;
            pass.set_bind_group(
                0,
                &device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries }),
                &[],
            );
            pass.draw(0..14, 0..1);
        } else {
            pass.draw(0..3, 0..1);
        }
        Ok(())
    }
}

/// Starts to draw into images that are black at first. Without depth, a pass can only draw to the whole screen.
pub fn begin<'a>(
    commands: &'a mut CommandEncoder,
    targets: &[&TextureView],
    depth: Option<&TextureView>,
) -> RenderPass<'a> {
    let attachments = targets.iter().map(|view| {
        Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
        })
    });
    let attachments: Vec<_> = attachments.collect();
    commands.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &attachments,
        depth_stencil_attachment: depth.map(|view| RenderPassDepthStencilAttachment {
            view,
            depth_ops: None,
            stencil_ops: None,
        }),
        ..RenderPassDescriptor::default()
    })
}
