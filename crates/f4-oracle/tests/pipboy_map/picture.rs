//! The picture of the local map, drawn with the game's own shaders on the processor.

use std::{
    pin::pin,
    sync::Mutex,
    task::{Context, Poll, Waker},
};

use f4_core::{
    maths::{Sphere, Transform},
    name::Name,
    random::Random,
};
use f4_formats::{
    material::{Surface, Tiling},
    nif::{
        Link,
        object::{Object as Named, Placed},
        shape::{Geometry, TriShape, VertexLayout},
    },
    shader::read_shaders,
    texture::{Format, Texture},
};
use f4_oracle::data::check_archived;
use f4_render::{
    Features, Frame, FrameBuffer,
    frame::Fog,
    geometry_pass::{GeometryPass, Material, Slot, Targets, Technique},
    mesh::{Mesh, Pose},
    surface::Look,
    texture::upload,
};
use f4_scene::local_map::{Camera, DarkCorner, Darkness, Settings, picture::PicturePass};
use glam::{Vec2, Vec3};
use wgpu::{
    Adapter, Backends, BufferDescriptor, BufferUsages, CommandEncoder, CommandEncoderDescriptor, Device,
    DeviceDescriptor, DeviceType, Instance, InstanceDescriptor, MapMode, PollType, Queue, TexelCopyBufferInfo,
    TexelCopyBufferLayout,
};

/// The size of the picture. A line has 256 bytes, which is the least that can be copied.
const WIDTH: usize = 64;
const HEIGHT: usize = 36;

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

/// The pixels of two images, once the commands are done.
fn pixels(
    device: &Device,
    queue: &Queue,
    mut commands: CommandEncoder,
    images: [&wgpu::Texture; 2],
) -> [Vec<[u8; 4]>; 2] {
    let buffers = images.map(|image| {
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: (WIDTH * HEIGHT * 4) as u64,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WIDTH as u32 * 4), rows_per_image: None };
        let copy = TexelCopyBufferInfo { buffer: &buffer, layout };
        commands.copy_texture_to_buffer(image.as_image_copy(), copy, image.size());
        buffer
    });
    queue.submit([commands.finish()]);
    buffers.map(|buffer| {
        buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        device.poll(PollType::wait_indefinitely()).unwrap();
        buffer.slice(..).get_mapped_range().unwrap().as_chunks().0.to_vec()
    })
}

/// A level square from above. It looks as if it faced another way.
fn square(middle: Vec3, half: f32, normal: Vec3) -> TriShape {
    // 7 times 4 bytes: position at 0 with 32 bits, texture at 4, normal at 5, tangent at 6.
    const LAYOUT: u64 = 7 | 4 << 8 | 5 << 16 | 6 << 20 | 1 << 44 | 1 << 45 | 1 << 47 | 1 << 48 | 1 << 54;
    let tangent = normal.any_orthonormal_vector();
    let bitangent = normal.cross(tangent);
    let byte = |part: f32| ((part + 1.0) / 2.0 * 255.0).round() as u8;
    let mut vertices = Vec::new();
    for (x, y) in [(-half, half), (half, half), (-half, -half), (half, -half)] {
        let position = middle + Vec3::new(x, y, 0.0);
        vertices.extend(position.extend(bitangent.x).to_array().iter().flat_map(|part| part.to_le_bytes()));
        vertices.extend([0; 4]);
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
            bound: Sphere { center: middle, radius: half * 2.0 },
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

/// What the last shader computes, from the normals around a pixel and from how much the player has seen there.
fn expected(normals: &[Vec2], [x, y]: [usize; 2], seen: f32) -> [f32; 2] {
    let at = |right: i32, down: i32| {
        let near = |place: usize, by: i32, size: usize| (place as i32 + by).clamp(0, size as i32 - 1) as usize;
        normals[near(y, down, HEIGHT) * WIDTH + near(x, right, WIDTH)]
    };
    // How much both parts change from one side of the pixel to the other, as Sobel computes it. The first counts twice.
    let change = |side: &dyn Fn(i32, i32) -> Vec2| side(1, -1) + 2.0 * side(1, 0) + side(1, 1);
    let to_the_right = change(&|ahead, along| at(ahead, along) - at(-ahead, along));
    let down = change(&|ahead, along| at(along, ahead) - at(along, -ahead));
    let weighted = |change: Vec2| (change * Vec2::new(0.5, 0.25)).length_squared();
    let color = at(0, 0).dot(Vec2::new(0.3, 0.59)) + 7.0 * (weighted(to_the_right) + weighted(down));
    let edge = |place: usize, size: usize| {
        let from_middle = ((place as f32 + 0.5) / size as f32 * 2.0 - 1.0).abs();
        1.0 - from_middle.powi(5)
    };
    [color, seen * color * edge(x, WIDTH) * edge(y, HEIGHT)]
}

#[test]
#[ignore = "needs the game's files and llvmpipe"]
fn pictures_look_as_computed() {
    let (device, queue) = processor();
    let package = Mutex::new(Vec::new());
    check_archived(".fxp", |_, contents| {
        *package.lock().unwrap() = contents;
        Ok(())
    });
    let package = package.into_inner().unwrap();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut geometry = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let pictures = PicturePass::new(&device, &groups).unwrap();

    let plain = |color: [u8; 4]| {
        let texture = Texture { width: 1, height: 1, levels: 1, sides: 1, format: Format::Bgra8, data: color.to_vec() };
        upload(&device, &queue, &texture, false)
    };
    let [white, flat] = [plain([255; 4]), plain([255, 128, 128, 255])];
    let textures = [(Slot::Diffuse, &white), (Slot::Normal, &flat), (Slot::SmoothSpecular, &white)];
    let look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let material = Material {
        technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS,
        look: &look,
        textures: &textures,
        tiling: Tiling { u: true, v: true },
        two_sided: false,
    };

    let mut random = Random::new(7);
    let (mut on_roof, mut clear) = (0, 0);
    for round in 0..6 {
        let mut number = |most: u32| random.below(2 * most) as f32 - most as f32;
        let player = Vec3::new(number(50_000), number(50_000), number(2000));
        let camera = Camera::new(player, number(300) / 100.0, round % 2 == 1, &Settings::default());
        let middle = player + Vec3::new(number(700), number(700), 400.0);
        let (slope, roof) = (Vec3::new(0.3, -0.5, 0.8).normalize(), Vec3::new(-0.6, 0.1, 0.7).normalize());
        const ROOF: f32 = 900.0;
        // The ground goes far beyond the map. What is above the camera is not seen.
        let shapes = [
            square(player - Vec3::Z * 200.0, 9000.0, slope),
            square(middle, ROOF, roof),
            square(player + Vec3::Z * 40_000.0, 9000.0, Vec3::Z),
        ];
        let meshes = shapes.map(|shape| Mesh::new(&device, &shape));
        let place = Transform::IDENTITY;
        let prepare = |mesh| geometry.prepare(mesh, &material, [&place, &place].map(Pose::from)).unwrap();
        let objects: Vec<_> = meshes.iter().map(prepare).collect();
        // The player has seen more and more to the east, and nothing in the south.
        const REACH: f32 = 3000.0;
        let corner =
            |x: f32, y: f32| DarkCorner { place: player.truncate() + Vec2::new(x, y) * REACH, seen: (x + 1.0) / 2.0 };
        let darkness = Darkness {
            corners: vec![corner(-1.0, 0.0), corner(1.0, 0.0), corner(-1.0, 1.0), corner(1.0, 1.0)],
            triangles: vec![[0, 1, 3], [0, 3, 2]],
        };

        let view = camera.view();
        frame.set(&queue, &Frame::still(&view, Fog::default()));
        let targets = Targets::new(&device, WIDTH as u32, HEIGHT as u32);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        geometry.draw(&mut commands, &targets, &view, &objects);
        let [_, normals, ..] = &targets.images;
        let picture = pictures.draw(&mut commands, normals, &camera, std::slice::from_ref(&darkness)).unwrap();
        let [normals, picture] = pixels(&device, &queue, commands, [normals, &picture]);
        let normals: Vec<Vec2> = normals
            .iter()
            .map(|&[a, b, c, d]| Vec2::from([[a, b], [c, d]].map(|part| f32::from(u16::from_le_bytes(part)))) / 65535.0)
            .collect();

        let [north_west, north_east, south_west] = camera.corners();
        let (right, down) = (north_east - north_west, south_west - north_west);
        let facing = |normal: Vec3| {
            let on_map = Vec2::new(normal.dot(right.normalize()), -normal.dot(down.normalize()));
            on_map / (8.0 + 8.0 * normal.z).sqrt() + 0.5
        };
        for (index, [red, green, blue, alpha]) in picture.into_iter().enumerate() {
            let pixel = [index % WIDTH, index / WIDTH];
            let part = [(pixel[0] as f32 + 0.5) / WIDTH as f32, (pixel[1] as f32 + 0.5) / HEIGHT as f32];
            let place = north_west + right * part[0] + down * part[1];
            let what = format!("round {round}, {pixel:?}, {place}");

            // What is in the picture is where the corners say. The edge of the roof is somewhere in a pixel.
            let from_roof = (place - middle).truncate().abs().max_element() - ROOF;
            let size = right.length() / WIDTH as f32;
            if from_roof.abs() > size {
                let facing = facing(if from_roof < 0.0 { roof } else { slope });
                assert!(normals[index].abs_diff_eq(facing, 0.01), "{what}: {} is not {facing}", normals[index]);
                on_roof += usize::from(from_roof < 0.0);
            }

            let from_player = (place - player).truncate() / REACH;
            let is_near_edge =
                (from_player.abs() - 1.0).abs().min_element() * REACH < size || from_player.y.abs() * REACH < size;
            if is_near_edge {
                continue;
            }
            let is_inside = from_player.x.abs() < 1.0 && (0.0..1.0).contains(&from_player.y);
            let seen = if is_inside { (from_player.x + 1.0) / 2.0 } else { 0.0 };
            clear += usize::from(!is_inside);
            let [color, solid] = expected(&normals, pixel, seen);
            assert_eq!([red, green], [blue; 2], "{what}");
            let [ours, alpha] = [red, alpha].map(|part| f32::from(part) / 255.0);
            assert!((ours - color.min(1.0)).abs() < 0.006, "{what}: {ours} is not {color}");
            // The image with the darkness has only 256 steps, which bright places make larger.
            let step = 0.006 * color.max(1.0);
            assert!((alpha - solid.min(1.0)).abs() < step, "{what}: {alpha} is not {solid}");
        }
    }
    println!("{on_roof} pixels of the roof, {clear} that the player has not seen");
    assert!(on_roof > 500 && clear > 1000);
}
