//! Computes each pixel of an image from those of others.

use f4_formats::shader::Shader;
use wgpu::*;

use crate::{
    resources::Resources,
    shader::{Program, Result, Stage, Translation, translate},
};

/// One triangle that covers the whole screen, as far away as something can be without being the sky.
const TRIANGLE: &str = "\
@vertex fn main(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u));
    return vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.99999988, 1.0);
}";

/// Runs a shader for each pixel.
pub struct ScreenPass {
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
    translation: Translation,
}

impl ScreenPass {
    /// `depth_slot` is the texture with the depth. With `behind_things`, there are only pixels where there is something,
    /// and what the shader gives is added to what is there.
    pub fn new(
        device: &Device,
        shader: &Shader,
        targets: &[TextureFormat],
        depth_slot: u32,
        behind_things: Option<TextureFormat>,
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
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[None, Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let [vertex, pixel] = [TRIANGLE, &translation.source].map(|source| {
            let source = ShaderSource::Wgsl(source.into());
            device.create_shader_module(ShaderModuleDescriptor { label: None, source })
        });
        let add = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, ..Default::default() };
        let blend = behind_things.map(|_| BlendState { color: add, alpha: add });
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
            primitive: PrimitiveState::default(),
            depth_stencil: behind_things.map(|format| DepthStencilState {
                format,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self { pipeline, layout, translation })
    }

    /// Clears the images and draws. `depth` must be there if the pass is for things only.
    pub fn draw(
        &self,
        device: &Device,
        commands: &mut CommandEncoder,
        targets: &[&TextureView],
        depth: Option<&TextureView>,
        resources: &Resources<'_>,
    ) -> Result<()> {
        let group = resources.bind(device, &self.layout, &self.translation)?;
        let attachments = targets.iter().map(|view| {
            Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
            })
        });
        let attachments: Vec<_> = attachments.collect();
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &attachments,
            depth_stencil_attachment: depth.map(|view| RenderPassDepthStencilAttachment {
                view,
                depth_ops: None,
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &group, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}
