//! The game's shaders on the processor, with `llvmpipe`.

use std::{
    pin::pin,
    sync::{LazyLock, Mutex},
    task::{Context, Poll, Waker},
    time::Instant,
};

use f4_formats::shader::{ShaderGroup, read_shaders};
use f4_oracle::data::check_archived;
use f4_render::FrameBuffer;
use wgpu::*;

/// Waits for something that `wgpu` has ready at once.
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return value;
        }
    }
}

/// The graphics card that is none.
pub struct Card {
    pub device: Device,
    pub queue: Queue,
}

impl Card {
    /// The same one for all tests.
    pub fn get() -> &'static Self {
        static CARD: LazyLock<Card> = LazyLock::new(Card::new);
        &CARD
    }

    fn new() -> Self {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
        let is_processor = |adapter: &&Adapter| adapter.get_info().device_type == DeviceType::Cpu;
        let adapter = adapters.iter().find(is_processor).expect("no llvmpipe");
        let descriptor = DeviceDescriptor {
            required_features: f4_render::NEEDED,
            required_limits: adapter.limits(),
            ..DeviceDescriptor::default()
        };
        let (device, queue) = wait(adapter.request_device(&descriptor)).unwrap();
        Self { device, queue }
    }

    pub fn commands(&self) -> CommandEncoder {
        self.device.create_command_encoder(&CommandEncoderDescriptor::default())
    }

    /// An image that is filled from elsewhere.
    pub fn empty_image(&self, [width, height]: [u32; 2], format: TextureFormat) -> Texture {
        self.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// Makes an image from the bytes of its pixels.
    pub fn image(&self, size: [u32; 2], format: TextureFormat, pixels: &[u8]) -> Texture {
        let image = self.empty_image(size, format);
        let bytes_per_row = Some(pixels.len() as u32 / size[1]);
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row, rows_per_image: None };
        self.queue.write_texture(image.as_image_copy(), pixels, layout, image.size());
        image
    }

    /// The pixels of an image with four bytes each, once the commands are done.
    pub fn pixels(&self, mut commands: CommandEncoder, image: &Texture) -> Vec<[u8; 4]> {
        const ALIGNED: usize = COPY_BYTES_PER_ROW_ALIGNMENT as usize;
        let (width, height) = (image.width() as usize, image.height() as usize);
        let row = (width * 4).next_multiple_of(ALIGNED);
        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size: (row * height) as u64,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: None };
        let copy = TexelCopyBufferInfo { buffer: &buffer, layout };
        commands.copy_texture_to_buffer(image.as_image_copy(), copy, image.size());
        self.queue.submit([commands.finish()]);
        buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        self.device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        bytes.chunks(row).flat_map(|row| row[..width * 4].as_chunks().0.iter().copied()).collect()
    }

    /// Draws a triangle that covers a new image, with shaders for corners and for pixels, and a group that the second one
    /// needs.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        [width, height]: [u32; 2],
        format: TextureFormat,
        shaders: [&str; 2],
        group: Option<(&PipelineLayout, u32, &BindGroup)>,
    ) -> Texture {
        let image = self.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let [corners, pixels] = shaders.map(|source| {
            let source = ShaderSource::Wgsl(source.into());
            self.device.create_shader_module(ShaderModuleDescriptor { label: None, source })
        });
        let compilation_options = PipelineCompilationOptions::default();
        let is_depth = format.has_depth_aspect();
        let target = [Some(format.into())];
        let pipeline = self.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: group.map(|(layout, ..)| layout),
            vertex: VertexState {
                module: &corners,
                entry_point: None,
                compilation_options: compilation_options.clone(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &pixels,
                entry_point: None,
                compilation_options,
                targets: if is_depth { &[] } else { &target },
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: is_depth.then(|| DepthStencilState {
                format,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Always),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let view = image.create_view(&TextureViewDescriptor::default());
        let color = [Some(RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
        })];
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: if is_depth { &[] } else { &color },
            depth_stencil_attachment: is_depth.then_some(RenderPassDepthStencilAttachment {
                view: &view,
                depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Store }),
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&pipeline);
        if let Some((_, number, group)) = group {
            pass.set_bind_group(number, group, &[]);
        }
        pass.draw(0..3, 0..1);
        drop(pass);
        image
    }

    /// Makes an image from a formula for its color in WGSL, in which `place` is from 0 to 1 to the right and down.
    pub fn paint(&self, commands: &mut CommandEncoder, size: [u32; 2], format: TextureFormat, color: &str) -> Texture {
        let pixels = format!("@fragment fn main({PLACE}) -> @location(0) vec4<f32> {{ return {color}; }}");
        self.draw(commands, size, format, [CORNERS, &pixels], None)
    }

    /// Makes an image of depths from such a formula for the depth in the game. Ours go the other way.
    pub fn paint_depth(&self, commands: &mut CommandEncoder, size: [u32; 2], depth: &str) -> Texture {
        let pixels = format!("@fragment fn main({PLACE}) -> @builtin(frag_depth) f32 {{ return 1.0 - ({depth}); }}");
        self.draw(commands, size, TextureFormat::Depth32FloatStencil8, [CORNERS, &pixels], None)
    }

    /// How many seconds commands take.
    pub fn time(&self, commands: CommandEncoder) -> f32 {
        let start = Instant::now();
        self.queue.submit([commands.finish()]);
        self.device.poll(PollType::wait_indefinitely()).unwrap();
        start.elapsed().as_secs_f32()
    }
}

/// One triangle over a whole image, which knows where it is.
const CORNERS: &str = "\
struct Corner { @builtin(position) position: vec4<f32>, @location(0) place: vec2<f32> }
@vertex fn main(@builtin(vertex_index) corner: u32) -> Corner {
    let place = vec2<f32>(f32(corner << 1u & 2u), f32(corner & 2u));
    return Corner(vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0), place);
}";
const PLACE: &str = "@location(0) place: vec2<f32>";

/// Runs a test with the game's shaders.
pub fn with_shaders(test: impl FnOnce(&Card, &[ShaderGroup<'_>], &FrameBuffer)) {
    let package = Mutex::new(Vec::new());
    check_archived(".fxp", |_, contents| {
        *package.lock().unwrap() = contents;
        Ok(())
    });
    let (card, package) = (Card::get(), package.into_inner().unwrap());
    test(card, &read_shaders(&package).unwrap(), &FrameBuffer::new(&card.device));
}
