//! Computes the pixels of an image from those of others.

use f4_formats::shader::Shader;
use glam::Mat4;
use wgpu::*;

use crate::{
    depths::{BEHIND, DEPTH_FORMAT},
    resources::{Resources, buffer, bytes},
    shader::{Program, Result, Stage, Translation, translate_for_picture},
};

/// One triangle that covers the whole screen, as far away as pixels where there is nothing. It tells where in the picture a
/// pixel is, from 0 to 1.
const TRIANGLE: &str = "\
struct Corner { @builtin(position) position: vec4<f32>, @location(1) place: vec4<f32> }
@vertex fn main(@builtin(vertex_index) corner: u32) -> Corner {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u));
    return Corner(vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0), vec4<f32>(place, 0.0, 1.0));
}";

/// A cube from -1 to 1 as a strip of triangles, which the matrix puts somewhere. What would be too far away is as far away
/// as pixels where there is nothing.
const CUBE: &str = "\
@group(0) @binding(0) var<uniform> place: mat4x4<f32>;
@vertex fn main(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
    let sides = vec3<u32>(0x287a, 0x02af, 0x31e3) >> vec3<u32>(corner) & vec3<u32>(1);
    let position = place * vec4<f32>(vec3<f32>(sides) * 2.0 - 1.0, 1.0);
    return vec4<f32>(position.xy, max(position.w - position.z, 0.0), position.w);
}";

/// The pixels that a pass computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// All.
    Screen,
    /// Those where there is something. The pass adds to what is there.
    Things,
    /// Those that a [`Marker`] has marked for a cube. The pass takes the marks away and adds to what is there.
    Marked,
    /// The same, but the pass multiplies what is there.
    Shaded,
}

impl Area {
    fn depth_stencil(self) -> Option<DepthStencilState> {
        let stencil = match self {
            Self::Screen => return None,
            Self::Things => StencilState::default(),
            Self::Marked | Self::Shaded => {
                let (compare, pass_op) = (CompareFunction::NotEqual, StencilOperation::Zero);
                let back = StencilFaceState { compare, pass_op, ..StencilFaceState::IGNORE };
                StencilState { front: StencilFaceState::IGNORE, back, read_mask: !0, write_mask: !0 }
            }
        };
        Some(DepthStencilState { stencil, ..IN_FRONT })
    }
}

/// Lets pixels pass where something is in front of what is drawn, but not where there is nothing.
const IN_FRONT: DepthStencilState = DepthStencilState {
    format: DEPTH_FORMAT,
    depth_write_enabled: Some(false),
    depth_compare: Some(BEHIND),
    stencil: StencilState {
        front: StencilFaceState::IGNORE,
        back: StencilFaceState::IGNORE,
        read_mask: 0,
        write_mask: 0,
    },
    bias: DepthBiasState { constant: 0, slope_scale: 0.0, clamp: 0.0 },
};

/// How shaders get the place of a cube.
fn place_layout(device: &Device) -> BindGroupLayout {
    let ty = BufferBindingType::Uniform;
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: None,
        entries: &[BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX,
            ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    })
}

/// Draws a cube that the matrix puts somewhere in the picture.
fn draw_cube(device: &Device, pass: &mut RenderPass<'_>, layout: &BindGroupLayout, place: Mat4) {
    let place = buffer(device, &bytes(&place.to_cols_array()), BufferUsages::UNIFORM);
    let entries = &[BindGroupEntry { binding: 0, resource: place.as_entire_binding() }];
    pass.set_bind_group(0, &device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries }), &[]);
    pass.draw(0..14, 0..1);
}

const STRIP: PrimitiveState = PrimitiveState {
    topology: PrimitiveTopology::TriangleStrip,
    strip_index_format: None,
    front_face: FrontFace::Ccw,
    cull_mode: None,
    unclipped_depth: false,
    polygon_mode: PolygonMode::Fill,
    conservative: false,
};

fn module(device: &Device, source: &str) -> ShaderModule {
    device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(source.into()) })
}

/// Marks the pixels that are inside a cube, for [`Area::Marked`].
///
/// Each side that is behind what one sees turns the mark over. So it stays where only the far sides are behind it.
pub struct Marker {
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
}

impl Marker {
    /// `targets` are the images of the pass, which stay as they are.
    pub fn new(device: &Device, targets: &[TextureFormat]) -> Self {
        let layout = place_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let targets: Vec<_> = targets
            .iter()
            .map(|&format| Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::empty() }))
            .collect();
        let turn_over = StencilFaceState { pass_op: StencilOperation::Invert, ..StencilFaceState::IGNORE };
        let stencil = StencilState { front: turn_over, back: turn_over, read_mask: !0, write_mask: !0 };
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &module(device, CUBE),
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &module(device, "@fragment fn main() {}"),
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            primitive: STRIP,
            depth_stencil: Some(DepthStencilState { stencil, ..IN_FRONT }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, layout }
    }

    /// Marks what is inside a cube.
    pub fn draw(&self, device: &Device, pass: &mut RenderPass<'_>, cube: Mat4) {
        pass.set_pipeline(&self.pipeline);
        draw_cube(device, pass, &self.layout, cube);
    }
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
    /// `depth_slot` is the texture with the depth, if the shader reads it.
    pub fn new(
        device: &Device,
        shader: &Shader,
        targets: &[TextureFormat],
        depth_slot: Option<u32>,
        area: Area,
    ) -> Result<Self> {
        let translation = translate_for_picture(&Program::read(shader.code)?, 0, depth_slot)?;
        let entries = translation.bindings.iter().map(|binding| binding.layout_with_depth(Stage::Pixel, depth_slot));
        let entries: Vec<_> = entries.collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let is_cube = matches!(area, Area::Marked | Area::Shaded);
        let place_layout = place_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[is_cube.then_some(&place_layout), Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let vertex = module(device, if is_cube { CUBE } else { TRIANGLE });
        let pixel = module(device, &translation.source);
        let sum = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
        let add = sum(BlendFactor::One, BlendFactor::One);
        let blend = match area {
            Area::Screen => None,
            Area::Things | Area::Marked => Some(BlendState { color: add, alpha: add }),
            Area::Shaded => Some(BlendState {
                color: sum(BlendFactor::Dst, BlendFactor::Zero),
                alpha: sum(BlendFactor::One, BlendFactor::Zero),
            }),
        };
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
            primitive: if is_cube {
                PrimitiveState { cull_mode: Some(Face::Front), ..STRIP }
            } else {
                PrimitiveState::default()
            },
            depth_stencil: area.depth_stencil(),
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
            draw_cube(device, pass, &self.place_layout, place);
        } else {
            pass.draw(0..3, 0..1);
        }
        Ok(())
    }
}

/// Starts to draw into images that are black at first. Without depth, a pass can only draw to the whole screen. The depth
/// stays as it is, but not what is stored with it.
pub fn begin<'a>(
    commands: &'a mut CommandEncoder,
    targets: &[&TextureView],
    depth: Option<&TextureView>,
) -> RenderPass<'a> {
    start(commands, targets, depth, LoadOp::Clear(Color::TRANSPARENT))
}

/// As `begin`, but adds to what is in the images.
pub fn resume<'a>(commands: &'a mut CommandEncoder, targets: &[&TextureView], depth: &TextureView) -> RenderPass<'a> {
    start(commands, targets, Some(depth), LoadOp::Load)
}

fn start<'a>(
    commands: &'a mut CommandEncoder,
    targets: &[&TextureView],
    depth: Option<&TextureView>,
    load: LoadOp<Color>,
) -> RenderPass<'a> {
    let attachments = targets.iter().map(|view| {
        Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load, store: StoreOp::Store },
        })
    });
    let attachments: Vec<_> = attachments.collect();
    commands.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &attachments,
        depth_stencil_attachment: depth.map(|view| RenderPassDepthStencilAttachment {
            view,
            depth_ops: None,
            stencil_ops: Some(Operations { load: LoadOp::Clear(0), store: StoreOp::Discard }),
        }),
        ..RenderPassDescriptor::default()
    })
}
