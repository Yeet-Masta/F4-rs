//! Draws with the game's own shaders on the processor, with `llvmpipe`.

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
    material::{Surface, Tiling},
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
    Features, Frame, View,
    frame::{Fog, HairShine},
    geometry_pass::{GeometryPass, Material, Mesh, Shape, Slot, Targets, Technique},
    surface::Look,
    texture::upload,
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use wgpu::{
    Adapter, Backends, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Device, DeviceDescriptor, DeviceType,
    Instance, InstanceDescriptor, MapMode, PollType, Queue, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureView,
};

/// The place of the pass in the package.
const GEOMETRY_PASS: usize = 8;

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

/// Copies pictures with 4 bytes for each pixel.
fn pictures(
    device: &Device,
    queue: &Queue,
    pass: &GeometryPass<'_>,
    objects: &[f4_render::geometry_pass::Object<'_>],
) -> [Vec<[u8; 4]>; 6] {
    let targets = Targets::new(device, SIZE as u32, SIZE as u32);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, objects);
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
            bound: Sphere::default(),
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
    let pixels = (0..16).flat_map(|pixel| {
        let [red, green, blue] = colors[pixel / 8 * 2 + pixel % 4 / 2];
        [blue, green, red, 255]
    });
    let texture = Texture { width: 4, height: 4, levels: 1, sides: 1, format: Format::Bgra8, data: pixels.collect() };
    upload(device, queue, &texture, has_colors)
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
    let mut pass = GeometryPass::new(&device, &groups[GEOMETRY_PASS]);

    let turned = Mat3::from_quat(Quat::from_xyzw(0.1, -0.2, 0.5, 0.8).normalize());
    let [forward, up, right] = [turned.x_axis, turned.y_axis, turned.z_axis];
    let camera = Transform { rotation: turned, translation: Vec3::new(5000.0, -8000.0, 300.0), scale: 1.0 };
    let frustum =
        Frustum { left: -0.5, right: 0.5, top: 0.5, bottom: -0.5, near: 1.0, far: 1000.0, orthographic: false };
    let view = View::new(&camera, &frustum);
    pass.set_frame(
        &queue,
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
            pass.prepare(mesh, &material, [&now, &before]).unwrap()
        })
        .collect();
    let [color, normals, _, _, light, movement] = pictures(&device, &queue, &pass, &objects);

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

/// The technique of a shape in a mesh, or `None` if another pass draws it.
fn technique_of(nif: &Nif, shape: &TriShape, materials: &HashMap<String, Surface>) -> Option<Technique> {
    let geometry = &shape.geometry;
    let Some(Part::BSLightingShaderProperty(shader)) = nif.get(geometry.shader) else { return None };
    let look = &shader.surface;
    let alpha = match nif.get(geometry.alpha) {
        Some(Part::NiAlphaProperty(alpha)) => alpha.flags,
        _ => 0,
    };
    let (mut blends, mut has_alpha_test) = (alpha & 1 != 0, alpha >> 9 & 1 != 0);
    let has_bones = geometry.skin.0.is_some();
    let mut features = Features::from_bits_retain(look.shader.flags);
    let mut reflection = look.specular_color * look.specular_scale;
    if let Some(surface) = materials.get(&material_name(&look.shader.object.name)) {
        features = features.with_surface(surface);
        features.set(Features::SKINNED, has_bones);
        reflection = surface.parts.specular_color * surface.parts.specular_scale;
        (blends, has_alpha_test) = (surface.common.blend.is_some(), surface.common.alpha_test);
    }
    if blends || features.intersects(Features::REFRACTION | Features::TEMPORARY_REFRACTION) {
        return None;
    }
    let features = features.fit_to(geometry.layout, has_bones, reflection);
    let has_face_data = geometry.layout.offset(VertexPart::Eye).is_some();
    Some(Technique::new(features, &Shape { has_alpha_test, has_face_data, ..Shape::default() }))
}

/// Every version of the pass that meshes need, with every layout of vertices that they have there.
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
            let Some(technique) = technique_of(&nif, shape, &materials) else { continue };
            let mut used = used.lock().unwrap();
            let key = (technique, shape.geometry.layout.bits);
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
    let mut pass = GeometryPass::new(&device, &groups[GEOMETRY_PASS]);
    let white = texture(&device, &queue, [[255; 3]; 4], false);
    let textures =
        [Slot::Diffuse, Slot::Normal, Slot::SmoothSpecular, Slot::Glow, Slot::Palette].map(|slot| (slot, &white));
    let look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let mut failed = 0;
    for (&(technique, layout), shape) in &used {
        let mesh = Mesh::new(&device, shape);
        let tiling = Tiling { u: true, v: true };
        let material = Material { technique, look: &look, textures: &textures, tiling, two_sided: false };
        if let Err(error) = pass.prepare(&mesh, &material, [&Transform::IDENTITY; 2]) {
            // Some meshes lack what their shader reads. Bones are not ported yet.
            let error = error.to_string();
            let is_known = error.contains("vertices without") || technique.contains(Technique::SKINNED);
            assert!(is_known, "{technique:?} with {layout:#x}: {error}");
            failed += 1;
        }
    }
    assert!(used.len() >= 78 && failed <= 38 && shapes >= 1_135_735, "{failed} of {}, {shapes} shapes", used.len());
}
