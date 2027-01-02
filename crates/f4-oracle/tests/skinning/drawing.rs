//! Skins that the game's shaders move on the processor, with `llvmpipe`, compared with corners that are moved before.

use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use f4_animation::Pose;
use f4_core::{
    maths::{Frustum, Sphere, Transform},
    random::Random,
};
use f4_formats::{
    material::{Surface, Tiling},
    nif::{
        Nif,
        shape::{TriShape, VertexLayout, VertexPart},
    },
    shader::read_shaders,
    texture::{Format, Texture},
};
use f4_render::{
    Features, Frame, FrameBuffer, View,
    frame::Fog,
    geometry_pass::{GeometryPass, Material, Slot, Targets, Technique},
    is_seen,
    mesh::{self as drawn, Mesh},
    skin,
    surface::Look,
    texture::upload,
};
use f4_scene::{actor::Actor, mesh};
use glam::{Mat3, Vec3};
use wgpu::{
    Backends, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Device, DeviceDescriptor, DeviceType, Instance,
    InstanceDescriptor, MapMode, PollType, Queue, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureView,
};

use super::{Dressed, OWNED, animations, any_place, races, read};

/// How many pixels a picture has in each direction. A line has a multiple of 256 bytes, as copies need it.
const SIZE: u32 = 256;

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
    let adapter = adapters.iter().find(|adapter| adapter.get_info().device_type == DeviceType::Cpu);
    let adapter = adapter.expect("no llvmpipe");
    let descriptor = DeviceDescriptor {
        required_features: f4_render::NEEDED,
        required_limits: adapter.limits(),
        ..DeviceDescriptor::default()
    };
    wait(adapter.request_device(&descriptor)).unwrap()
}

/// A texture with another color at each place, so that a picture shows which part of the skin is where.
fn map(device: &Device, queue: &Queue) -> TextureView {
    const SIDE: u32 = 64;
    let pixels = (0..SIDE * SIDE).flat_map(|pixel| {
        let (x, y) = (pixel % SIDE, pixel / SIDE);
        [(x * 4) as u8, (y * 4) as u8, 128, 255]
    });
    let texture =
        Texture { width: SIDE, height: SIDE, levels: 1, sides: 1, format: Format::Bgra8, data: pixels.collect() };
    upload(device, queue, &texture, true)
}

/// A texture of one color.
fn plain(device: &Device, queue: &Queue, color: [u8; 4]) -> TextureView {
    let data = [color; 16].concat();
    let texture = Texture { width: 4, height: 4, levels: 1, sides: 1, format: Format::Bgra8, data };
    upload(device, queue, &texture, false)
}

/// A camera in the south of a place, twice as far away as the radius of what is there. With a width of 1, one sees all of
/// that.
fn looking_at(place: Vec3, radius: f32, width: f32) -> View {
    let half = width / 2.0;
    View::new(
        &Transform {
            rotation: Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X),
            translation: place - Vec3::Y * radius * 2.0,
            scale: 1.0,
        },
        &Frustum {
            left: -half,
            right: half,
            top: half,
            bottom: -half,
            near: radius * 0.1,
            far: radius * 10.0,
            orthographic: false,
        },
    )
}

/// The same shape without bones, with its corners at these places and a sphere around them.
fn without_bones(shape: &TriShape, corners: &[Vec3], bound: Sphere) -> TriShape {
    /// 7 times 4 bytes: the place at 0 with 32 bits for each number, texture at 4, normal at 5, tangent at 6.
    const LAYOUT: u64 = 7 | 4 << 8 | 5 << 16 | 6 << 20 | 1 << 44 | 1 << 45 | 1 << 47 | 1 << 48 | 1 << 54;
    let old = shape.geometry.layout;
    let rest = [VertexPart::Texture, VertexPart::Normal, VertexPart::Tangent].map(|part| old.offset(part).unwrap());
    let vertices = shape.vertices.chunks(old.size()).zip(corners).flat_map(|(vertex, corner)| {
        let place = corner.extend(0.0).to_array().map(f32::to_le_bytes);
        let rest = rest.map(|offset| <[u8; 4]>::try_from(&vertex[offset..offset + 4]).unwrap());
        [place.as_flattened(), rest.as_flattened()].concat()
    });
    let mut moved = shape.clone();
    moved.vertices = vertices.collect();
    moved.geometry.layout = VertexLayout { bits: LAYOUT };
    moved.geometry.bound = bound;
    moved
}

/// Draws one thing at a time.
struct Painter<'a> {
    device: Device,
    queue: Queue,
    frame: FrameBuffer,
    pass: GeometryPass<'a>,
    textures: [(Slot, TextureView); 3],
}

impl Painter<'_> {
    /// The colors of a picture of a mesh.
    fn picture(&mut self, view: &View, mesh: &Mesh, more: Technique, pose: drawn::Pose<'_>) -> Vec<[u8; 4]> {
        let look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
        let material = Material {
            technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS | more,
            look: &look,
            textures: &self.textures.each_ref().map(|(slot, texture)| (*slot, texture)),
            tiling: Tiling { u: true, v: true },
            two_sided: false,
        };
        self.frame.set(&self.queue, &Frame::still(view, Fog::default()));
        let object = self.pass.prepare(mesh, &material, [pose; 2]).unwrap();
        let targets = Targets::new(&self.device, SIZE, SIZE);
        let mut commands = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        self.pass.draw(&mut commands, &targets, view, &[object]);

        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(SIZE * SIZE * 4),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE * 4), rows_per_image: None };
        let image = &targets.images[0];
        commands.copy_texture_to_buffer(
            image.as_image_copy(),
            TexelCopyBufferInfo { buffer: &buffer, layout },
            image.size(),
        );
        self.queue.submit([commands.finish()]);
        buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        self.device.poll(PollType::wait_indefinitely()).unwrap();
        buffer.slice(..).get_mapped_range().unwrap().as_chunks().0.to_vec()
    }
}

/// Bones move what is drawn to where `skin::corners` has it, and the sphere of a skin does not hide any of it.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn skins_are_drawn_where_their_corners_are() {
    /// Everybody of this many.
    const STEP: usize = 8;
    /// How much of what is drawn may look otherwise: pixels at edges, which rounding decides. Of thin parts that one sees
    /// from the side, these are most of what there is.
    const MOST_DIFFERENT: f32 = 0.01;
    const EDGES: f32 = 50.0;
    let (device, queue) = processor();
    let package = OWNED.files.read(r"ShadersFX\Shaders011.fxp").unwrap();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut painter = Painter {
        pass: GeometryPass::new(&device, &queue, &groups, &frame).unwrap(),
        frame,
        textures: [
            (Slot::Diffuse, map(&device, &queue)),
            (Slot::Normal, plain(&device, &queue, [255, 128, 128, 255])),
            (Slot::SmoothSpecular, plain(&device, &queue, [255; 4])),
        ],
        device,
        queue,
    };
    let mut random = Random::new(7);
    let (mut skins, mut all) = (0, 0);
    for Dressed { rig, models } in races().iter().step_by(STEP) {
        let mut actor = Actor::new(&Nif::read(&rig.mesh).unwrap(), &rig.skeleton, rig.root).unwrap();
        let animations = animations(&rig.project, &mut random, 1);
        let rest = || rig.skeleton.rest_pose();
        let pose: Pose = animations.first().map_or_else(rest, |one| one.pose(one.duration() * 0.4, &rig.skeleton));
        for file in models.iter().filter_map(|path| read(path).ok()).map(|data| Nif::read(&data).unwrap()) {
            let worn = actor.wear(&file);
            // Near the middle of the world, as numbers far from it are rounded to more than a small part of a pixel.
            let place = any_place(&mut random);
            actor.move_to(Transform { translation: place.translation * 0.02, ..place });
            actor.take(&pose);
            for part in worn {
                let shape = file.blocks[part.block].shape().unwrap();
                let Some(fitted) = mesh::fitted_bones(&file, shape) else { continue };
                let name = &shape.geometry.placed.object.name;
                let bones: Vec<_> = actor.places(&part.hold).collect();
                let corners = skin::corners(shape.geometry.layout, &shape.vertices, &bones).unwrap();
                let spheres = bones.iter().zip(&fitted.bones);
                let spheres =
                    spheres.map(|(bone, fitted)| (*bone, fitted.bound.transformed(&fitted.transform.inverse())));
                let bound = skin::bound(spheres).unwrap();
                // From the side, so that it fills most of the picture.
                let view = looking_at(bound.center, bound.radius, 1.0);
                let nowhere = Transform::IDENTITY;
                let moved = Mesh::new(&painter.device, &without_bones(shape, &corners, bound));
                let expected = painter.picture(&view, &moved, Technique::empty(), (&nowhere).into());
                let skinned = Mesh::new(&painter.device, shape).with_bones(fitted);
                let pose = drawn::Pose { place: &nowhere, bones: &bones };
                for corner in corners.iter().step_by(10) {
                    let narrow = looking_at(*corner, bound.radius, 0.01);
                    assert!(is_seen(&narrow, &skinned, pose), "one does not see {corner} of {name}");
                }
                let beside = bound.center + Vec3::X * bound.radius * 4.0;
                assert!(!is_seen(&looking_at(beside, bound.radius, 1.0), &skinned, pose), "{name} is everywhere");
                let ours = painter.picture(&view, &skinned, Technique::SKINNED, pose);
                let is_drawn = |pixel: &&[u8; 4]| **pixel != [0; 4];
                let count = expected.iter().filter(is_drawn).count();
                let is_near = |(a, b): &(&[u8; 4], &[u8; 4])| a.iter().zip(*b).all(|(a, b)| a.abs_diff(*b) < 24);
                let different = ours.iter().zip(&expected).filter(|pair| !is_near(pair)).count();
                assert!(
                    different as f32 <= (count as f32 * MOST_DIFFERENT).max(EDGES),
                    "{name}: {different} of {count} pixels"
                );
                all += count;
                skins += 1;
            }
        }
    }
    println!("{skins} skins with {all} pixels");
    assert!(skins > 20 && all > 50_000);
}
