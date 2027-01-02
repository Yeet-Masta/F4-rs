//! Draws debris with the game's own shaders on the processor, with `llvmpipe`.

use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use f4_core::{
    maths::{Frustum, Sphere, Transform},
    name::Name,
    random::Random,
};
use f4_formats::{
    archive::Archive,
    material::{Surface, Tiling},
    nif::{
        Link,
        object::{Object as Named, Placed},
        shape::{Geometry, TriShape, VertexLayout},
    },
    shader::read_shaders,
    texture::{Format, Texture},
};
use f4_oracle::data;
use f4_render::{
    Features, Frame, FrameBuffer, Made, View,
    debris::{MOST_AT_ONCE, Paint, Pieces, parts},
    frame::{Fog, HairShine},
    geometry_pass::{GeometryPass, Material, Object, Slot, Targets, Technique},
    mesh::{Mesh, Pose},
    surface::Look,
    texture::upload,
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use wgpu::{
    Adapter, Backends, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Device, DeviceDescriptor, DeviceType,
    Instance, InstanceDescriptor, MapMode, PollType, Queue, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureView,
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

pub fn processor() -> (Device, Queue) {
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
pub fn shaders() -> Vec<u8> {
    let archive = Archive::open(data::folder().join("Fallout4 - Shaders.ba2")).unwrap();
    let package = archive.entries().iter().find(|entry| data::path_of(entry).ends_with(".fxp"));
    archive.read(package.unwrap()).unwrap()
}

/// How many pixels a picture has in each direction. A line has 1024 bytes, which can be copied.
const SIZE: usize = 256;
const FRUSTUM: Frustum =
    Frustum { left: -0.5, right: 0.5, top: 0.5, bottom: -0.5, near: 1.0, far: 1000.0, orthographic: false };

/// Draws things, and reads all six images back.
fn draw<'a>(device: &Device, queue: &Queue, pass: &GeometryPass<'_>, objects: &[Object<'a>]) -> [Vec<[u8; 4]>; 6] {
    let targets = Targets::new(device, SIZE as u32, SIZE as u32);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view(), objects);
    let buffers = targets.images.each_ref().map(|image| {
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
        buffer.slice(..).get_mapped_range().unwrap().as_chunks().0.to_vec()
    })
}

fn view() -> View {
    View::new(&Transform { translation: Vec3::new(5000.0, -800.0, 300.0), ..Transform::IDENTITY }, &FRUSTUM)
}

fn set_frame(frame: &FrameBuffer, queue: &Queue) {
    let view = view();
    frame.set(
        queue,
        &Frame {
            view,
            steady_projection: view.projection,
            previous_view: view,
            first_person_inverse: Mat4::IDENTITY,
            hair: HairShine::default(),
            wetness: 0.0,
            rain: 0.0,
            fog: Fog::default(),
        },
    );
}

/// A mesh of triangles, each with its own corners, their places in the textures, and its own normal.
pub fn triangles(all: &[[(Vec3, Vec2); 3]]) -> TriShape {
    // 7 times 4 bytes: position at 0 with 32 bits, texture at 4, normal at 5, tangent at 6.
    const LAYOUT: u64 = 7 | 4 << 8 | 5 << 16 | 6 << 20 | 1 << 44 | 1 << 45 | 1 << 47 | 1 << 48 | 1 << 54;
    let byte = |part: f32| ((part + 1.0) / 2.0 * 255.0).round() as u8;
    let mut vertices = Vec::new();
    for &corners in all {
        let [a, b, c] = corners.map(|(place, _)| place);
        let normal = (b - a).cross(c - a).normalize();
        let tangent = normal.any_orthonormal_vector();
        let bitangent = normal.cross(tangent);
        for (place, texture) in corners {
            vertices.extend(place.extend(bitangent.x).to_array().iter().flat_map(|part| part.to_le_bytes()));
            vertices.extend(texture.to_array().iter().flat_map(|part| half::f16::from_f32(*part).to_le_bytes()));
            vertices.extend(normal.extend(bitangent.y).to_array().map(byte));
            vertices.extend(tangent.extend(bitangent.z).to_array().map(byte));
        }
    }
    let places = || all.as_flattened().iter().map(|(place, _)| *place);
    let center = places().sum::<Vec3>() / places().count() as f32;
    let radius = places().map(|place| place.distance(center)).fold(0.0, f32::max);
    TriShape {
        geometry: Geometry {
            placed: Placed {
                object: Named { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) },
                flags: 0,
                transform: Transform::IDENTITY,
                collision: Link(None),
            },
            bound: Sphere { center, radius },
            skin: Link(None),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: LAYOUT },
        },
        vertex_count: (all.len() * 3) as u16,
        vertices,
        triangles: (0..all.len() as u16).map(|number| [0, 1, 2].map(|corner| number * 3 + corner)).collect(),
    }
}

/// A three-sided pyramid without a bottom around a point.
fn pyramid(center: Vec3, size: f32) -> TriShape {
    let corners = [Vec3::X, Vec3::Y, Vec3::Z].map(|corner| center + corner * size);
    let tip = center - Vec3::ONE * size * 0.5;
    let sides = [[0, 1], [1, 2], [2, 0]];
    triangles(&sides.map(|[from, to]| [(tip, Vec2::ZERO), (corners[to], Vec2::X), (corners[from], Vec2::Y)]))
}

/// A texture of 4 by 4 pixels of any colors.
fn texture(device: &Device, queue: &Queue, random: &mut Random, has_colors: bool) -> TextureView {
    let data = (0..64).map(|_| random.below(256) as u8).collect();
    upload(
        device,
        queue,
        &Texture { width: 4, height: 4, levels: 1, sides: 1, format: Format::Bgra8, data },
        has_colors,
    )
}

/// So many pieces before the camera.
fn places(random: &mut Random, count: usize) -> Vec<Transform> {
    let camera = Vec3::new(5000.0, -800.0, 300.0);
    let any = |random: &mut Random| Vec3::from_array([(); 3].map(|()| random.signed_unit()));
    (0..count)
        .map(|_| {
            let (axis, angle) = (any(random).normalize_or(Vec3::X), random.angle());
            let rotation = Mat3::from_quat(Quat::from_axis_angle(axis, angle));
            let translation = camera + Vec3::X * 100.0 + any(random) * 45.0;
            Transform { rotation, translation, scale: random.between(0.5, 2.0) }
        })
        .collect()
}

#[test]
#[ignore = "needs the game's shaders"]
fn pieces_look_like_as_many_single_things() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    set_frame(&frame, &queue);
    let mut random = Random::new(3);
    let [color, normal, shine] = [true, false, false].map(|colors| texture(&device, &queue, &mut random, colors));
    let textures = &[(Slot::Diffuse, &color), (Slot::Normal, &normal), (Slot::SmoothSpecular, &shine)];
    let technique = Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS;
    let look = Look {
        emissive: Vec3::new(0.3, 0.6, 0.1),
        uv_offset: Vec2::new(0.25, 0.5),
        uv_scale: Vec2::new(1.5, 0.75),
        smoothness: 0.7,
        specular_scale: 0.8,
        back_light_power: 0.4,
        subsurface_rolloff: 0.3,
        ..Look::new(Features::SPECULAR, &Surface::read(b"{}").unwrap())
    };
    let look = Look { features: Features::SPECULAR, ..look };
    let mesh = Mesh::new(&device, &pyramid(Vec3::new(1.0, -2.0, 0.5), 4.0));
    let inside =
        Transform { translation: Vec3::new(0.0, 1.0, -1.0), rotation: Mat3::from_rotation_x(0.4), scale: 1.25 };
    // The last of these take more than one call.
    for (two_sided, count) in [(false, 1), (false, 60), (true, 60), (false, MOST_AT_ONCE + 45)] {
        let tiling = Tiling { u: true, v: true };
        let material = Material { technique, look: &look, textures, tiling, two_sided };
        let places = places(&mut random, count);
        let mut pieces = Pieces::new(&mut pass, &mesh, &material, &inside).unwrap();
        pieces.place(&mut pass, &queue, &places).unwrap();
        let ours: Vec<_> = pieces.objects().collect();
        assert_eq!(ours.len(), count.div_ceil(MOST_AT_ONCE));
        let ours = draw(&device, &queue, &pass, &ours);
        let inside = places.iter().map(|&place| place * inside);
        let single: Vec<_> = inside.collect();
        let single = single.iter().map(|place| pass.prepare(&mesh, &material, [Pose::from(place); 2]).unwrap());
        let single: Vec<_> = single.collect();
        let single = draw(&device, &queue, &pass, &single);
        let is_drawn = single[0].iter().filter(|pixel| **pixel != [0; 4]).count();
        assert!(is_drawn > count.min(60) * 20, "{is_drawn} pixels");
        for (image, (ours, single)) in ours.iter().zip(&single).enumerate() {
            // The shaders compute places in another order, which can move an edge by a pixel.
            let others = ours.iter().zip(single).filter(|(ours, single)| !is_close(image, **ours, **single)).count();
            assert!(others * 200 <= is_drawn, "{others} of {is_drawn} pixels of image {image}, {count} pieces");
        }
    }
    // The package has no shader for many things with holes at once, so the game does not draw such debris either.
    let technique = technique | Technique::ALPHA_TEST;
    let material = Material { technique, look: &look, textures, tiling: Tiling { u: true, v: true }, two_sided: false };
    assert!(Pieces::new(&mut pass, &mesh, &material, &inside).is_err());
}

/// Whether two pixels of an image are the same but for rounding.
fn is_close(image: usize, ours: [u8; 4], single: [u8; 4]) -> bool {
    const NORMALS: usize = 1;
    const MOVEMENT: usize = 5;
    let halves = |pixel: [u8; 4]| [[pixel[0], pixel[1]], [pixel[2], pixel[3]]].map(u16::from_le_bytes);
    let [a, b] = [ours, single].map(halves);
    match image {
        NORMALS => a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 64),
        MOVEMENT => {
            let [a, b] = [a, b].map(|halves| halves.map(|half| half::f16::from_bits(half).to_f32()));
            a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1e-3)
        }
        _ => ours.iter().zip(single).all(|(a, b)| a.abs_diff(b) <= 1),
    }
}

#[test]
#[ignore = "needs the game's shaders and meshes"]
fn a_thousand_pieces_of_five_models_are_five_calls_without_new_buffers() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut random = Random::new(8);
    let white = Slot::SmoothSpecular.substitute();
    let white = upload(&device, &queue, &white, false);
    let models = super::models();
    // Every model has shaders, and each of them is a single part.
    let mut all: Vec<_> = models
        .iter()
        .map(|(path, model)| {
            let [part] = &parts(model)[..] else { panic!("{path} has several parts") };
            let Paint { technique, look, textures, tiling, two_sided } = part.paint(None);
            let textures = textures.each_ref().map(|(slot, _)| (*slot, &white));
            let material = Material { technique, look: &look, textures: &textures, tiling, two_sided };
            let mesh = Mesh::new(&device, part.shape);
            Pieces::new(&mut pass, &mesh, &material, &part.place).unwrap_or_else(|error| panic!("{path}: {error}"))
        })
        .collect();
    let [first, second, third, fourth, fifth, ..] = &mut all[..] else { panic!("too few models") };
    let mut five = [first, second, third, fourth, fifth];
    let mut made = Vec::new();
    for _ in 0..4 {
        set_frame(&frame, &queue);
        let before = Made::so_far();
        // They have moved since the last picture.
        for pieces in &mut five {
            let places = places(&mut random, 200);
            pieces.place(&mut pass, &queue, &places).unwrap();
        }
        let objects: Vec<_> = five.iter().flat_map(|pieces| pieces.objects()).collect();
        assert_eq!(objects.len(), 5);
        let [color, ..] = draw(&device, &queue, &pass, &objects);
        assert!(color.iter().any(|pixel| *pixel != [0; 4]));
        made.push(Made::so_far().since(before));
    }
    assert!(made.iter().all(|made| made.buffers == 0 && made.groups == 0), "{made:?}");
    // Nobody is there any more.
    five[0].place(&mut pass, &queue, &[]).unwrap();
    assert_eq!(five[0].objects().count(), 0);
}
