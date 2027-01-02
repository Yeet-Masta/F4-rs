//! Draws with the game's own shaders on the processor, with `llvmpipe`.

mod constants;
mod drawn_lamps;
mod far;
mod fine_depth;
mod finish;
mod lamps;
mod land;
mod limbs;
mod marks;
mod menus;
mod particles;
mod shadows;
mod sky;
mod water;

use std::{
    collections::HashMap,
    pin::pin,
    sync::Mutex,
    task::{Context, Poll, Waker},
};

use f4_core::{
    maths::{Frustum, Sphere, Transform},
    name::Name,
};
use f4_formats::{
    material::{Blend, Effect, Surface, Tiling},
    nif::{
        Block as Part, Link, Nif,
        object::{Object as Named, Placed},
        shape::{Geometry, TriShape, VertexLayout, VertexPart},
    },
    shader::read_shaders,
    texture::{Format, Texture},
};
use f4_oracle::data::{check_archived, path_of};
use f4_render::{
    Features, Frame, FrameBuffer, Layer, View, draw_layers,
    effect_pass::{self, EffectPass, Prepared},
    forward_pass::{self, ForwardPass},
    frame::{Fog, HairShine},
    geometry_pass::{GeometryPass, Material, Object, Shape, Slot, Targets, Technique, is_decal},
    light::{Ambient, Lamp, LightPass, LightTargets, Lights, Sun},
    mesh::{Mesh, Pose},
    shadow_pass::ShadowPass,
    surface::Look,
    texture::upload,
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use wgpu::{
    Adapter, Backends, BufferDescriptor, BufferUsages, CommandEncoder, CommandEncoderDescriptor, Device,
    DeviceDescriptor, DeviceType, Instance, InstanceDescriptor, MapMode, PollType, Queue, TexelCopyBufferInfo,
    TexelCopyBufferLayout, TextureView,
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

/// A texture of 4 by 4 pixels, with a color for each quarter: the upper two, then the lower two.
fn texture(device: &Device, queue: &Queue, colors: [[u8; 3]; 4], has_colors: bool) -> TextureView {
    texture_with_holes(device, queue, colors.map(|[red, green, blue]| [red, green, blue, 255]), has_colors)
}

/// The same with how solid each color is.
fn texture_with_holes(device: &Device, queue: &Queue, colors: [[u8; 4]; 4], has_colors: bool) -> TextureView {
    let pixels = (0..16).flat_map(|pixel| {
        let [red, green, blue, alpha] = colors[pixel / 8 * 2 + pixel % 4 / 2];
        [blue, green, red, alpha]
    });
    let texture = Texture { width: 4, height: 4, levels: 1, sides: 1, format: Format::Bgra8, data: pixels.collect() };
    upload(device, queue, &texture, has_colors)
}

/// The same with a bone for the upper corners. Half of what the lower ones do depends on another.
fn with_bones(mut shape: TriShape, [upper, other]: [u8; 2]) -> TriShape {
    // 3 times 4 bytes more: four factors with 16 bits and four numbers of bones.
    const MORE: u64 = 3 + (7 << 28) + (1 << 50);
    const ONE: u16 = 0x3c00;
    const HALF: u16 = 0x3800;
    let size = shape.geometry.layout.size();
    let corners = shape.vertices.chunks(size).enumerate().flat_map(|(number, corner)| {
        let factors = if number < 2 { [ONE, 0, 0, 0] } else { [HALF, HALF, 0, 0] };
        [corner, factors.map(u16::to_le_bytes).as_flattened(), &[upper, other, 0, 0]].concat()
    });
    shape.vertices = corners.collect();
    shape.geometry.layout.bits += MORE;
    shape
}

/// The edges of the picture are half as far from its center as what is there.
const FRUSTUM: Frustum =
    Frustum { left: -0.5, right: 0.5, top: 0.5, bottom: -0.5, near: 1.0, far: 1000.0, orthographic: false };

fn view_from(camera: &Transform) -> View {
    View::new(camera, &FRUSTUM)
}

/// A dry frame without fog, in which the camera does not move.
fn frame_of(view: View) -> Frame {
    Frame {
        view,
        steady_projection: view.projection,
        previous_view: view,
        first_person_inverse: Mat4::IDENTITY,
        hair: HairShine::default(),
        wetness: 0.0,
        rain: 0.0,
        fog: Fog::default(),
    }
}

/// Numbers without a sign with five bits for the exponent, and six, six and five for the rest.
fn from_small(pixel: [u8; 4]) -> Vec3 {
    let bits = u32::from_le_bytes(pixel);
    let number = |bits: u32, precision: u32| from_half((bits << (10 - precision)) as u16);
    Vec3::new(number(bits & 0x7ff, 6), number(bits >> 11 & 0x7ff, 6), number(bits >> 22, 5))
}

/// The brightness that a screen shows for a number of the format sRGB.
fn from_srgb(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn from_half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
    let (exponent, fraction) = (i32::from(bits >> 10 & 0x1f), f32::from(bits & 0x3ff) / 1024.0);
    let value = if exponent == 0 { fraction / 16384.0 } else { (1.0 + fraction) * 2.0_f32.powi(exponent - 15) };
    sign * value
}

const COLORS: [[u8; 3]; 4] = [[200, 30, 40], [50, 210, 60], [70, 80, 220], [230, 220, 90]];
const OTHER_COLOR: [u8; 3] = [120, 10, 140];

#[test]
#[ignore = "needs the game's files"]
fn squares_look_as_computed() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();

    let turned = Mat3::from_quat(Quat::from_xyzw(0.1, -0.2, 0.5, 0.8).normalize());
    let [forward, up, right] = [turned.x_axis, turned.y_axis, turned.z_axis];
    let camera = Transform { rotation: turned, translation: Vec3::new(5000.0, -8000.0, 300.0), scale: 1.0 };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));

    // At a distance of 100, the edges of the picture are 50 from its center.
    let now = Transform {
        rotation: Mat3::from_quat(Quat::from_xyzw(0.6, 0.3, -0.1, 0.4).normalize()),
        translation: camera.translation + forward * 100.0,
        scale: 2.0,
    };
    let before = Transform { translation: now.translation + right * 2.0 + up, ..now };
    let back = now.inverse();
    let turn = |direction: Vec3| back.rotation * direction;
    let half = 25.0 / now.scale;
    // To the right, up and towards the camera.
    let normal = Vec3::new(0.3, -0.5, -0.8).normalize();
    let normal_in_world = right * normal.x + up * normal.y + forward * normal.z;
    let near = square(Vec3::ZERO, turn(right) * half, turn(up) * half, turn(normal_in_world));
    let far = square(turn(forward) * 10.0, turn(right) * 25.0, turn(up) * 25.0, turn(-forward));
    // Closest, but seen from behind.
    let hidden = square(turn(forward) * -10.0, turn(-right) * 30.0, turn(up) * 30.0, turn(forward));

    let surface = Surface::read(b"{}").unwrap();
    let look = Look {
        emissive: Vec3::new(0.5, 0.25, 0.75),
        back_light_power: 0.4,
        specular_scale: 1.0,
        smoothness: 0.5,
        ..Look::new(Features::SPECULAR, &surface)
    };
    let technique = Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS;
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let gloss = texture(&device, &queue, [[255; 3]; 4], false);
    let diffuse = [COLORS, [OTHER_COLOR; 4], [[255; 3]; 4]].map(|colors| texture(&device, &queue, colors, true));
    let meshes = [near, far, hidden].map(|shape| Mesh::new(&device, &shape));
    let objects: Vec<_> = meshes
        .iter()
        .zip(&diffuse)
        .map(|(mesh, diffuse)| {
            let textures = [(Slot::Diffuse, diffuse), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)];
            let material = Material {
                technique,
                look: &look,
                textures: &textures,
                tiling: Tiling { u: false, v: false },
                two_sided: false,
            };
            pass.prepare(mesh, &material, [&now, &before].map(Pose::from)).unwrap()
        })
        .collect();
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, &objects);
    let [color, normals, _, _, light, movement] = pixels(&device, &queue, commands, targets.images.each_ref());

    let at = |x: usize, y: usize| y * SIZE + x;
    // The near square goes from a quarter of the picture to three quarters.
    for (place, expected) in [
        ((23, 23), COLORS[0]),
        ((40, 23), COLORS[1]),
        ((23, 40), COLORS[2]),
        ((40, 40), COLORS[3]),
        ((13, 32), OTHER_COLOR),
        ((50, 32), OTHER_COLOR),
        ((32, 13), OTHER_COLOR),
        ((32, 50), OTHER_COLOR),
        ((1, 32), [0; 3]),
        ((32, 62), [0; 3]),
    ] {
        let [red, green, blue, back_light] = color[at(place.0, place.1)];
        assert_eq!([red, green, blue], expected, "at {place:?}");
        let expected = if expected == [0; 3] { 0 } else { 102 };
        assert_eq!(back_light, expected, "at {place:?}");
    }

    let middle = at(24, 24);
    let expected = Vec2::new(normal.x, normal.y) / (8.0 - 8.0 * normal.z).sqrt() + 0.5;
    let [a, b, c, d] = normals[middle];
    let ours = Vec2::new(f32::from(u16::from_le_bytes([a, b])), f32::from(u16::from_le_bytes([c, d]))) / 65535.0;
    assert!(ours.abs_diff_eq(expected, 0.005), "{ours} and {expected}");

    let [red, green, blue, _] = light[middle];
    let ours = Vec3::new(from_srgb(red), from_srgb(green), from_srgb(blue));
    let expected = look.emissive.powf(2.2);
    assert!(ours.abs_diff_eq(expected, 0.005), "{ours} and {expected}");

    // It moved by 2 to the left and 1 down. The picture is 100 wide there, and goes from 0 to 1 for this.
    let [a, b, c, d] = movement[middle];
    let ours = Vec2::new(from_half(u16::from_le_bytes([a, b])), from_half(u16::from_le_bytes([c, d])));
    assert!(ours.abs_diff_eq(Vec2::new(0.02, -0.01), 0.0005), "{ours}");
}

/// The part of a path that names a material, however it is written.
fn material_name(path: &str) -> String {
    let path = path.to_lowercase().replace('/', "\\");
    path.rsplit_once("materials\\").map_or(path.clone(), |(_, name)| name.into())
}

/// Which pass draws a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pass {
    /// With what decides about its shadow, and whether it has holes.
    Solid(Technique, Features, bool),
    /// One can see through it.
    Clear(Features),
}

/// Which pass draws a shape in a mesh, or `None` if it is none of these.
fn pass_of(nif: &Nif, shape: &TriShape, materials: &HashMap<String, Surface>) -> Option<Pass> {
    let geometry = &shape.geometry;
    let Some(Part::BSLightingShaderProperty(shader)) = nif.get(geometry.shader) else { return None };
    let look = &shader.surface;
    let alpha = match nif.get(geometry.alpha) {
        Some(Part::NiAlphaProperty(alpha)) => alpha.flags,
        _ => 0,
    };
    let blend = Blend { source: u32::from(alpha >> 1 & 15), destination: u32::from(alpha >> 5 & 15) };
    let (mut blend, mut has_alpha_test) = ((alpha & 1 != 0).then_some(blend), alpha >> 9 & 1 != 0);
    let has_bones = geometry.skin.0.is_some();
    let mut features = Features::from_bits_retain(look.shader.flags);
    let mut reflection = look.specular_color * look.specular_scale;
    if let Some(surface) = materials.get(&material_name(&look.shader.object.name)) {
        features = features.with_surface(surface);
        features.set(Features::SKINNED, has_bones);
        reflection = surface.parts.specular_color * surface.parts.specular_scale;
        (blend, has_alpha_test) = (surface.common.blend, surface.common.alpha_test);
    }
    if features.intersects(Features::REFRACTION | Features::TEMPORARY_REFRACTION) {
        return None;
    }
    let is_clear = blend.is_some() && !is_decal(features, blend);
    let features = features.fit_to(geometry.layout, has_bones, reflection);
    if is_clear {
        return Some(Pass::Clear(features));
    }
    let has_face_data = geometry.layout.offset(VertexPart::Eye).is_some();
    let technique = Technique::new(features, &Shape { blend, has_alpha_test, has_face_data, ..Shape::default() });
    let for_shadows = Features::CAST_SHADOWS
        | Features::DECAL
        | Features::DYNAMIC_DECAL
        | Features::SKINNED
        | Features::VERTEX_COLORS
        | Features::MODEL_SPACE_NORMALS;
    Some(Pass::Solid(technique, features & for_shadows, has_alpha_test))
}

/// Prepares a mesh with one color and a flat surface.
fn prepare<'a>(
    device: &Device,
    queue: &Queue,
    pass: &mut GeometryPass<'_>,
    mesh: &'a Mesh,
    look: &Look,
    place: &Transform,
) -> Object<'a> {
    let color = texture(device, queue, [OTHER_COLOR; 4], true);
    let normals = texture(device, queue, [[128, 128, 255]; 4], false);
    let gloss = texture(device, queue, [[255; 3]; 4], false);
    let textures = [(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)];
    let material = Material {
        technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS,
        look,
        textures: &textures,
        tiling: Tiling { u: false, v: false },
        two_sided: false,
    };
    pass.prepare(mesh, &material, [place.into(); 2]).unwrap()
}

/// A sun without light.
const NIGHT: Sun = Sun {
    direction: Vec3::X,
    color: Vec3::ZERO,
    effect_color: Vec3::ZERO,
    strength: 0.0,
    image_strength: 0.0,
    glare: 0.0,
    fog_power: 1.0,
    has_shadows: false,
};

/// The sun and lamps, without light from all sides and pictures.
fn lights_of(sun: Sun, lamps: Vec<Lamp>) -> Lights {
    Lights { sun, ambient: Ambient::default(), lamps, masks: Vec::new() }
}

/// How much of a lamp's light gets to a place with this normal.
fn reach(lamp: &Lamp, place: Vec3, normal: Vec3) -> f32 {
    let to_lamp = lamp.position - place;
    let left = 1.0 - (to_lamp.length() / lamp.radius).powi(2);
    left.max(0.0).powf(2.2) * to_lamp.normalize().dot(normal).max(0.0)
}

#[test]
#[ignore = "needs the game's files"]
fn holes_show_what_is_behind() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let camera = Transform { translation: Vec3::new(700.0, 800.0, 900.0), ..Transform::IDENTITY };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));
    let place = Transform { translation: camera.translation + Vec3::X * 100.0, ..camera };

    // The near one is drawn first and covers the middle. Its right half is a hole: less solid than 0.5.
    let [near, far] = [(0.0, 25.0), (10.0, 40.0)]
        .map(|(distance, half)| square(Vec3::X * distance, Vec3::Z * half, Vec3::Y * half, -Vec3::X))
        .map(|shape| Mesh::new(&device, &shape));
    let look = Look { alpha_threshold: 128, ..Look::new(Features::empty(), &Surface::read(b"{}").unwrap()) };
    let [r, g, b] = COLORS[0];
    let solid = [r, g, b, 140];
    let color = texture_with_holes(&device, &queue, [solid, [r, g, b, 120], solid, [r, g, b, 120]], true);
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let gloss = texture(&device, &queue, [[255; 3]; 4], false);
    let material = Material {
        technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS | Technique::ALPHA_TEST,
        look: &look,
        textures: &[(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)],
        tiling: Tiling { u: false, v: false },
        two_sided: false,
    };
    let near = pass.prepare(&near, &material, [Pose::from(&place); 2]).unwrap();
    let far = prepare(&device, &queue, &mut pass, &far, &look, &place);
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, &[near, far]);
    let [color, ..] = pixels(&device, &queue, commands, targets.images.each_ref());
    for (x, expected) in [(18, COLORS[0]), (24, COLORS[0]), (40, OTHER_COLOR), (46, OTHER_COLOR), (1, [0; 3])] {
        for y in [20, 32, 44] {
            assert_eq!(color[y * SIZE + x][..3], expected, "at {x}, {y}");
        }
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn bones_move_corners() {
    /// More than the shaders say that they can use.
    const UPPER: u8 = 200;
    const OTHER: u8 = 3;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let camera = Transform { translation: Vec3::new(700.0, 800.0, 900.0), ..Transform::IDENTITY };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));
    let ahead = Transform { translation: camera.translation + Vec3::X * 100.0, ..camera };
    let turn = Transform { rotation: Mat3::from_rotation_x(0.3) * Mat3::from_rotation_z(0.2), ..Transform::IDENTITY };
    let now = ahead * turn;
    let before = Transform { translation: now.translation + Vec3::new(0.0, 4.0, 2.0), ..now };

    let [upper, other] = [Vec3::new(0.0, 6.0, 8.0), Vec3::new(0.0, -10.0, 4.0)];
    let shape = square(Vec3::ZERO, Vec3::Z * 20.0, Vec3::Y * 20.0, -Vec3::X);
    // Where corners are, without bones that move them.
    let mut moved = shape.clone();
    let size = shape.geometry.layout.size();
    for (number, corner) in moved.vertices.chunks_mut(size).enumerate() {
        let by = if number < 2 { upper } else { (upper + other) / 2.0 };
        for (bytes, by) in corner.as_chunks_mut().0.iter_mut().zip(by.to_array()) {
            *bytes = (f32::from_le_bytes(*bytes) + by).to_le_bytes();
        }
    }
    let bones = |place: Transform| {
        let mut bones = vec![Transform { translation: Vec3::splat(1e6), ..Transform::IDENTITY }; 201];
        for (number, by) in [(UPPER, upper), (OTHER, other)] {
            bones[usize::from(number)] = place * Transform { translation: by, ..Transform::IDENTITY };
        }
        bones
    };
    let [bones_now, bones_before] = [now, before].map(bones);
    let nowhere = Transform::default();
    let with_bones = Mesh::new(&device, &with_bones(shape, [UPPER, OTHER]));
    let moved = Mesh::new(&device, &moved);

    let look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let color = texture(&device, &queue, COLORS, true);
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let gloss = texture(&device, &queue, [[255; 3]; 4], false);
    let mut material = Material {
        technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS,
        look: &look,
        textures: &[(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)],
        tiling: Tiling { u: false, v: false },
        two_sided: false,
    };
    let expected = pass.prepare(&moved, &material, [&now, &before].map(Pose::from)).unwrap();
    material.technique |= Technique::SKINNED;
    let poses = [&bones_now, &bones_before].map(|bones| Pose { place: &nowhere, bones });
    let ours = pass.prepare(&with_bones, &material, poses).unwrap();
    let [expected, ours] = [expected, ours].map(|object| {
        let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &view, &[object]);
        pixels(&device, &queue, commands, targets.images.each_ref())
    });
    assert_eq!(ours[0], expected[0]);
    assert!(COLORS.iter().all(|color| ours[0].iter().any(|pixel| pixel[..3] == *color)));
    let halves = |[a, b, c, d]: [u8; 4]| [[a, b], [c, d]].map(u16::from_le_bytes);
    for (&ours, &expected) in ours[1].iter().zip(&expected[1]) {
        for (ours, expected) in halves(ours).into_iter().zip(halves(expected)) {
            assert!(ours.abs_diff(expected) <= 2, "{ours} and {expected}");
        }
    }
    for (&ours, &expected) in ours[5].iter().zip(&expected[5]) {
        for (ours, expected) in halves(ours).into_iter().zip(halves(expected)) {
            let [ours, expected] = [ours, expected].map(from_half);
            assert!((ours - expected).abs() < 1e-4, "{ours} and {expected}");
        }
    }
    assert!(ours[5].iter().any(|&pixel| halves(pixel).iter().any(|&half| from_half(half).abs() > 0.01)));
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn lamps_light_all_in_their_reach() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let look = Look { smoothness: 1.0, ..Look::new(Features::empty(), &Surface::read(b"{}").unwrap()) };

    // From all sides, as each side of the cube around a lamp is something else.
    for turn in [[0.1, -0.2, 0.5, 0.8], [0.7, 0.3, -0.2, 0.4], [-0.5, 0.6, 0.4, -0.3], [-0.2, -0.8, 0.3, 0.1]] {
        let rotation = Mat3::from_quat(Quat::from_array(turn).normalize());
        let [forward, up, right] = [rotation.x_axis, rotation.y_axis, rotation.z_axis];
        let camera = Transform { rotation, translation: Vec3::new(500.0, -800.0, 300.0), scale: 1.0 };
        let view = view_from(&camera);
        frame.set(&queue, &frame_of(view));
        let place = Transform { translation: camera.translation + forward * 100.0, ..Transform::IDENTITY };
        let mesh = Mesh::new(&device, &square(Vec3::ZERO, right * 60.0, up * 60.0, -forward));
        let object = prepare(&device, &queue, &mut pass, &mesh, &look, &place);

        // The second has the camera inside, and reaches further than what one can see.
        for radius in [40.0, 3000.0] {
            let position = place.translation - forward * 20.0;
            let falloff = [0.0, 1.0, 2.0];
            let lamp =
                Lamp { position, radius, color: Vec3::ONE, strength: 1.0, fade: 1.0, falloff, ..Lamp::default() };
            let lights = lights_of(NIGHT, vec![lamp]);
            let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
            let lit = LightTargets::new(&device, SIZE as u32, SIZE as u32);
            let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
            pass.draw(&mut commands, &targets, &view, std::slice::from_ref(&object));
            light_pass.draw(&mut commands, &targets, &lit, &view, &lights, &[]).unwrap();
            let [light] = pixels(&device, &queue, commands, [&lit.light]);
            for (number, &pixel) in light.iter().enumerate() {
                let [x, y] = [number % SIZE, number / SIZE]
                    .map(|place| (place as f32 + 0.5 - SIZE as f32 / 2.0) * 100.0 / SIZE as f32);
                let expected = reach(&lamp, place.translation + right * x - up * y, -forward) / 3.0;
                let ours = from_small(pixel);
                assert!(ours.abs_diff_eq(Vec3::splat(expected), 0.01), "{ours} and {expected} at {x}, {y}");
            }
        }
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn light_falls_as_computed() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();

    let rotation = Mat3::from_quat(Quat::from_xyzw(0.1, -0.2, 0.5, 0.8).normalize());
    let [forward, up, right] = [rotation.x_axis, rotation.y_axis, rotation.z_axis];
    let camera = Transform { rotation, translation: Vec3::new(5000.0, -8000.0, 300.0), scale: 1.0 };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));

    let place = Transform { translation: camera.translation + forward * 100.0, ..Transform::IDENTITY };
    let normal = (right * 0.3 - up * 0.5 - forward * 0.8).normalize();
    let mesh = Mesh::new(&device, &square(Vec3::ZERO, right * 25.0, up * 25.0, normal));
    // Light that also goes to other sides than that of the sun would make this harder to compute.
    let look = Look {
        emissive: Vec3::new(0.5, 0.25, 0.75),
        back_light_power: 0.0,
        subsurface_rolloff: 0.0,
        specular_scale: 1.0,
        smoothness: 1.0,
        ..Look::new(Features::SPECULAR, &Surface::read(b"{}").unwrap())
    };
    let object = prepare(&device, &queue, &mut pass, &mesh, &look, &place);

    let ambient = Ambient {
        sides: [
            [Vec3::new(0.1, 0.2, 0.3), Vec3::new(0.7, 0.1, 0.2)],
            [Vec3::new(0.4, 0.3, 0.2), Vec3::new(0.2, 0.6, 0.3)],
            [Vec3::new(0.1, 0.1, 0.5), Vec3::new(0.5, 0.4, 0.9)],
        ],
    };
    // The mean, and half of the way from one side to the other for each axis.
    let mean: Vec3 = ambient.sides.as_flattened().iter().sum::<Vec3>() / 6.0;
    let sides = ambient.sides.iter().zip(normal.to_array());
    let from_all_sides = sides.fold(mean, |sum, ([start, end], along)| sum + (end - start) * 0.5 * along).powf(2.2);

    // Above the middle of the square, and one that does not reach it.
    let lamp = Lamp {
        position: place.translation + normal * 20.0,
        radius: 40.0,
        color: Vec3::new(0.2, 0.5, 0.9),
        strength: 2.0,
        fade: 0.75,
        falloff: [0.0, 1.0, 2.0],
        ..Lamp::default()
    };
    let far_lamp = Lamp { position: place.translation + normal * 45.0, ..lamp };
    // The pixel is half of its size away from the middle.
    let pixel = place.translation + (right - up) * (50.0 / SIZE as f32);
    let from_lamp = lamp.color.powf(2.2) * lamp.strength * lamp.fade * reach(&lamp, pixel, normal);

    // From the side of the camera, from behind the square, and from where one would see it if this was a mirror.
    let mirrored = forward - normal * normal.dot(forward) * 2.0;
    for (direction, is_bright) in [(forward + right * 0.5, false), (right * 0.2 - forward, false), (-mirrored, true)] {
        let sun = Sun {
            direction: direction.normalize(),
            color: Vec3::new(0.9, 0.8, 0.6),
            effect_color: Vec3::ZERO,
            strength: 1.5,
            image_strength: 0.8,
            glare: 1.0,
            fog_power: 1.0,
            has_shadows: false,
        };
        let lights = Lights { sun, ambient, lamps: vec![lamp, far_lamp], masks: Vec::new() };
        let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
        let lit = LightTargets::new(&device, SIZE as u32, SIZE as u32);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &view, std::slice::from_ref(&object));
        light_pass.draw(&mut commands, &targets, &lit, &view, &lights, &[]).unwrap();
        let images = [&lit.light, &lit.reflection, &lit.image];
        let images = pixels(&device, &queue, commands, images)
            .map(|pixels| pixels.into_iter().map(from_small).collect::<Vec<_>>());
        let [light, reflection, image] = &images;

        // Large numbers in these images are less precise.
        let is_close = |ours: Vec3, expected: Vec3| (ours - expected).abs().cmple(expected / 32.0 + 0.005).all();
        let cosine = normal.dot(-sun.direction).max(0.0);
        let from_sun = sun.color.powf(2.2) * sun.strength * sun.image_strength * cosine;
        let middle = SIZE * SIZE / 2 + SIZE / 2;
        let expected = (from_sun + from_lamp + from_all_sides) / 3.0;
        assert!(is_close(light[middle], expected), "{} and {expected}", light[middle]);
        assert_eq!(reflection[middle].min_element() > 1.0, is_bright, "{}", reflection[middle]);

        let color = Vec3::from(OTHER_COLOR.map(from_srgb));
        let expected = color * (from_sun + from_lamp + from_all_sides) + look.emissive.powf(2.2) + reflection[middle];
        assert!(is_close(image[middle], expected), "{} and {expected}", image[middle]);
        // Where there is nothing.
        assert_eq!([light[0], reflection[0]], [Vec3::ZERO; 2]);
    }
}

/// The colors that effects in front of a glowing wall have, by how far to the right they are. All but the last have
/// one of these looks, some with another way to mix.
fn mixed(
    view: &View,
    emissive: Vec3,
    texel: [u8; 4],
    [red, blue, solid, soft, lit]: [&effect_pass::Look; 5],
    lamp: &Lamp,
) -> [(i32, Vec3); 7] {
    let wall = emissive.powf(2.2);
    let [r, g, b, alpha] = texel;
    let texel = Vec3::from([r, g, b].map(from_srgb));
    let color = |look: &effect_pass::Look| (look.color * look.color_scale).powf(2.2) * texel;
    let alpha = |look: &effect_pass::Look| look.alpha * look.alpha * look.fade * f32::from(alpha) / 255.0;
    let over = |look: &effect_pass::Look, behind: Vec3| behind.lerp(color(look), alpha(look));
    // The shader takes the depths of the world for all depths, so that the wall seems further away to it.
    let [near, far] = view.depths;
    let depth = 0.01 + 0.99 * (1.0 - (near * far / 100.0 - near) / (far - near));
    let wall_for_shader = near * far / ((1.0 - depth) * (far - near) + near);
    let softness = (wall_for_shader - 95.0) / 20.0;
    let from_lamp = lamp.color.powf(2.2) * lamp.strength * lamp.fade * (1.0_f32 - 0.25).powf(2.2);
    let influence = f32::from(lit.lighting_influence) / 255.0;
    let lit_color = color(lit) * Vec3::ONE.lerp(from_lamp, influence);
    [
        (-40, over(red, over(blue, wall))),
        (-24, wall + color(red) * alpha(red)),
        (-8, wall * Vec3::ONE.lerp(color(red), alpha(red))),
        (8, color(solid)),
        (24, wall.lerp(color(soft), alpha(soft) * softness)),
        (40, wall.lerp(lit_color, alpha(lit))),
        (0, wall),
    ]
}

/// Draws effects in front of a wall that glows, side by side, and compares the colors.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn effects_mix_with_what_is_behind() {
    const STANDARD: Option<Blend> = Some(Blend { source: 6, destination: 7 });
    const ADDITIVE: Option<Blend> = Some(Blend { source: 6, destination: 0 });
    const MULTIPLIED: Option<Blend> = Some(Blend { source: 4, destination: 1 });
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let mut effect_pass = EffectPass::new(&device, &groups, &frame).unwrap();
    let camera = Transform { translation: Vec3::new(700.0, 800.0, 900.0), ..Transform::IDENTITY };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));

    let at = |distance: f32, right: f32| Transform {
        translation: camera.translation + Vec3::new(distance, 0.0, right * distance / 100.0),
        ..Transform::IDENTITY
    };
    let emissive = Vec3::new(0.8, 0.5, 0.6);
    let look = Look { emissive, ..Look::new(Features::SPECULAR, &Surface::read(b"{}").unwrap()) };
    let wall = Mesh::new(&device, &square(Vec3::ZERO, Vec3::Z * 60.0, Vec3::Y * 60.0, -Vec3::X));
    let wall = prepare(&device, &queue, &mut pass, &wall, &look, &at(100.0, 0.0));

    let effect = |color: [f32; 3], alpha, blend| effect_pass::Look {
        color: color.into(),
        alpha,
        blend,
        fade: 0.9,
        color_scale: 0.8,
        has_texture: true,
        ..effect_pass::Look::new(Features::DEPTH_TEST | Features::DEPTH_WRITE, &Effect::read(b"{}").unwrap())
    };
    let red = effect([0.9, 0.2, 0.1], 0.7, STANDARD);
    let blue = effect([0.1, 0.3, 0.9], 0.6, STANDARD);
    let solid = effect_pass::Look { fade: 1.0, ..effect([0.2, 0.9, 0.3], 1.0, None) };
    let mut soft = effect_pass::Look { soft_depth: 20.0, ..red.clone() };
    soft.features |= Features::SOFT;
    let mut lit = effect_pass::Look { lighting_influence: 128, ..effect([0.9, 0.9, 1.0], 0.9, STANDARD) };
    lit.features |= Features::EFFECT_LIGHTING;
    // From left to right, and each strip with the nearest first.
    let effects = [
        (at(60.0, -40.0), &red),
        (at(80.0, -40.0), &blue),
        (at(80.0, -24.0), &effect([0.9, 0.2, 0.1], 0.7, ADDITIVE)),
        // Behind the wall.
        (at(110.0, -24.0), &effect([0.9; 3], 1.0, ADDITIVE)),
        (at(80.0, -8.0), &effect([0.9, 0.2, 0.1], 0.7, MULTIPLIED)),
        (at(60.0, 8.0), &solid),
        (at(80.0, 8.0), &blue),
        (at(95.0, 24.0), &soft),
        (at(80.0, 40.0), &lit),
    ];

    let sun = Sun { direction: Vec3::X, color: Vec3::new(0.7, 0.6, 0.5), strength: 0.0, image_strength: 1.0, ..NIGHT };
    // The wall has nothing of this light, as it only reaches the last strip.
    let place = at(80.0, 40.0).translation - Vec3::X * 5.0;
    let lamp = Lamp {
        position: place,
        radius: 10.0,
        color: Vec3::new(0.3, 0.9, 0.6),
        strength: 1.5,
        fade: 0.8,
        falloff: [1.0; 3],
        ..Lamp::default()
    };
    let far_lamps = [30.0; 4].map(|distance| Lamp { position: place - Vec3::Y * distance, ..lamp });
    let lamps = far_lamps.into_iter().chain([lamp]).collect();
    let lights = lights_of(sun, lamps);

    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let images = LightTargets::new(&device, SIZE as u32, SIZE as u32);
    let mesh = Mesh::new(&device, &square(Vec3::ZERO, Vec3::Z * 3.0, Vec3::Y * 10.0, -Vec3::X));
    let texel = [150, 220, 190, 200];
    let color = texture_with_holes(&device, &queue, [texel; 4], true);
    let effects = effects.map(|(place, look)| {
        let textures = &[(effect_pass::Slot::Base, &color)];
        let tiling = Tiling { u: false, v: false };
        let material = effect_pass::Material { look, textures, tiling, two_sided: false };
        over(effect_pass.prepare(&mesh, &material, Pose::from(&place), (&view, &lights), &targets.depth))
    });
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, std::slice::from_ref(&wall));
    light_pass.draw(&mut commands, &targets, &images, &view, &lights, &[]).unwrap();
    draw_layers(&mut commands, &images.image, &targets.depth, &effects);
    let [image] = pixels(&device, &queue, commands, [&images.image]);

    for (right, expected) in mixed(&view, emissive, texel, [&red, &blue, &solid, &soft, &lit], &lamp) {
        let x = (right + 50) * SIZE as i32 / 100;
        let ours = from_small(image[SIZE / 2 * SIZE + x as usize]);
        let is_close = (ours - expected).abs().cmple(expected / 32.0 + 0.005).all();
        assert!(is_close, "{ours} and {expected} at {right}");
    }
}

/// Puts pictures on a wall that is at an angle, in the same plane, and compares the colors.
/// An effect that is on nothing else.
fn over<'a>(prepared: f4_render::shader::Result<Prepared<'a>>) -> Layer<'a> {
    match prepared.unwrap() {
        Prepared::Over(layer) => layer,
        Prepared::OnSurface(_) => panic!("on a surface"),
    }
}

/// What strips of clear surfaces, some with effects, look like in front of a wall. The first number is how far to the
/// right one is.
fn lit_and_mixed(
    emissive: Vec3,
    [red, green, blue, alpha]: [u8; 4],
    (clear, effect): (&Look, &effect_pass::Look),
    (sun, lamp): (&Sun, &Lamp),
) -> [(i32, Vec3); 4] {
    let wall = emissive.powf(2.2);
    let texel = Vec3::from([red, green, blue].map(from_srgb));
    let from_sun = sun.color.powf(2.2) * sun.strength * sun.image_strength;
    // The shader takes the square of what is left at this distance.
    let from_lamp = lamp.color.powf(2.2) * lamp.strength * lamp.fade * (1.0 - (5.0_f32 / 8.0).powi(2)).powf(4.4);
    let over_clear = |behind: Vec3, light| behind.lerp(texel * (light + clear.emissive.powf(2.2)), clear.alpha);
    let alpha = effect.alpha * effect.alpha * f32::from(alpha) / 255.0;
    let over_effect = |behind: Vec3| behind.lerp(effect.color.powf(2.2) * texel, alpha);
    [
        (-33, over_clear(over_effect(wall), from_sun)),
        (-11, over_effect(over_clear(wall, from_sun))),
        (11, wall),
        (33, over_clear(wall, from_sun + from_lamp)),
    ]
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn clear_surfaces_are_lit_and_mix() {
    const STANDARD: Option<Blend> = Some(Blend { source: 6, destination: 7 });
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let mut effect_pass = EffectPass::new(&device, &groups, &frame).unwrap();
    let mut forward_pass = ForwardPass::new(&device, &groups, &frame).unwrap();
    let camera = Transform { translation: Vec3::new(700.0, 800.0, 900.0), ..Transform::IDENTITY };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));

    // All are twice as large as their meshes, and upside down.
    let at = |distance: f32, right: f32| Transform {
        rotation: Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0)),
        translation: camera.translation + Vec3::new(distance, 0.0, right * distance / 100.0),
        scale: 2.0,
    };
    let surface = Surface::read(b"{}").unwrap();
    let emissive = Vec3::new(0.8, 0.5, 0.6);
    let look = Look { emissive, ..Look::new(Features::SPECULAR, &surface) };
    let wall_mesh = Mesh::new(&device, &square(Vec3::ZERO, Vec3::Z * 30.0, Vec3::Y * 30.0, -Vec3::X));
    let wall = prepare(&device, &queue, &mut pass, &wall_mesh, &look, &at(100.0, 0.0));

    let sun = Sun { direction: Vec3::X, color: Vec3::new(0.7, 0.6, 0.5), strength: 0.6, image_strength: 1.2, ..NIGHT };
    // Only the last strip is near a lamp, which only reaches its edge.
    let mut last = at(80.0, 33.0);
    let place = last.translation - Vec3::X * 5.0;
    last.translation.y += 18.5;
    let lamp = Lamp {
        position: place,
        radius: 8.0,
        color: Vec3::new(0.3, 0.9, 0.6),
        strength: 1.2,
        falloff: [1.0; 3],
        ..Lamp::default()
    };
    // They do not reach it, and are more than what the shader has room for.
    let far_lamps = [40.0; 7].map(|distance| Lamp { position: place + Vec3::Z * distance, ..lamp });
    let lights = lights_of(sun, far_lamps.into_iter().chain([lamp]).collect());
    let dark = lights_of(Sun { strength: 0.0, ..sun }, Vec::new());

    let clear_look = Look {
        alpha: 0.6,
        blend: STANDARD,
        emissive: Vec3::new(0.2, 0.3, 0.5),
        back_light_power: 0.0,
        subsurface_rolloff: 0.0,
        // Without shine, whose brightness depends on much more.
        features: Features::DEPTH_TEST,
        ..Look::new(Features::empty(), &surface)
    };
    let effect_look = effect_pass::Look {
        color: Vec3::new(0.9, 0.2, 0.1),
        alpha: 0.7,
        blend: STANDARD,
        has_texture: true,
        ..effect_pass::Look::new(Features::DEPTH_TEST, &Effect::read(b"{}").unwrap())
    };
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let images = LightTargets::new(&device, SIZE as u32, SIZE as u32);
    let mesh = Mesh::new(&device, &square(Vec3::ZERO, Vec3::Z * 3.0, Vec3::Y * 10.0, -Vec3::X));
    let texel = [150, 220, 190, 200];
    let color = texture_with_holes(&device, &queue, [texel; 4], true);
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let gloss = texture(&device, &queue, [[255; 3]; 4], false);
    let cube = Texture { width: 1, height: 1, levels: 1, sides: 6, format: Format::Bgra8, data: vec![0; 24] };
    let environment = &upload(&device, &queue, &cube, true);
    let tiling = Tiling { u: false, v: false };
    let mut clear = |place: Transform| {
        let textures = &[(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)];
        let material = forward_pass::Material { look: &clear_look, textures, environment, tiling, two_sided: false };
        forward_pass.prepare(&mesh, &material, Pose::from(&place), (&view, &lights)).unwrap()
    };
    let mut effect = |distance, right| {
        let textures = &[(effect_pass::Slot::Base, &color)];
        let material = effect_pass::Material { look: &effect_look, textures, tiling, two_sided: false };
        let pose = at(distance, right);
        over(effect_pass.prepare(&mesh, &material, Pose::from(&pose), (&view, &lights), &targets.depth))
    };
    // From left to right, and each strip with the nearest first. One is behind the wall.
    let layers = [
        clear(at(60.0, -33.0)),
        effect(80.0, -33.0),
        effect(60.0, -11.0),
        clear(at(80.0, -11.0)),
        clear(at(110.0, 11.0)),
        clear(last),
    ];
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, std::slice::from_ref(&wall));
    light_pass.draw(&mut commands, &targets, &images, &view, &dark, &[]).unwrap();
    draw_layers(&mut commands, &images.image, &targets.depth, &layers);
    let [image] = pixels(&device, &queue, commands, [&images.image]);

    for (right, expected) in lit_and_mixed(emissive, texel, (&clear_look, &effect_look), (&sun, &lamp)) {
        let x = (right + 50) * SIZE as i32 / 100;
        let ours = from_small(image[SIZE / 2 * SIZE + x as usize]);
        let is_close = (ours - expected).abs().cmple(expected / 32.0 + 0.005).all();
        assert!(is_close, "{ours} and {expected} at {right}");
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn decals_mix_with_their_wall() {
    const ALPHA: u8 = 204;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let camera = Transform { translation: Vec3::new(700.0, 800.0, 900.0), ..Transform::IDENTITY };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));
    let turned = Mat3::from_rotation_z(0.6) * Mat3::from_rotation_y(0.4);
    let place = Transform { rotation: turned, translation: camera.translation + Vec3::X * 100.0, scale: 1.0 };

    let at = |right: f32, back: f32, half: f32| {
        Mesh::new(&device, &square(Vec3::new(back, 0.0, right), Vec3::Z * half, Vec3::Y * half * 3.0, -Vec3::X))
    };
    // From left to right: two mixed ones of which the first is closer, a solid and a multiplied one, and one behind the wall.
    let meshes = [at(-24.0, -0.1, 5.0), at(-24.0, 0.0, 5.0), at(-8.0, 0.0, 5.0), at(8.0, 0.0, 5.0), at(24.0, 3.0, 5.0)];
    let wall = at(0.0, 0.0, 70.0);
    let plain = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let decal = |blend: Option<[u32; 2]>, alpha| Look {
        features: Features::DECAL,
        blend: blend.map(|[source, destination]| Blend { source, destination }),
        alpha,
        ..plain.clone()
    };
    let half = decal(Some([6, 7]), 0.5);
    let looks = [half.clone(), half, decal(None, 1.0), decal(Some([4, 1]), 1.0), decal(Some([6, 7]), 1.0)];
    let [r, g, b] = COLORS[0];
    let color = texture_with_holes(&device, &queue, [[r, g, b, ALPHA]; 4], true);
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let gloss = texture(&device, &queue, [[100; 3]; 4], false);
    let textures = &[(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)];
    // The order in which they are given does not matter.
    let mut objects = Vec::new();
    for (mesh, look) in meshes.iter().zip(&looks) {
        let technique = Technique::new(look.features, &Shape { blend: look.blend, ..Shape::default() });
        let material = Material { technique, look, textures, tiling: Tiling { u: false, v: false }, two_sided: false };
        objects.push(pass.prepare(mesh, &material, [Pose::from(&place); 2]).unwrap());
    }
    objects.push(prepare(&device, &queue, &mut pass, &wall, &plain, &place));
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, &objects);
    let [color, _, environment, material, ..] = pixels(&device, &queue, commands, targets.images.each_ref());

    let linear = |color: [u8; 3]| Vec3::from(color.map(from_srgb));
    let (new, old) = (linear(COLORS[0]), linear(OTHER_COLOR));
    let mixed = (0..2).fold(old, |color, _| color.lerp(new, 0.5 * f32::from(ALPHA) / 255.0));
    let bare = SIZE / 2 * SIZE + 1;
    for (right, expected) in [(-24.0, mixed), (-8.0, new), (8.0, new * old), (24.0, old), (0.0, old)] {
        for (up, side) in [(-10.0, -4.0), (0.0, 0.0), (0.0, 4.0), (10.0, 4.0)] {
            let side = if right == 0.0 { 0.0 } else { side };
            let point = turned * Vec3::new(0.0, up, right + side) + Vec3::X * 100.0;
            let [x, y] = [point.z, -point.y].map(|part| ((part / point.x + 0.5) * SIZE as f32) as usize);
            let pixel = y * SIZE + x;
            let ours = linear([color[pixel][0], color[pixel][1], color[pixel][2]]);
            assert!(ours.abs_diff_eq(expected, 0.01), "at {right}, {up}, {side}: {ours} instead of {expected}");
            if right != -8.0 {
                let last = |image: &[[u8; 4]], pixel: usize| image[pixel][3];
                assert_eq!(last(&environment, pixel), last(&environment, bare), "at {right}");
                assert_eq!(last(&material, pixel), last(&material, bare), "at {right}");
            }
        }
    }
}

/// Every version of the pass that meshes need, with every layout of vertices that they have there.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn faint_surfaces_leave_out_pixels() {
    /// How solid something must be so that it covers a pixel, for each square of 4 by 4.
    const PATTERN: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let view = view_from(&Transform::IDENTITY);
    frame.set(&queue, &frame_of(view));
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let place = Transform { translation: Vec3::X * 100.0, ..Transform::IDENTITY };
    let plain = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let [wall, near] =
        [0.0, -5.0].map(|back| Mesh::new(&device, &square(Vec3::X * back, Vec3::Z * 60.0, Vec3::Y * 60.0, -Vec3::X)));
    let color = texture(&device, &queue, [COLORS[0]; 4], true);
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let gloss = texture(&device, &queue, [[100; 3]; 4], false);
    let textures = &[(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)];
    for (alpha, features) in [(0.3, Features::empty()), (0.7, Features::empty()), (0.3, Features::INVERTED_FADE)] {
        let look = &Look { alpha, features, ..plain.clone() };
        let technique = Technique::new(features, &Shape { is_see_through: true, ..Shape::default() });
        let material = Material { technique, look, textures, tiling: Tiling { u: false, v: false }, two_sided: false };
        let objects = [
            pass.prepare(&near, &material, [Pose::from(&place); 2]).unwrap(),
            prepare(&device, &queue, &mut pass, &wall, &plain, &place),
        ];
        let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &view, &objects);
        let [color, ..] = pixels(&device, &queue, commands, targets.images.each_ref());
        for (place, &[red, green, blue, _]) in color.iter().enumerate() {
            let [x, y] = [place % SIZE, place / SIZE];
            let needed = PATTERN[y % 4][x % 4] as f32 / 15.0;
            let is_covered = if features.is_empty() { needed <= alpha } else { needed >= 1.0 - alpha };
            let expected = if is_covered { COLORS[0] } else { OTHER_COLOR };
            assert_eq!([red, green, blue], expected, "at {x}, {y} with {alpha} and {features:?}");
        }
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn effects_change_the_color_of_their_wall() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut effect_pass = EffectPass::new(&device, &groups, &frame).unwrap();
    let camera = Transform { translation: Vec3::new(700.0, 800.0, 900.0), ..Transform::IDENTITY };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));
    let turned = Mat3::from_rotation_z(0.6) * Mat3::from_rotation_y(0.4);
    let place = Transform { rotation: turned, translation: camera.translation + Vec3::X * 100.0, scale: 1.0 };

    let at = |right: f32, back: f32, half: f32| {
        Mesh::new(&device, &square(Vec3::new(back, 0.0, right), Vec3::Z * half, Vec3::Y * half * 3.0, -Vec3::X))
    };
    let effect = |blend: Option<[u32; 2]>, alpha| effect_pass::Look {
        color: Vec3::new(0.9, 0.7, 0.4),
        alpha,
        blend: blend.map(|[source, destination]| Blend { source, destination }),
        has_texture: true,
        features: Features::DECAL | Features::DEPTH_TEST | Features::DEPTH_WRITE,
        ..effect_pass::Look::new(Features::empty(), &Effect::read(b"{}").unwrap())
    };
    // From left to right: mixed, solid, multiplied, and mixed but behind the wall.
    let effects = [
        (at(-24.0, 0.0, 5.0), effect(Some([6, 7]), 0.8)),
        (at(-8.0, 0.0, 5.0), effect(None, 1.0)),
        (at(8.0, 0.0, 5.0), effect(Some([4, 1]), 1.0)),
        (at(24.0, 3.0, 5.0), effect(Some([6, 7]), 1.0)),
    ];
    let texel = [150, 220, 190, 200];
    let color = texture_with_holes(&device, &queue, [texel; 4], true);
    let sun = Sun { direction: Vec3::X, color: Vec3::ONE, strength: 1.0, image_strength: 1.0, ..NIGHT };
    let lights = lights_of(sun, Vec::new());
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    // The order in which they are given does not matter.
    let mut objects = Vec::new();
    for (mesh, look) in &effects {
        let textures = &[(effect_pass::Slot::Base, &color)];
        let tiling = Tiling { u: false, v: false };
        let material = effect_pass::Material { look, textures, tiling, two_sided: false };
        match effect_pass.prepare(mesh, &material, Pose::from(&place), (&view, &lights), &targets.depth).unwrap() {
            Prepared::OnSurface(object) => objects.push(object),
            Prepared::Over(_) => panic!("not on a surface"),
        }
    }
    let plain = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let wall = at(0.0, 0.0, 70.0);
    objects.push(prepare(&device, &queue, &mut pass, &wall, &plain, &place));
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, &objects);
    let [color, others @ ..] = pixels(&device, &queue, commands, targets.images.each_ref());

    let linear = |color: [u8; 3]| Vec3::from(color.map(from_srgb));
    let [r, g, b, alpha] = texel;
    let (new, old) = (linear([r, g, b]) * Vec3::new(0.9, 0.7, 0.4).powf(2.2), linear(OTHER_COLOR));
    let alpha = f32::from(alpha) / 255.0;
    let mixed = old.lerp(new, 0.8 * 0.8 * alpha);
    let multiplied = old * Vec3::ONE.lerp(new, alpha);
    let bare = SIZE / 2 * SIZE + 1;
    for (right, expected) in [(-24.0, mixed), (-8.0, new), (8.0, multiplied), (24.0, old), (0.0, old)] {
        // Without being brought closer, only some pixels would be in front of the wall.
        for (up, side) in (-12..=12).flat_map(|up| [-3.0, 0.0, 3.0].map(|side| (up as f32, side))) {
            let point = turned * Vec3::new(0.0, up, right + side) + Vec3::X * 100.0;
            let [x, y] = [point.z, -point.y].map(|part| ((part / point.x + 0.5) * SIZE as f32) as usize);
            let pixel = y * SIZE + x;
            let [r, g, b, _] = color[pixel];
            let ours = linear([r, g, b]);
            assert!(ours.abs_diff_eq(expected, 0.01), "at {right}, {up}, {side}: {ours} instead of {expected}");
            assert!(others.iter().all(|image| image[pixel] == image[bare]), "at {right}, {up}, {side}");
        }
    }
}

#[test]
#[ignore = "needs the game's files"]
fn every_mesh_has_its_shaders() {
    let materials = Mutex::new(HashMap::new());
    check_archived(".bgsm", |entry, contents| {
        let surface = Surface::read(&contents).map_err(|error| error.to_string())?;
        materials.lock().unwrap().insert(material_name(path_of(entry)), surface);
        Ok(())
    });
    let materials = materials.into_inner().unwrap();
    let used = Mutex::new((HashMap::new(), 0));
    check_archived(".nif", |_, contents| {
        // Another test looks at the meshes that cannot be read.
        let Ok(nif) = Nif::read(&contents) else { return Ok(()) };
        for shape in nif.blocks.iter().filter_map(Part::shape) {
            let Some(pass) = pass_of(&nif, shape, &materials) else { continue };
            let mut used = used.lock().unwrap();
            let key = (pass, shape.geometry.layout.bits);
            used.0.entry(key).or_insert_with(|| TriShape {
                vertices: vec![0; 256],
                triangles: vec![[0; 3]],
                ..shape.clone()
            });
            used.1 += 1;
        }
        Ok(())
    });
    let (used, shapes) = used.into_inner().unwrap();

    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut geometry_pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut forward_pass = ForwardPass::new(&device, &groups, &frame).unwrap();
    let mut shadow_pass = ShadowPass::new(&device, &groups).unwrap();
    let white = texture(&device, &queue, [[255; 3]; 4], false);
    let cube = Texture { width: 1, height: 1, levels: 1, sides: 6, format: Format::Bgra8, data: vec![0; 24] };
    let environment = &upload(&device, &queue, &cube, true);
    let textures =
        &[Slot::Diffuse, Slot::Normal, Slot::SmoothSpecular, Slot::Glow, Slot::Palette].map(|slot| (slot, &white));
    let look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let (tiling, two_sided) = (Tiling { u: true, v: true }, false);
    let pose = Pose { place: &Transform::IDENTITY, bones: &[Transform::IDENTITY] };
    let view = view_from(&Transform::IDENTITY);
    let sun = Sun { direction: Vec3::X, color: Vec3::ONE, strength: 1.0, image_strength: 1.0, ..NIGHT };
    let lights = lights_of(sun, Vec::new());
    let [mut failed, mut clear, mut shadows] = [0; 3];
    for (&(pass, layout), shape) in &used {
        let mesh = Mesh::new(&device, shape);
        let result = match pass {
            Pass::Solid(technique, features, has_holes) => {
                let look = &Look { features, ..look.clone() };
                let material = Material { technique, look, textures, tiling, two_sided };
                let caster = shadow_pass.prepare(&mesh, &material, has_holes, pose);
                geometry_pass.prepare(&mesh, &material, [pose; 2]).and(caster).map(|caster| {
                    shadows += usize::from(caster.is_some());
                })
            }
            Pass::Clear(features) => {
                clear += 1;
                let look = &Look { features, ..look.clone() };
                let material = forward_pass::Material { look, textures, environment, tiling, two_sided };
                forward_pass.prepare(&mesh, &material, pose, (&view, &lights)).map(|_| ())
            }
        };
        if let Err(error) = result {
            // Some meshes lack what their shader reads.
            let error = error.to_string();
            assert!(error.contains("vertices without"), "{pass:?} with {layout:#x}: {error}");
            failed += 1;
        }
    }
    let numbers = (used.len(), clear, shadows, shapes);
    assert!(
        numbers.0 >= 212 && clear >= 21 && failed <= 6 && shadows >= 71 && shapes >= 1_179_913,
        "{failed} of {numbers:?}"
    );
}
