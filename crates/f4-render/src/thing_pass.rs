//! Draws something into an image of its own, which is clear around it, such as an item that a menu shows.

use f4_formats::shader::ShaderGroup;

use wgpu::*;

use crate::{
    Frame, FrameBuffer, View, draw_layers,
    finish_pass::{
        SCREEN_FORMAT,
        screens::{Glow, Part, PartColors, ScreenEffects, parts},
    },
    frame::Fog,
    geometry_pass::{GeometryPass, Object, Targets, new_target},
    layer::Layer,
    light::{LightPass, LightTargets, Lights},
    shader::Result,
    shadow_pass::Caster,
};

const SHADER: &str = include_str!("thing_pass/cut_out.wgsl");

/// What a picture of a thing consists of.
pub struct Thing<'a> {
    /// What is solid, from [`ThingPass::geometry`].
    pub objects: &'a [Object<'a>],
    /// What one can see through, and effects.
    pub layers: &'a [Layer<'a>],
    /// What throws shadows, if a lamp has any.
    pub casters: &'a [Caster],
    /// What lights it.
    pub lights: &'a Lights,
    /// How it shines, with the colors for that, and whether the player wears power armor. Without this it looks as it
    /// does in the world.
    pub glow: Option<(Glow, PartColors, bool)>,
}

/// Draws things before a camera of their own.
///
/// It does not touch the frame of the world: whoever draws that can do so before or after.
pub struct ThingPass<'a> {
    device: Device,
    frame: FrameBuffer,
    /// Prepares what is solid.
    pub geometry: GeometryPass<'a>,
    light: LightPass<'a>,
    effects: ScreenEffects<'a>,
    targets: Targets,
    lit: LightTargets,
    /// What one sees if nothing was chosen to shine.
    nothing: Texture,
    layout: BindGroupLayout,
    cut_out: RenderPipeline,
}

impl<'a> ThingPass<'a> {
    /// Takes all groups of the game's shaders, for images with so many pixels.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(
        (device, queue): (&Device, &Queue),
        groups: &'a [ShaderGroup<'a>],
        [width, height]: [u32; 2],
    ) -> Result<Self> {
        let frame = FrameBuffer::new(device);
        let (layout, cut_out) = cut_out(device);
        Ok(Self {
            geometry: GeometryPass::new(device, queue, groups, &frame)?,
            light: LightPass::new(device, groups, &frame)?,
            effects: ScreenEffects::new(device, groups, &frame)?,
            targets: Targets::new(device, width, height),
            lit: LightTargets::new(device, width, height),
            nothing: new_target(device, 1, 1, SCREEN_FORMAT),
            layout,
            cut_out,
            frame,
            device: device.clone(),
        })
    }

    /// Changes the size of the images, in pixels.
    pub fn resize(&mut self, [width, height]: [u32; 2]) {
        self.targets = Targets::new(&self.device, width, height);
        self.lit = LightTargets::new(&self.device, width, height);
    }

    /// The frame that the shaders of this pass know. Other passes need it to prepare layers and casters for it.
    pub fn frame(&self) -> &FrameBuffer {
        &self.frame
    }

    /// How far away things are in the last image. Effects need it to be prepared.
    pub fn depth(&self) -> &Texture {
        &self.targets.depth
    }

    /// Draws a thing and gives its image: colors as screens show them, multiplied with how much they hide.
    ///
    /// # Errors
    ///
    /// If a shader for it is missing or cannot be translated.
    pub fn draw(
        &mut self,
        (queue, commands): (&Queue, &mut CommandEncoder),
        view: &View,
        thing: &Thing<'_>,
    ) -> Result<Texture> {
        let Thing { objects, layers, casters, lights, glow } = thing;
        self.frame.set(queue, &Frame::still(view, Fog::default()));
        let size = [self.lit.image.width(), self.lit.image.height()];
        self.geometry.draw(commands, &self.targets, view, *objects);
        self.light.draw(commands, &self.targets, &self.lit, view, lights, *casters)?;
        draw_layers(commands, &self.lit.image, &self.targets.depth, *layers);
        let image = self.cut(commands, size);
        let Some((glow, colors, is_in_armor)) = glow else { return Ok(image) };
        let [picture, mask] = [&image, &self.nothing].map(whole);
        let normals = whole(&self.targets.images[1]);
        let part = Part { picture: &picture, mask: &mask, normals: &normals, colors: &picture };
        self.effects.draw_parts(commands, size, &part, &parts(size, glow, colors, *is_in_armor))
    }

    /// Takes what was drawn out of the black around it, and makes colors for screens from light.
    fn cut(&self, commands: &mut CommandEncoder, [width, height]: [u32; 2]) -> Texture {
        let image = new_target(&self.device, width, height, SCREEN_FORMAT);
        let depth = crate::depths::depth_view(&self.targets.depth);
        let resources = [whole(&self.lit.image), depth];
        let entries = [0, 1].map(|binding| BindGroupEntry {
            binding,
            resource: BindingResource::TextureView(&resources[binding as usize]),
        });
        let descriptor = BindGroupDescriptor { label: None, layout: &self.layout, entries: &entries };
        let group = self.device.create_bind_group(&descriptor);
        let view = whole(&image);
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
            })],
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&self.cut_out);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        image
    }
}

fn whole(image: &Texture) -> TextureView {
    image.create_view(&TextureViewDescriptor::default())
}

fn cut_out(device: &Device) -> (BindGroupLayout, RenderPipeline) {
    let module =
        device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(SHADER.into()) });
    let entry = |binding, sample_type| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture { sample_type, view_dimension: TextureViewDimension::D2, multisampled: false },
        count: None,
    };
    let entries = [entry(0, TextureSampleType::Float { filterable: false }), entry(1, TextureSampleType::Depth)];
    let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
    let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        bind_group_layouts: &[Some(&layout)],
        ..PipelineLayoutDescriptor::default()
    });
    let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: Some(&pipeline_layout),
        vertex: VertexState {
            module: &module,
            entry_point: Some("corner"),
            compilation_options: PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: PrimitiveState::default(),
        depth_stencil: None,
        multisample: MultisampleState::default(),
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("pixel"),
            compilation_options: PipelineCompilationOptions::default(),
            targets: &[Some(SCREEN_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    (layout, pipeline)
}
