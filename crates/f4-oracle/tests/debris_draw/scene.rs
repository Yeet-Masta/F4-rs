//! Debris beside a wall, from the bullet to the finished picture.

use std::{env, fs};

use f4_core::maths::{Frustum, Transform};
use f4_formats::{
    material::{Surface, Tiling},
    nif::Nif,
    shader::read_shaders,
};
use f4_game::debris::{Bullet, Moment};
use f4_gameplay::debris::Instances;
use f4_oracle::{data, game::game};
use f4_physics::{Ray, Sought};
use f4_platform::files::Files;
use f4_render::{
    Features, Frame, FrameBuffer, View,
    debris::{Pieces, parts},
    finish_pass::{Finish, FinishPass},
    frame::{Fog, HairShine},
    geometry_pass::{GeometryPass, Material, Object, Slot, Targets, Technique},
    light::{Ambient, LightPass, LightTargets, Lights, Sun},
    mesh::{Mesh, Pose},
    surface::Look,
    texture::{color_table, upload},
};
use glam::{Mat3, Mat4, Vec2, Vec3};
use wgpu::{
    BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Device, Extent3d, MapMode, PollType, Queue,
    TexelCopyBufferInfo, TexelCopyBufferLayout, Texture, TextureView,
};

use crate::{
    forms::Both,
    hits::{CONCRETE, block, debris, of_bullets},
    pictures::{processor, shaders, triangles},
    world,
};

/// Lines have as many bytes as can be copied.
const SIZE: [u32; 2] = [1280, 704];
/// Where the wall begins, and how high it is.
const WALL: f32 = 100.0;
const HEIGHT: f32 = 260.0;

/// A camera that looks from one point to another.
fn look_at(from: Vec3, to: Vec3) -> View {
    let forward = (to - from).normalize();
    let right = forward.cross(Vec3::Z).normalize();
    let up = right.cross(forward);
    let wide = 0.5 * SIZE[0] as f32 / SIZE[1] as f32;
    let frustum =
        Frustum { left: -wide, right: wide, top: 0.5, bottom: -0.5, near: 5.0, far: 5000.0, orthographic: false };
    let place = Transform { rotation: Mat3::from_cols(forward, up, right), translation: from, scale: 1.0 };
    View::new(&place, &frustum)
}

/// The pixels of an image with four bytes for each.
fn pixels(device: &Device, queue: &Queue, image: &Texture) -> Vec<[u8; 4]> {
    let Extent3d { width, height, .. } = image.size();
    let usage = BufferUsages::MAP_READ | BufferUsages::COPY_DST;
    let size = u64::from(width * height * 4);
    let buffer = device.create_buffer(&BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None };
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    commands.copy_texture_to_buffer(
        image.as_image_copy(),
        TexelCopyBufferInfo { buffer: &buffer, layout },
        image.size(),
    );
    queue.submit([commands.finish()]);
    buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
    device.poll(PollType::wait_indefinitely()).unwrap();
    buffer.slice(..).get_mapped_range().unwrap().as_chunks().0.to_vec()
}

/// The owner's files, as far as they are there.
fn files() -> Files {
    let mut files = Files::new(data::folder());
    for number in 1..=9 {
        files.add_archive(&format!("Fallout4 - Textures{number}.ba2")).unwrap();
    }
    files.add_archive("Fallout4 - Nvflex.ba2").unwrap();
    files
}

/// What it takes to draw something.
struct Studio<'a> {
    device: Device,
    queue: Queue,
    files: Files,
    frame: FrameBuffer,
    solid: GeometryPass<'a>,
    light: LightPass<'a>,
    finish: FinishPass<'a>,
}

impl Studio<'_> {
    /// A texture of the owner, or what is there instead.
    fn texture(&self, slot: Slot, name: &str) -> TextureView {
        let path =
            if name.to_ascii_lowercase().starts_with("textures") { name.into() } else { format!("Textures\\{name}") };
        let texture = self.files.read_texture(&path).unwrap_or_else(|_| {
            println!("without {path:?}");
            slot.substitute()
        });
        upload(&self.device, &self.queue, &texture, slot.has_colors())
    }

    /// All pieces of some models.
    fn pieces(&mut self, all: &[Instances<'_>]) -> Vec<Pieces> {
        let mut pieces = Vec::new();
        for Instances { model, places } in all {
            let model = Nif::read(&self.files.read(&format!("Meshes\\{model}")).unwrap()).unwrap();
            for part in parts(&model) {
                let paint = part.paint(None);
                let textures = paint.textures.each_ref().map(|(slot, name)| (*slot, self.texture(*slot, name)));
                let textures = textures.each_ref().map(|(slot, texture)| (*slot, texture));
                let material = Material {
                    technique: paint.technique,
                    look: &paint.look,
                    textures: &textures,
                    tiling: paint.tiling,
                    two_sided: paint.two_sided,
                };
                let mesh = Mesh::new(&self.device, part.shape);
                let mut of_part = Pieces::new(&mut self.solid, &mesh, &material, &part.place).unwrap();
                of_part.place(&mut self.solid, &self.queue, places).unwrap();
                pieces.push(of_part);
            }
        }
        pieces
    }

    /// The wall and the floor before it, both of concrete.
    fn room(&mut self) -> [Mesh; 2] {
        let square = |corner: Vec3, [right, up]: [Vec3; 2]| {
            let size = |way: Vec3| way.length() / 128.0;
            let at = |x: f32, y: f32| (corner + right * x + up * y, Vec2::new(x * size(right), -y * size(up)));
            triangles(&[[at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0)], [at(0.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)]])
        };
        let wall = square(Vec3::new(WALL, 1000.0, 0.0), [Vec3::Y * -2000.0, Vec3::Z * HEIGHT]);
        let floor = square(Vec3::new(-1000.0, 1000.0, 0.0), [Vec3::Y * -2000.0, Vec3::X * 2000.0]);
        [wall, floor].map(|shape| Mesh::new(&self.device, &shape))
    }

    /// The finished picture of things from a point to another.
    fn picture(&mut self, view: &View, objects: &[Object<'_>]) -> Vec<[u8; 4]> {
        const FINISH: Finish = Finish {
            exposure: [1.0, 1.0],
            average: 0.2,
            adapt_speed: 3.0,
            toe: 0.02,
            bloom_threshold: 0.9,
            bloom_scale: 0.1,
            saturation: 1.0,
            brightness: 1.0,
            contrast: 1.0,
            tint: [0.0; 4],
        };
        let frame = Frame {
            view: *view,
            steady_projection: view.projection,
            previous_view: *view,
            first_person_inverse: Mat4::IDENTITY,
            hair: HairShine::default(),
            wetness: 0.0,
            rain: 0.0,
            fog: Fog::default(),
        };
        self.frame.set(&self.queue, &frame);
        let sun = Sun {
            direction: Vec3::new(0.6, 0.5, -0.6).normalize(),
            color: Vec3::new(1.0, 0.95, 0.85),
            effect_color: Vec3::ZERO,
            strength: 2.0,
            image_strength: 1.0,
            glare: 0.0,
            fog_power: 1.0,
            has_shadows: false,
        };
        let ambient = Ambient { sides: [[Vec3::splat(0.45); 2]; 3] };
        let lights = Lights { sun, ambient, lamps: Vec::new(), masks: Vec::new() };
        let [width, height] = SIZE;
        let targets = Targets::new(&self.device, width, height);
        let lit = LightTargets::new(&self.device, width, height);
        let colors = color_table(&self.device, &self.queue, None);
        let mut commands = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        self.solid.draw(&mut commands, &targets, view, objects);
        self.light.draw(&mut commands, &targets, &lit, view, &lights, &[]).unwrap();
        self.finish.forget();
        let finished = self.finish.draw(&mut commands, &lit.image, (&FINISH, 1.0 / 60.0), &colors).unwrap();
        self.queue.submit([commands.finish()]);
        pixels(&self.device, &self.queue, &finished)
    }
}

/// Bullets hit a wall, and what flies off it is seen before it: first in the air, then on the floor.
///
/// With `F4_PICTURE`, the pictures are written into that folder. They show the owner's textures, so they must stay private.
#[test]
#[ignore = "needs the game and its files"]
fn debris_is_seen_beside_a_wall() {
    let (impacts, mut debris, mut world) = {
        let mut game = game();
        let both = Both::get(&mut game);
        (of_bullets(both), debris(both, "picture"), world::empty())
    };
    let both = Both::get(&mut game());
    block(&mut world, [Vec3::new(WALL, -1000.0, 0.0), Vec3::new(WALL + 20.0, 1000.0, HEIGHT)], CONCRETE);
    block(&mut world, [Vec3::new(-9e3, -9e3, -20.0), Vec3::new(9e3, 9e3, 0.0)], CONCRETE);

    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut studio = Studio {
        solid: GeometryPass::new(&device, &queue, &groups, &frame).unwrap(),
        light: LightPass::new(&device, &groups, &frame).unwrap(),
        finish: FinishPass::new(&device, &groups, &frame).unwrap(),
        files: files(),
        frame,
        device,
        queue,
    };
    let view = look_at(Vec3::new(-60.0, -110.0, 90.0), Vec3::new(75.0, 10.0, 40.0));
    let look = Look { smoothness: 0.3, ..Look::new(Features::empty(), &Surface::read(b"{}").unwrap()) };
    let of_wall = [
        (Slot::Diffuse, r"Interiors\Industrial\concretewall01_d.dds"),
        (Slot::Normal, r"Interiors\Industrial\concretewall01_n.dds"),
        (Slot::SmoothSpecular, r"Interiors\Industrial\ConcreteWall01_s.dds"),
    ]
    .map(|(slot, name)| (slot, studio.texture(slot, name)));
    let of_wall = of_wall.each_ref().map(|(slot, texture)| (*slot, texture));
    let technique = Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS;
    let tiling = Tiling { u: true, v: true };
    let concrete = Material { technique, look: &look, textures: &of_wall, tiling, two_sided: true };
    let room = studio.room();

    let empty = {
        let place = Transform::IDENTITY;
        let objects =
            room.each_ref().map(|mesh| studio.solid.prepare(mesh, &concrete, [Pose::from(&place); 2]).unwrap());
        studio.picture(&view, &objects)
    };
    for (name, shots, frames) in [("flying", 3, 10), ("lying", 2, 400)] {
        for shot in 0..shots {
            let (from, way) = (Vec3::new(0.0, 0.0, 90.0), Vec3::new(1.0, shot as f32 * 0.1 - 0.1, 0.0).normalize());
            let hit = world.ray(&Ray { from, to: from + way * 300.0, sought: Sought::default() }).unwrap();
            let bullet = Bullet { impacts, force: 12.0, mark: 10.0, way, thing: "", material: None };
            debris.hit(&bullet, &hit, (&world, &both.ours));
        }
        for _ in 0..frames {
            debris.go_on(Moment { seconds: 1.0 / 60.0, time_scale: 1.0, player: Vec3::ZERO }, &world);
        }
        let pieces = studio.pieces(&debris.instances());
        let place = Transform::IDENTITY;
        let walls = room.each_ref().map(|mesh| studio.solid.prepare(mesh, &concrete, [Pose::from(&place); 2]).unwrap());
        let objects: Vec<_> = walls.into_iter().chain(pieces.iter().flat_map(Pieces::objects)).collect();
        let picture = studio.picture(&view, &objects);
        let changed = picture.iter().zip(&empty).filter(|(with, without)| with != without).count();
        println!("{name}: {} calls, {changed} pixels", objects.len() - 2);
        assert!(changed > 500, "{name}");
        if let Some(folder) = env::var_os("F4_PICTURE") {
            let [width, height] = SIZE;
            let colors: Vec<_> = picture.iter().flat_map(|[red, green, blue, _]| [*red, *green, *blue]).collect();
            let file = [format!("P6\n{width} {height}\n255\n").as_bytes(), &colors].concat();
            fs::write(std::path::Path::new(&folder).join(format!("{name}.ppm")), file).unwrap();
        }
    }
}
