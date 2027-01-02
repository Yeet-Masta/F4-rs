//! How far the sky has moved in the picture since the last one.

use glam::{DMat4, Mat4};
use wgpu::{util::DeviceExt, *};

use super::MOVEMENT;
use crate::{
    Frame,
    depths::{DEPTH_FORMAT, NEARER_OR_SAME, use_world_depths},
    geometry_pass::{TARGET_FORMATS, Targets},
    resources::{buffer, bytes},
};

/// One triangle that covers the whole picture, as far away as pixels where there is nothing. The matrix leads from a place
/// in this picture to the one in the last picture, both with the depths of the game, where 1 is far away.
const SHADERS: &str = "\
@group(0) @binding(0) var<uniform> to_last: mat4x4<f32>;
struct Corner { @builtin(position) position: vec4<f32>, @location(0) place: vec2<f32> }
@vertex fn corner(@builtin(vertex_index) corner: u32) -> Corner {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u)) * 2.0 - 1.0;
    return Corner(vec4<f32>(place, 0.0, 1.0), place);
}
@fragment fn pixel(@location(0) place: vec2<f32>) -> @location(0) vec2<f32> {
    let last = to_last * vec4<f32>(place, 1.0, 1.0);
    return (last.xy / last.w - place) * vec2<f32>(0.5, -0.5);
}";

/// The matrix from a place in a picture to the one where it was in the last picture, if it is as far away as the sky. That
/// moves with the camera.
fn to_last(frame: &Frame) -> Mat4 {
    let steady = frame.steady_projection.as_dmat4() * frame.view.view.as_dmat4();
    let last: DMat4 = frame.previous_view.projection.as_dmat4() * frame.previous_view.view.as_dmat4();
    (last * steady.inverse()).as_mat4()
}

/// Writes how the sky has moved.
pub struct SkyMovement {
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
}

impl SkyMovement {
    pub fn new(device: &Device) -> Self {
        let source = ShaderSource::Wgsl(SHADERS.into());
        let module = device.create_shader_module(ShaderModuleDescriptor { label: None, source });
        let target = ColorTargetState { format: TARGET_FORMATS[MOVEMENT], blend: None, write_mask: ColorWrites::ALL };
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(target)],
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: Some(DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(NEARER_OR_SAME),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self { layout: pipeline.get_bind_group_layout(0), pipeline }
    }

    /// Changes the image of movement where nothing was drawn.
    pub fn draw(&self, device: &Device, commands: &mut CommandEncoder, drawn: &Targets, frame: &Frame) {
        let to_last = buffer(device, &bytes(&to_last(frame).to_cols_array()), BufferUsages::UNIFORM);
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[BindGroupEntry { binding: 0, resource: to_last.as_entire_binding() }],
        });
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &super::view(&drawn.images[MOVEMENT]),
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &super::view(&drawn.depth),
                depth_ops: None,
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        use_world_depths(&mut pass, drawn.depth.size());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// An image with one pixel that says that it has moved by the whole picture.
pub fn from_outside(device: &Device, queue: &Queue) -> TextureView {
    const ONE: [u8; 2] = half::f16::ONE.to_le_bytes();
    let descriptor = TextureDescriptor {
        label: None,
        size: Extent3d::default(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TARGET_FORMATS[MOVEMENT],
        usage: TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    let image = device.create_texture_with_data(
        queue,
        &descriptor,
        util::TextureDataOrder::LayerMajor,
        [ONE; 2].as_flattened(),
    );
    super::view(&image)
}
