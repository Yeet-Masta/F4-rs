//! Draws made-up scenes with the game's own shaders on the processor, with `llvmpipe`.

use std::{
    pin::pin,
    sync::Mutex,
    task::{Context, Poll, Waker},
    time::Instant,
};

use f4_core::maths::{Frustum, Transform};
use f4_formats::shader::read_shaders;
use f4_oracle::data::check_archived;
use f4_render::{
    View,
    finish_pass::corners::{CornerLook, CornerPass, half},
    geometry_pass::Targets,
};
use glam::{Vec2, Vec3};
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
    pub fn new() -> Self {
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

    /// Makes an image from the bytes of its pixels.
    pub fn image(&self, [width, height]: [u32; 2], format: TextureFormat, pixels: &[u8]) -> Texture {
        let size = Extent3d { width, height, depth_or_array_layers: 1 };
        let image = self.device.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let bytes_per_row = Some(pixels.len() as u32 / height);
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row, rows_per_image: None };
        self.queue.write_texture(image.as_image_copy(), pixels, layout, size);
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

    /// Puts depths into an image for them, which can only be drawn into.
    pub fn draw_depths(&self, commands: &mut CommandEncoder, depths: &[f32], to: &Texture) {
        const SHADERS: &str = "\
@group(0) @binding(0) var depths: texture_2d<f32>;
@vertex fn corner(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(corner << 1u & 2u) * 2.0 - 1.0, 1.0 - f32(corner & 2u) * 2.0, 0.0, 1.0);
}
@fragment fn pixel(@builtin(position) place: vec4<f32>) -> @builtin(frag_depth) f32 {
    return textureLoad(depths, vec2<i32>(place.xy), 0).x;
}";
        let size = [to.width(), to.height()];
        let bytes: Vec<u8> = depths.iter().flat_map(|depth| depth.to_le_bytes()).collect();
        let from = self.image(size, TextureFormat::R32Float, &bytes);
        let source = ShaderSource::Wgsl(SHADERS.into());
        let module = &self.device.create_shader_module(ShaderModuleDescriptor { label: None, source });
        let compilation_options = PipelineCompilationOptions::default();
        let pipeline = self.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module,
                entry_point: None,
                compilation_options: compilation_options.clone(),
                buffers: &[],
            },
            fragment: Some(FragmentState { module, entry_point: None, compilation_options, targets: &[] }),
            primitive: PrimitiveState::default(),
            depth_stencil: Some(DepthStencilState {
                format: to.format(),
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Always),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let from = from.create_view(&TextureViewDescriptor::default());
        let group = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&from) }],
        });
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &to.create_view(&TextureViewDescriptor::default()),
                depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Store }),
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The game's package of shaders.
pub fn package() -> Vec<u8> {
    let package = Mutex::new(Vec::new());
    check_archived(".fxp", |_, contents| {
        *package.lock().unwrap() = contents;
        Ok(())
    });
    package.into_inner().unwrap()
}

/// What one sees at a pixel: how far into the picture it is, and where the surface faces, to the right, up and into the
/// picture.
#[derive(Clone, Copy)]
struct Seen {
    distance: f32,
    normal: Vec3,
}

/// What a camera sees to its right, and as much up, where something is one unit away.
const WIDTH: f32 = 0.5;
const NEAR: f32 = 10.0;
const FAR: f32 = 10_000.0;

fn view() -> View {
    let frustum = Frustum {
        left: -WIDTH,
        right: WIDTH,
        top: WIDTH,
        bottom: -WIDTH,
        near: NEAR,
        far: FAR,
        orthographic: false,
    };
    View::new(&Transform::IDENTITY, &frustum)
}

/// Where a pixel is in the picture, to the right and up, one unit away from the camera.
fn direction(place: Vec2, size: f32) -> Vec2 {
    (place / size * 2.0 - 1.0) * Vec2::new(WIDTH, -WIDTH)
}

/// Draws a scene as the geometry pass would. `seen` gets directions.
fn targets(card: &Card, commands: &mut CommandEncoder, size: u32, seen: impl Fn(Vec2) -> Seen) -> (Targets, Vec<Seen>) {
    let Targets { mut images, depth } = Targets::new(&card.device, size, size);
    let pixels = (0..size * size).map(|index| Vec2::new((index % size) as f32, (index / size) as f32) + 0.5);
    let seen: Vec<_> = pixels.map(|place| seen(direction(place, size as f32))).collect();
    let depths = seen.iter().map(|Seen { distance, .. }| FAR * (distance - NEAR) / (distance * (FAR - NEAR)));
    card.draw_depths(commands, &depths.collect::<Vec<_>>(), &depth);
    let normals = seen.iter().flat_map(|&Seen { normal, .. }| {
        let flat = normal.truncate() * (2.0 / (1.0 - normal.z)).sqrt();
        ((flat + 2.0) / 4.0).to_array().map(|part| (part * 65535.0).round() as u16)
    });
    let normals: Vec<u8> = normals.flat_map(u16::to_le_bytes).collect();
    images[1] = card.image([size; 2], images[1].format(), &normals);
    (Targets { images, depth }, seen)
}

/// How dark corners are, computed as in "Scalable Ambient Obscurance" by McGuire, Mara and Luebke, with the numbers of the
/// game.
struct Expected {
    /// Distances, in images that get smaller. Each pixel has the least of four.
    levels: Vec<Vec<f32>>,
    size: usize,
}

impl Expected {
    fn new(seen: &[Seen], size: usize) -> Self {
        let mut levels = vec![seen.iter().map(|seen| seen.distance).collect::<Vec<_>>()];
        for level in 1..5 {
            let (size, larger) = (size >> level, levels.last().unwrap());
            let least = |index: usize| {
                let first = (index / size * size * 2 + index % size) * 2;
                [0, 1, size * 2, size * 2 + 1].map(|next| larger[first + next]).into_iter().fold(FAR, f32::min)
            };
            levels.push((0..size * size).map(least).collect());
        }
        Self { levels, size }
    }

    /// The distance at a place from 0 to 1 in a level, between its pixels.
    fn distance(&self, place: Vec2, level: usize) -> f32 {
        let size = self.size >> level;
        let exact = place * size as f32 - 0.5;
        let part = exact - exact.floor();
        let at = |x: f32, y: f32| {
            let near = |place: f32| (place.max(0.0) as usize).min(size - 1);
            self.levels[level][near(exact.y.floor() + y) * size + near(exact.x.floor() + x)]
        };
        let mix = |a: f32, b: f32, part: f32| a + (b - a) * part;
        mix(mix(at(0.0, 0.0), at(1.0, 0.0), part.x), mix(at(0.0, 1.0), at(1.0, 1.0), part.x), part.y)
    }

    /// The light at a pixel of the small image, before the blur, and how far away it is, up to 1.
    fn light(&self, seen: &[Seen], x: usize, y: usize, look: &CornerLook, angle: f32) -> [f32; 2] {
        const SAMPLES: usize = 5;
        const TURN: f32 = 2.512;
        const FARTHEST: f32 = 7000.0;
        let small = (self.size / 2) as f32;
        let pixel = Vec2::new(x as f32, y as f32) + 0.5;
        let point = |pixel: Vec2, distance: f32| direction(pixel, small).extend(1.0) * distance;
        let distance = self.distance(pixel / small, 0);
        let here = point(pixel, distance);
        let normal = seen[(y * self.size + x) * 2].normal;
        let part = (distance / FARTHEST).min(1.0);
        let start = ((3 * x ^ (x * y + y)) * 10) as f32 + if part <= 0.5 { angle } else { 0.0 };
        let aside = (pixel / small * 2.0 - 1.0).length_squared();
        let bias = look.bias + aside * 5.0 + (part - 0.3).max(0.0) * 10.0;
        let reach = look.radius * 100.0 / distance;
        let sum: f32 = (0..SAMPLES)
            .map(|sample| {
                let sample = sample as f32 + 0.5;
                let away = reach * sample / SAMPLES as f32;
                let pixel = pixel + (Vec2::from_angle(start + sample * TURN) * away).trunc();
                let level = (away.log2().floor() - 3.0).clamp(0.0, 4.0) as usize;
                let there = point(pixel, self.distance(pixel / small, level)) - here;
                let near = (look.radius.powi(2) - there.length_squared()).max(0.0).powi(3);
                near * ((there.dot(normal) - bias) / (there.length_squared() + 0.01)).max(0.0)
            })
            .sum();
        [(1.0 - sum / look.radius.powi(6) * look.strength).max(0.0), part]
    }

    /// The light in the small image, mixed with that of the last picture of the same scene.
    fn mixed(&self, seen: &[Seen], look: &CornerLook, angle: f32, last: Option<&[[f32; 2]]>) -> Vec<[f32; 2]> {
        /// How much of the last picture stays.
        const KEPT: f32 = 0.99;
        let small = self.size / 2;
        let light = (0..small * small).map(|index| {
            let [light, distance] = self.light(seen, index % small, index / small, look, angle);
            let light = match last.map(|last| last[index][0]) {
                // What was dark and is not any more changes at once.
                Some(last) if light < 0.95 || last >= 0.7 => light + (last - light) * KEPT,
                _ => light,
            };
            // The image has 256 steps.
            [(light * 255.0).round() / 255.0, distance]
        });
        light.collect()
    }

    /// All of the small image after the blur.
    fn blurred(&self, light: &[[f32; 2]]) -> Vec<f32> {
        /// The weights of pixels two, four and six away. The one in the middle has its own.
        const WEIGHTS: [(isize, f32); 3] = [(2, 0.444_893), (4, 0.422_649), (6, 0.392_902)];
        const MIDDLE: f32 = 0.153_17;
        let small = self.size / 2;
        let mut light = light.to_vec();
        for step in [1, small] {
            light = (0..light.len())
                .map(|index| {
                    let [middle, distance] = light[index];
                    let (mut sum, mut weights) = (middle * MIDDLE, MIDDLE);
                    for (away, weight) in WEIGHTS.iter().flat_map(|&(away, weight)| [(away, weight), (-away, weight)]) {
                        let place = if step == 1 { index % small } else { index / small };
                        // Beyond the border is nothing, which is as far away as the camera.
                        let inside = place.checked_add_signed(away).is_some_and(|place| place < small);
                        let [there, far] =
                            if inside { light[index.strict_add_signed(away * step as isize)] } else { [0.0; 2] };
                        let weight = weight * (1.0 - (far - distance).abs() * 2000.0).max(0.0);
                        sum += there * weight;
                        weights += weight;
                    }
                    [sum / weights, distance]
                })
                .collect();
        }
        light.iter().map(|&[light, _]| light).collect()
    }
}

/// A floor that meets a wall, with a pillar before it on the right.
fn room(direction: Vec2) -> Seen {
    const WALL: f32 = 600.0;
    const PILLAR: f32 = 560.0;
    const FLOOR: f32 = 100.0;
    let wall = Seen { distance: if direction.x > 0.15 { PILLAR } else { WALL }, normal: Vec3::NEG_Z };
    let floor = Seen { distance: -FLOOR / direction.y.min(-1e-6), normal: Vec3::Y };
    if floor.distance < wall.distance { floor } else { wall }
}

/// How long the card needs for some commands, in seconds.
fn time(card: &Card, commands: CommandEncoder) -> f32 {
    let start = Instant::now();
    card.queue.submit([commands.finish()]);
    card.device.poll(PollType::wait_indefinitely()).unwrap();
    start.elapsed().as_secs_f32()
}

#[test]
#[ignore = "needs the game's files"]
fn corners_look_as_computed() {
    const SIZE: u32 = 256;
    let card = Card::new();
    let package = package();
    let groups = read_shaders(&package).unwrap();
    let mut pass = CornerPass::new(&card.device, &groups).unwrap();
    let look = CornerLook::default();
    let small = half([SIZE; 2])[0] as usize;
    let mut last = None;
    for angle in [1.25, 0.5, 3.0] {
        let mut commands = card.commands();
        let (drawn, seen) = targets(&card, &mut commands, SIZE, room);
        let image = pass.draw(&mut commands, &drawn, &view(), &look, angle).unwrap().unwrap();
        let shown = card.pixels(commands, image.texture());
        assert_eq!(shown.len(), small * small);

        let expected = Expected::new(&seen, SIZE as usize);
        let light = expected.mixed(&seen, &look, angle, last.as_deref());
        for (index, (ours, shown)) in expected.blurred(&light).iter().zip(&shown).enumerate() {
            let shown = f32::from(shown[0]) / 255.0;
            let difference = (ours - shown).abs();
            assert!(difference < 0.01, "{}, {}: {ours} is not {shown}", index % small, index / small);
        }
        let light_at = |x: usize, y: usize| shown[y * small + x][0];
        let darkest = (0..small).map(|y| light_at(30, y)).min().unwrap();
        assert!(darkest < 245, "nothing is dark where the floor meets the wall: {darkest}");
        assert_eq!([light_at(30, 20), light_at(100, 20), light_at(64, 120)], [255; 3], "flat surfaces are dark");
        last = Some(light);
    }

    // Nothing stays from pictures of another size, and there is none for what is off or too small.
    let mut first = |size: u32, look: &CornerLook| {
        let mut commands = card.commands();
        let (drawn, _) = targets(&card, &mut commands, size, room);
        let image = pass.draw(&mut commands, &drawn, &view(), look, 1.25).unwrap();
        image.map(|image| card.pixels(commands, image.texture()))
    };
    let small = first(64, &look);
    assert!(small.is_some());
    first(128, &look);
    assert_eq!(first(64, &look), small);
    assert_eq!(first(15, &look), None);
    assert_eq!(first(64, &CornerLook { is_on: false, ..look }), None);
}

/// Says how long each step takes. It is no comparison with a graphics card.
#[test]
#[ignore = "needs the game's files, and only measures"]
fn time_of_corners() {
    let card = Card::new();
    let package = package();
    let groups = read_shaders(&package).unwrap();
    let mut pass = CornerPass::new(&card.device, &groups).unwrap();
    let mut commands = card.commands();
    let (drawn, _) = targets(&card, &mut commands, 1024, room);
    time(&card, commands);
    for _ in 0..3 {
        let mut commands = card.commands();
        pass.draw(&mut commands, &drawn, &view(), &CornerLook::default(), 1.0).unwrap();
        println!("corners in 1024 x 1024 pixels: {} ms", time(&card, commands) * 1000.0);
    }
}
