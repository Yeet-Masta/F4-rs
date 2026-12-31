//! Runs shaders on the processor, with `llvmpipe`.

use std::{borrow::Cow, pin::pin, task::Context, time::Duration};

use f4_render::shader::{Binding, BindingKind, Component, Dimension, STORAGE_FORMAT, Stage};
use wgpu::*;

use super::rewrite::{Value, words};

const WIDTH: u32 = 16;
const HEIGHT: u32 = 8;
const PIXEL: u32 = 16;
const ROW: u32 = 256;
/// How many numbers a picture has.
pub const TARGET_SIZE: usize = (HEIGHT * ROW / 4) as usize;
const BUFFER: u64 = 1 << 16;
const TEXTURE: u32 = 16;
const TARGET: TextureFormat = TextureFormat::Rgba32Uint;

/// Waits for something that `wgpu` has ready at once.
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(std::task::Waker::noop()))
        {
            return value;
        }
    }
}

/// Numbers that look random.
pub struct Random(pub u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 32) as u32
    }

    fn part(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1 << 24) as f32
    }

    /// The bits of a number that shaders often get.
    fn constant(&mut self, small: bool, positive: bool) -> u32 {
        match self.next() % 16 {
            0 => 0,
            1 => 1.0f32.to_bits(),
            2 => 1,
            3 => 0x3f00_0000,
            _ if small => self.next() % 4,
            4..=7 => self.part().to_bits(),
            8 => (self.part() * 100.0).to_bits(),
            _ if positive => (self.part() * 2.0).to_bits(),
            _ => (self.part() * 4.0 - 2.0).to_bits(),
        }
    }
}

pub struct Runner {
    device: Device,
    queue: Queue,
}

/// What a shader is run with.
pub struct Setting<'a> {
    pub stage: Stage,
    pub bindings: &'a [Binding],
    pub inputs: &'a [Value],
    pub flat: u32,
    pub targets: usize,
    /// Each of these gives other data. That of the first has no negative numbers.
    pub seeds: &'a [u64],
    pub small: bool,
}

impl Runner {
    pub fn new() -> Self {
        // Threads of a shader that write to the same place shall always do so in the same order.
        // SAFETY: This is the only test in this program, and it has started no threads yet.
        unsafe { std::env::set_var("LP_NUM_THREADS", "0") };
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
        let is_processor = |adapter: &&Adapter| adapter.get_info().device_type == DeviceType::Cpu;
        let adapter = adapters.iter().find(is_processor).expect("no llvmpipe");
        let (device, queue) = wait(adapter.request_device(&DeviceDescriptor {
            required_features: Features::PASSTHROUGH_SHADERS
                | Features::SHADER_EARLY_DEPTH_TEST
                | Features::FLOAT32_FILTERABLE
                | Features::TEXTURE_FORMAT_16BIT_NORM,
            required_limits: adapter.limits(),
            // SAFETY: Both shaders come from this test, and run on the processor.
            experimental_features: unsafe { ExperimentalFeatures::enabled() },
            ..DeviceDescriptor::default()
        }))
        .unwrap();
        Self { device, queue }
    }

    pub fn wgsl(&self, source: &str) -> ShaderModule {
        let source = ShaderSource::Wgsl(Cow::Borrowed(source));
        self.device.create_shader_module(ShaderModuleDescriptor { label: None, source })
    }

    pub fn spirv(&self, words: &[u32], threads: (u32, u32, u32)) -> ShaderModule {
        let entry_points =
            Cow::Owned(vec![PassthroughShaderEntryPoint { name: "main".into(), workgroup_size: threads }]);
        let shader =
            ShaderModuleDescriptorPassthrough { entry_points, spirv: Some(words.into()), ..Default::default() };
        // SAFETY: The shader is what a translator made, and `vkd3d-shader` makes valid ones.
        unsafe { self.device.create_shader_module_passthrough(shader) }
    }

    /// Runs shaders with the same data, and gives all that each of them wrote.
    pub fn run(&self, shaders: &[ShaderModule], setting: &Setting<'_>) -> Vec<Vec<u32>> {
        let device = &self.device;
        let entries: Vec<_> = setting.bindings.iter().map(|binding| binding.layout(setting.stage)).collect();
        // Shaders for pixels write their buffers here, which are ones to read in the original.
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let mut groups = vec![Some(&layout)];
        if setting.stage == Stage::Pixel {
            groups.insert(0, None);
        }
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &groups,
            ..PipelineLayoutDescriptor::default()
        });
        let results = shaders.iter().map(|shader| {
            let pipeline = match setting.stage {
                Stage::Pixel => Pipeline::Draw(self.drawing(shader, &pipeline_layout, setting)),
                _ => Pipeline::Compute(self.computing(shader, &pipeline_layout)),
            };
            setting.seeds.iter().flat_map(|&seed| self.run_once(&pipeline, &layout, setting, seed)).collect()
        });
        results.collect()
    }

    fn run_once(&self, pipeline: &Pipeline, layout: &BindGroupLayout, setting: &Setting<'_>, seed: u64) -> Vec<u32> {
        let device = &self.device;
        let small = setting.small;
        let resources: Vec<_> =
            setting.bindings.iter().map(|binding| self.resource(binding, setting.stage, seed, small)).collect();
        let mut written = Vec::new();
        for (binding, resource) in setting.bindings.iter().zip(&resources) {
            match resource {
                Resource::Buffer(buffer) if binding.kind == BindingKind::StorageBuffer => {
                    written.push(Written::Buffer(buffer.clone()));
                }
                Resource::Texture(texture, _) if binding.kind == BindingKind::StorageTexture => {
                    written.push(Written::Texture(texture.clone()));
                }
                _ => {}
            }
        }
        let entries = setting.bindings.iter().zip(&resources).map(|(binding, resource)| BindGroupEntry {
            binding: binding.number,
            resource: match resource {
                Resource::Buffer(buffer) => match binding.kind {
                    BindingKind::Constants(size) => BindingResource::Buffer(BufferBinding {
                        buffer,
                        offset: 0,
                        size: BufferSize::new(u64::from(size) * 16),
                    }),
                    _ => buffer.as_entire_binding(),
                },
                Resource::Texture(_, view) => BindingResource::TextureView(view),
                Resource::Sampler(sampler) => BindingResource::Sampler(sampler),
            },
        });
        let entries: Vec<_> = entries.collect();
        let group = device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &entries });
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        match pipeline {
            Pipeline::Draw(pipeline) => {
                let targets = self.draw(&mut commands, pipeline, &group, setting.targets, seed);
                written.extend(targets.into_iter().map(Written::Texture));
            }
            Pipeline::Compute(pipeline) => {
                let mut pass = commands.begin_compute_pass(&ComputePassDescriptor::default());
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(2, 2, 1);
            }
        }
        self.read(commands, &written)
    }

    fn computing(&self, shader: &ShaderModule, layout: &PipelineLayout) -> ComputePipeline {
        self.device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: Some(layout),
            module: shader,
            entry_point: Some("main"),
            compilation_options: PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    fn drawing(&self, shader: &ShaderModule, layout: &PipelineLayout, setting: &Setting<'_>) -> RenderPipeline {
        let corners = self.wgsl(&corners(setting));
        let targets = vec![Some(ColorTargetState::from(TARGET)); setting.targets];
        self.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(layout),
            vertex: VertexState {
                module: &corners,
                entry_point: Some("main"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: shader,
                entry_point: Some("main"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    /// Draws one triangle that shows its front and one that shows its back.
    fn draw(
        &self,
        commands: &mut CommandEncoder,
        pipeline: &RenderPipeline,
        group: &BindGroup,
        targets: usize,
        seed: u64,
    ) -> Vec<Texture> {
        let targets: Vec<_> = (0..targets)
            .map(|_| {
                self.device.create_texture(&TextureDescriptor {
                    label: None,
                    size: Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: TARGET,
                    usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
            })
            .collect();
        let views: Vec<_> =
            targets.iter().map(|target| target.create_view(&TextureViewDescriptor::default())).collect();
        let attachments: Vec<_> = views
            .iter()
            .map(|view| {
                let ops = Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store };
                Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops })
            })
            .collect();
        let mut pass =
            commands.begin_render_pass(&RenderPassDescriptor { color_attachments: &attachments, ..Default::default() });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        let first = seed as u32 * 6;
        pass.draw(first..first + 6, 0..1);
        drop(pass);
        targets
    }

    /// Waits until all is computed and reads it.
    fn read(&self, mut commands: CommandEncoder, written: &[Written]) -> Vec<u32> {
        let copies: Vec<_> = written
            .iter()
            .map(|written| {
                let size = match written {
                    Written::Buffer(buffer) => buffer.size(),
                    Written::Texture(texture) => u64::from(ROW * texture.height()),
                };
                let usage = BufferUsages::COPY_DST | BufferUsages::MAP_READ;
                let copy = self.device.create_buffer(&BufferDescriptor {
                    label: None,
                    size,
                    usage,
                    mapped_at_creation: false,
                });
                match written {
                    Written::Buffer(buffer) => commands.copy_buffer_to_buffer(buffer, 0, &copy, 0, size),
                    Written::Texture(texture) => commands.copy_texture_to_buffer(
                        texture.as_image_copy(),
                        TexelCopyBufferInfo {
                            buffer: &copy,
                            layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROW), rows_per_image: None },
                        },
                        texture.size(),
                    ),
                }
                copy
            })
            .collect();
        self.queue.submit([commands.finish()]);
        for copy in &copies {
            copy.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        }
        // A wrong translation may never end.
        let timeout = Some(Duration::from_secs(20));
        self.device.poll(PollType::Wait { submission_index: None, timeout }).unwrap();
        let mut result = Vec::new();
        for copy in &copies {
            let data = copy.slice(..).get_mapped_range().unwrap();
            result.extend(words(&data));
        }
        result
    }

    fn resource(&self, binding: &Binding, stage: Stage, seed: u64, small: bool) -> Resource {
        let mut random = Random(seed << 8 | u64::from(binding.number));
        for _ in 0..4 {
            random.next();
        }
        match binding.kind {
            BindingKind::Constants(_) | BindingKind::Buffer | BindingKind::StorageBuffer => {
                let usage = match binding.kind {
                    BindingKind::Constants(_) => BufferUsages::UNIFORM,
                    _ => BufferUsages::STORAGE,
                };
                let is_step = stage == Stage::Compute && matches!(binding.kind, BindingKind::Constants(_));
                let mut number = || match is_step {
                    // Sizes of what each thread writes. Threads that write to the same place would race.
                    true if seed == 0 => random.next() % 4 * 64 + 64,
                    true => random.constant(small, false).max(64),
                    false => random.constant(small, seed == 0),
                };
                let data: Vec<_> = (0..BUFFER / 4).flat_map(|_| number().to_le_bytes()).collect();
                let usage = usage | BufferUsages::COPY_DST | BufferUsages::COPY_SRC;
                let descriptor = BufferDescriptor { label: None, size: BUFFER, usage, mapped_at_creation: false };
                let buffer = self.device.create_buffer(&descriptor);
                self.queue.write_buffer(&buffer, 0, &data);
                Resource::Buffer(buffer)
            }
            BindingKind::Sampler { compares } => {
                let is_even = binding.slot % 2 == 0;
                let filter = if is_even { FilterMode::Linear } else { FilterMode::Nearest };
                Resource::Sampler(self.device.create_sampler(&SamplerDescriptor {
                    address_mode_u: if is_even { AddressMode::Repeat } else { AddressMode::ClampToEdge },
                    address_mode_v: AddressMode::MirrorRepeat,
                    mag_filter: filter,
                    min_filter: filter,
                    mipmap_filter: if is_even { MipmapFilterMode::Linear } else { MipmapFilterMode::Nearest },
                    compare: compares.then_some(CompareFunction::LessEqual),
                    ..SamplerDescriptor::default()
                }))
            }
            BindingKind::Texture { dimension, component, is_depth } => {
                let format = match component {
                    _ if is_depth => TextureFormat::Depth16Unorm,
                    Component::Float => TextureFormat::Rgba32Float,
                    Component::Int => TextureFormat::Rgba32Sint,
                    Component::Uint => TextureFormat::Rgba32Uint,
                };
                self.texture(dimension, format, &mut random)
            }
            BindingKind::StorageTexture => {
                let texture = self.device.create_texture(&TextureDescriptor {
                    label: None,
                    size: Extent3d { width: 32, height: 32, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: STORAGE_FORMAT,
                    usage: TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                });
                let view = texture.create_view(&TextureViewDescriptor::default());
                Resource::Texture(texture, view)
            }
        }
    }

    fn texture(&self, dimension: Dimension, format: TextureFormat, random: &mut Random) -> Resource {
        let (dimension, layers, view) = match dimension {
            Dimension::D1 | Dimension::D1Array => (TextureDimension::D1, 1, TextureViewDimension::D1),
            Dimension::D2 => (TextureDimension::D2, 1, TextureViewDimension::D2),
            Dimension::D3 => (TextureDimension::D3, TEXTURE, TextureViewDimension::D3),
            Dimension::Cube => (TextureDimension::D2, 6, TextureViewDimension::Cube),
            Dimension::D2Array => (TextureDimension::D2, 4, TextureViewDimension::D2Array),
            Dimension::CubeArray => (TextureDimension::D2, 12, TextureViewDimension::CubeArray),
        };
        let size = Extent3d { width: TEXTURE, height: TEXTURE, depth_or_array_layers: layers };
        let levels = 4;
        let texture = self.device.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension,
            format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for level in 0..levels {
            let size = size.mip_level_size(level, dimension);
            let count = size.width * size.height * size.depth_or_array_layers;
            let (data, pixel): (Vec<u8>, u32) = match format {
                TextureFormat::Depth16Unorm => {
                    ((0..count).flat_map(|_| (random.next() as u16).to_le_bytes()).collect(), 2)
                }
                TextureFormat::Rgba32Float => {
                    ((0..count * 4).flat_map(|_| random.part().to_le_bytes()).collect(), PIXEL)
                }
                _ => ((0..count * 4).flat_map(|_| (random.next() % 256).to_le_bytes()).collect(), PIXEL),
            };
            self.queue.write_texture(
                TexelCopyTextureInfo { mip_level: level, ..texture.as_image_copy() },
                &data,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.width * pixel),
                    rows_per_image: Some(size.height),
                },
                size,
            );
        }
        let view = texture.create_view(&TextureViewDescriptor { dimension: Some(view), ..Default::default() });
        Resource::Texture(texture, view)
    }
}

enum Pipeline {
    Draw(RenderPipeline),
    Compute(ComputePipeline),
}

enum Resource {
    Buffer(Buffer),
    Texture(Texture, TextureView),
    Sampler(Sampler),
}

enum Written {
    Buffer(Buffer),
    Texture(Texture),
}

/// A shader for corners that gives a shader for pixels its inputs.
fn corners(setting: &Setting<'_>) -> String {
    use std::fmt::Write as _;
    let mut random = Random(1);
    let count = setting.seeds.iter().max().unwrap() * 6 + 6;
    let (mut fields, mut values) = (String::new(), String::new());
    for input in setting.inputs.iter().filter(|input| input.system == 0) {
        let register = input.register;
        let (kind, is_flat) = match input.component {
            1 => ("u32", true),
            2 => ("i32", true),
            _ => ("f32", setting.flat & 1 << register != 0),
        };
        let flat = if is_flat { "@interpolate(flat) " } else { "" };
        let _ = writeln!(fields, "@location({register}) {flat}v{register}: vec4<{kind}>,");
        let corners: Vec<_> = (0..count)
            .map(|corner| {
                let mut number = || match kind {
                    "f32" if corner < 6 => format!("{:?}", random.part() * 2.0),
                    "f32" => format!("{:?}", random.part() * 3.0 - 1.0),
                    _ => (random.next() % 8).to_string(),
                };
                format!("vec4<{kind}>({}, {}, {}, {})", number(), number(), number(), number())
            })
            .collect();
        let _ = writeln!(values, "output.v{register} = array({})[corner];", corners.join(", "));
    }
    format!(
        "struct Output {{\n@builtin(position) position: vec4<f32>,\n{fields}}}\n\
         @vertex fn main(@builtin(vertex_index) corner: u32) -> Output {{\n\
         var output: Output;\n\
         let place = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), \
         vec2(1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0))[corner % 6];\n\
         let w = array(1.0, 2.0, 1.5, 0.5, 1.0, 3.0)[corner % 6];\n\
         output.position = vec4(place * w, 0.25 * w * w, w);\n{values}return output;\n}}\n"
    )
}
