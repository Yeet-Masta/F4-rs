//! Pictures of effects with the game's own shaders, drawn on the processor with `llvmpipe`.

mod falling;

use std::{
    pin::pin,
    sync::Mutex,
    task::{Context, Poll, Waker},
};

use f4_core::{
    maths::{Sphere, Transform},
    name::Name,
};
use f4_formats::{
    nif::{
        Link,
        object::{Object as Named, Placed},
        shape::{Geometry, TriShape, VertexLayout},
    },
    texture::{Format, Texture},
};
use f4_oracle::data::check_archived;
use f4_render::texture::upload;
use glam::Vec3;
use wgpu::{
    Adapter, Backends, BufferDescriptor, BufferUsages, CommandEncoder, Device, DeviceDescriptor, DeviceType, Instance,
    InstanceDescriptor, MapMode, PollType, Queue, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureView,
};

/// Waits for something that `wgpu` has ready at once.
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return value;
        }
    }
}

fn processor() -> (Device, Queue) {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
    let is_processor = |adapter: &&Adapter| adapter.get_info().device_type == DeviceType::Cpu;
    let adapter = adapters.iter().find(is_processor).expect("no llvmpipe");
    let descriptor = DeviceDescriptor {
        required_features: f4_render::NEEDED,
        required_limits: adapter.limits(),
        ..DeviceDescriptor::default()
    };
    wait(adapter.request_device(&descriptor)).unwrap()
}

/// The game's package of shaders.
fn shaders() -> Vec<u8> {
    let package = Mutex::new(Vec::new());
    check_archived(".fxp", |_, contents| {
        *package.lock().unwrap() = contents;
        Ok(())
    });
    package.into_inner().unwrap()
}

/// How many pixels a picture has in each direction. A line has 256 bytes, which is the least that can be copied.
const SIZE: usize = 64;

/// The pixels of images, once the commands are done.
fn pixels<const N: usize>(
    device: &Device,
    queue: &Queue,
    mut commands: CommandEncoder,
    images: [&wgpu::Texture; N],
) -> [Vec<[u8; 4]>; N] {
    let buffers = images.map(|image| {
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: (SIZE * SIZE * 4) as u64,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE as u32 * 4), rows_per_image: None };
        let copy = TexelCopyBufferInfo { buffer: &buffer, layout };
        commands.copy_texture_to_buffer(image.as_image_copy(), copy, image.size());
        buffer
    });
    queue.submit([commands.finish()]);
    buffers.map(|buffer| {
        buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        bytes.as_chunks().0.to_vec()
    })
}

/// A square of two triangles around a point. `right` and `up` lead to its edges as one sees it from the front.
fn square(center: Vec3, right: Vec3, up: Vec3, normal: Vec3) -> TriShape {
    // 7 times 4 bytes: position at 0 with 32 bits, texture at 4, normal at 5, tangent at 6.
    const LAYOUT: u64 = 7 | 4 << 8 | 5 << 16 | 6 << 20 | 1 << 44 | 1 << 45 | 1 << 47 | 1 << 48 | 1 << 54;
    const HALF_OF_ONE: u16 = 0x3c00;
    let tangent = normal.any_orthonormal_vector();
    let bitangent = normal.cross(tangent);
    let byte = |part: f32| ((part + 1.0) / 2.0 * 255.0).round() as u8;
    let mut vertices = Vec::new();
    for (x, y) in [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let position = center + right * x + up * y;
        vertices.extend(position.extend(bitangent.x).to_array().iter().flat_map(|part| part.to_le_bytes()));
        let texture = [x > 0.0, y < 0.0].map(|is_far| if is_far { HALF_OF_ONE } else { 0 });
        vertices.extend(texture.iter().flat_map(|part| part.to_le_bytes()));
        vertices.extend(normal.extend(bitangent.y).to_array().map(byte));
        vertices.extend(tangent.extend(bitangent.z).to_array().map(byte));
    }
    TriShape {
        geometry: Geometry {
            placed: Placed {
                object: Named { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) },
                flags: 0,
                transform: Transform::IDENTITY,
                collision: Link(None),
            },
            bound: Sphere { center, radius: (right + up).length() },
            skin: Link(None),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: LAYOUT },
        },
        vertex_count: 4,
        vertices,
        triangles: vec![[0, 2, 1], [1, 2, 3]],
    }
}

/// Numbers without a sign with five bits for the exponent, and six, six and five for the rest.
fn from_small(pixel: [u8; 4]) -> Vec3 {
    let bits = u32::from_le_bytes(pixel);
    let number = |bits: u32, precision: u32| from_half((bits << (10 - precision)) as u16);
    Vec3::new(number(bits & 0x7ff, 6), number(bits >> 11 & 0x7ff, 6), number(bits >> 22, 5))
}

fn from_half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
    let (exponent, fraction) = (i32::from(bits >> 10 & 0x1f), f32::from(bits & 0x3ff) / 1024.0);
    let value = if exponent == 0 { fraction / 16384.0 } else { (1.0 + fraction) * 2.0_f32.powi(exponent - 15) };
    sign * value
}

/// A texture that has the same color everywhere: blue, green, red and how solid it is.
fn plain_texture(device: &Device, queue: &Queue, color: [u8; 4]) -> TextureView {
    let data = color.to_vec();
    upload(device, queue, &Texture { width: 1, height: 1, levels: 1, sides: 1, format: Format::Bgra8, data }, false)
}
