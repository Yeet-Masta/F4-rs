//! Draws flat shapes over a picture with shaders for corners and pixels.

use f4_formats::shader::{Shader, ShaderGroup};
use wgpu::*;

use crate::{
    FrameBuffer,
    finish_pass::Source,
    resources::{Constants, Resources, buffer, bytes, group},
    shader::{Error, Program, Result, Stage, Translation, translate, translate_for_picture},
};

/// A corner of a shape: its place, and a second list of numbers, whose meaning depends on the shader.
pub type Corner = [[f32; 4]; 2];

/// The constants for a shader.
#[derive(Clone, Copy)]
pub enum Given<'a> {
    /// With their numbers, as the shader says itself where it has which.
    Numbered(&'a [(usize, [f32; 4])]),
    /// One after the other.
    InOrder(&'a [[f32; 4]]),
}

/// A square over the whole picture, or where a shader moves it. The second list has the place in a texture, from 0 to 1.
pub const SQUARE: [Corner; 6] = {
    const LEFT_TOP: Corner = [[-1.0, 1.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]];
    const RIGHT_TOP: Corner = [[1.0, 1.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]];
    const LEFT_BOTTOM: Corner = [[-1.0, -1.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]];
    const RIGHT_BOTTOM: Corner = [[1.0, -1.0, 0.0, 1.0], [1.0, 1.0, 0.0, 1.0]];
    [LEFT_TOP, RIGHT_TOP, LEFT_BOTTOM, LEFT_BOTTOM, RIGHT_TOP, RIGHT_BOTTOM]
};

/// One of the two stages of a [`ShapePass`].
struct Half<'a> {
    shader: &'a Shader<'a>,
    translation: Translation,
    layout: BindGroupLayout,
}

impl<'a> Half<'a> {
    fn new(device: &Device, shader: &'a Shader<'a>, stage: Stage, depth_slot: Option<u32>) -> Result<Self> {
        let program = Program::read(shader.code)?;
        let translation = match depth_slot {
            Some(_) => translate_for_picture(&program, 0, depth_slot)?,
            None => translate(&program, 0)?,
        };
        let entries = translation.bindings.iter().map(|binding| binding.layout_with_depth(stage, depth_slot));
        let entries: Vec<_> = entries.collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        Ok(Self { shader, translation, layout })
    }

    fn module(&self, device: &Device) -> ShaderModule {
        let source = ShaderSource::Wgsl(self.translation.source.as_str().into());
        device.create_shader_module(ShaderModuleDescriptor { label: None, source })
    }

    fn bind(&self, device: &Device, constants: Given<'_>, mut resources: Resources<'_>) -> Result<BindGroup> {
        let values = match constants {
            Given::Numbered(constants) => {
                let mut values = Constants::new(self.shader, group::GEOMETRY);
                constants.iter().for_each(|(constant, numbers)| values.set(*constant, numbers));
                values.values
            }
            Given::InOrder(constants) => constants.as_flattened().to_vec(),
        };
        resources.constants = vec![(group::GEOMETRY, values)];
        resources.bind(device, &self.layout, &self.translation)
    }
}

/// Draws shapes.
pub struct ShapePass<'a> {
    device: Device,
    frame: FrameBuffer,
    pipeline: RenderPipeline,
    corners: Half<'a>,
    pixels: Half<'a>,
}

impl<'a> ShapePass<'a> {
    /// Takes the shaders of a group. `depth_slot` is the texture with the depth, if the shader for pixels reads it.
    pub fn new(
        device: &Device,
        frame: &FrameBuffer,
        groups: &'a [ShaderGroup<'a>],
        group: usize,
        target: ColorTargetState,
        depth_slot: Option<u32>,
    ) -> Result<Self> {
        let missing = || Error::Unsupported(format!("a package without shaders in group {group}"));
        let shaders = groups.get(group).and_then(|group| Some((group.vertex.first()?, group.pixel.first()?)));
        let (corners, pixels) = shaders.ok_or_else(missing)?;
        let corners = Half::new(device, corners, Stage::Vertex, None)?;
        let pixels = Half::new(device, pixels, Stage::Pixel, depth_slot)?;
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&corners.layout), Some(&pixels.layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let compilation_options = PipelineCompilationOptions::default();
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &corners.module(device),
                entry_point: None,
                compilation_options: compilation_options.clone(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: size_of::<Corner>() as u64,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                })],
            },
            fragment: Some(FragmentState {
                module: &pixels.module(device),
                entry_point: None,
                compilation_options,
                targets: &[Some(target)],
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self { device: device.clone(), frame: frame.clone(), pipeline, corners, pixels })
    }

    /// Draws shapes. The constants are those for corners and those for pixels.
    pub fn draw(
        &self,
        pass: &mut RenderPass<'_>,
        shapes: &[Corner],
        [for_corners, for_pixels]: [Given<'_>; 2],
        sources: &[Source<'_>],
        sampler: &Sampler,
    ) -> Result<()> {
        let Self { device, frame, .. } = self;
        let textures: Vec<_> = sources.iter().map(|&(slot, image, _)| (slot, image)).collect();
        let sampler = |slot| sources.iter().find(|&&(place, ..)| place == slot).map_or(sampler, |&(.., own)| own);
        let resources = || Resources { frame, constants: Vec::new(), textures: &textures, sampler: &sampler };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.corners.bind(device, for_corners, resources())?, &[]);
        pass.set_bind_group(1, &self.pixels.bind(device, for_pixels, resources())?, &[]);
        let corners = buffer(device, &bytes(shapes.as_flattened().as_flattened()), BufferUsages::VERTEX);
        pass.set_vertex_buffer(0, corners.slice(..));
        pass.draw(0..shapes.len() as u32, 0..1);
        Ok(())
    }
}
