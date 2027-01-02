//! Things that are just before others, far away.

use std::f32::consts::{FRAC_PI_4, TAU};

use glam::DVec3;
use wgpu::{TexelCopyTextureInfo, TextureAspect};

use super::*;

/// The limits of the game's camera.
const NEAR: f32 = 15.0;
const FAR: f32 = 353_840.0;
/// Half the side of what is in front, and of what is behind it.
const SIGN: f32 = 20.0;
const WALL: f32 = 300.0;
/// Where the no smoking sign of a Red Rocket station is.
const PLACE: Vec3 = Vec3::new(-70_026.0, 80_255.0, 7_489.0);

/// A camera that sees the sign in the middle of the picture from a direction, twice as large as the sign.
fn camera(toward_sign: Vec3, distance: f32) -> View {
    let right = toward_sign.cross(Vec3::Z).normalize();
    let rotation = Mat3::from_cols(toward_sign, right.cross(toward_sign), right);
    let half = SIGN * 2.0 / distance;
    let frustum =
        Frustum { left: -half, right: half, top: half, bottom: -half, near: NEAR, far: FAR, orthographic: false };
    View::new(&Transform { rotation, translation: PLACE - toward_sign * distance, scale: 1.0 }, &frustum)
}

/// Directions to look at a wall that faces to where x is less, from the front and from up to 75 degrees beside that.
fn directions() -> impl Iterator<Item = Vec3> {
    [0.0_f32, 20.0, 45.0, 60.0, 75.0].into_iter().flat_map(|aside| {
        (0..8).map(move |step| {
            let around = Vec2::from_angle(step as f32 / 8.0 * TAU + 0.1) * aside.to_radians().sin();
            Vec3::new(aside.to_radians().cos(), around.x, around.y)
        })
    })
}

const SIGN_COLOR: [u8; 3] = COLORS[0];

/// How many pixels of the sign there are, and how many of them show the wall, at a distance.
struct Count {
    seen: usize,
    lost: usize,
}

/// A sign at a wall, both turned by 45 degrees.
#[derive(Clone)]
struct Scene {
    /// How far away the camera is.
    distance: f32,
    /// How far the sign is before the wall.
    before: f32,
    /// How the sign looks.
    look: Look,
    /// Whether the sign has another place in the world than the wall. Places there have steps of 0.008.
    has_own_place: bool,
}

impl Default for Scene {
    fn default() -> Self {
        Self { distance: 1000.0, before: 0.0, look: plain(Features::empty()), has_own_place: false }
    }
}

impl Scene {
    /// Draws the sign without the wall and with it from all directions. Gives what `read` finds in the images for each.
    fn draw<T>(&self, read: impl Fn(&Device, &Queue, CommandEncoder, &Targets) -> T) -> Vec<(View, [T; 2])> {
        let (device, queue) = processor();
        let package = shaders();
        let groups = read_shaders(&package).unwrap();
        let frame = FrameBuffer::new(&device);
        let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
        let place = Transform { rotation: Mat3::from_rotation_z(FRAC_PI_4), translation: PLACE, scale: 1.0 };
        let own_place = Transform {
            rotation: place.rotation * Mat3::from_rotation_x(0.7),
            translation: place.point(Vec3::new(0.0, 7.3, -4.1)),
            scale: 1.0,
        };
        let wall = square(Vec3::ZERO, Vec3::NEG_Y * WALL, Vec3::Z * WALL, Vec3::NEG_X);
        // Its sides are not parallel to those of the wall.
        let right = Vec3::new(0.0, -0.9, 0.3) * SIGN;
        let sign = square(Vec3::NEG_X * self.before, right, Vec3::NEG_X.cross(right), Vec3::NEG_X);
        let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
        let gloss = texture(&device, &queue, [[255; 3]; 4], false);
        let mut prepare = |mesh, look, color, place: &Transform| {
            let color = texture(&device, &queue, [color; 4], true);
            let textures = [(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)];
            let material = Material {
                technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS,
                look,
                textures: &textures,
                tiling: Tiling { u: false, v: false },
                two_sided: false,
            };
            pass.prepare(mesh, &material, [place.into(); 2]).unwrap()
        };
        let [wall, sign] = [wall, sign].map(|shape| Mesh::new(&device, &shape));
        let of_wall = plain(Features::empty());
        let wall = prepare(&wall, &of_wall, OTHER_COLOR, &place);
        let sign = prepare(&sign, &self.look, SIGN_COLOR, if self.has_own_place { &own_place } else { &place });
        let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
        let views = directions().map(|direction| camera(place.rotation * direction, self.distance));
        let pictures = views.map(|view| {
            frame.set(&queue, &frame_of(view));
            // What is drawn last wins where both are as far away.
            let drawn = [vec![&sign], vec![&sign, &wall]].map(|objects| {
                let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
                pass.draw(&mut commands, &targets, &view, objects);
                read(&device, &queue, commands, &targets)
            });
            (view, drawn)
        });
        pictures.collect()
    }

    /// Counts pixels of the sign from all directions.
    fn count(&self) -> Count {
        let is_sign = |pixel: &[u8; 4]| pixel[..3] == SIGN_COLOR;
        let pictures = self.draw(|device, queue, commands, targets| {
            let [colors] = pixels(device, queue, commands, [&targets.images[0]]);
            colors
        });
        let mut count = Count { seen: 0, lost: 0 };
        for (_, [alone, with_wall]) in &pictures {
            for (_, shown) in alone.iter().zip(with_wall).filter(|(alone, _)| is_sign(alone)) {
                count.seen += 1;
                count.lost += usize::from(!is_sign(shown));
            }
        }
        count
    }

    /// The depth of each pixel of the wall, and how far away it is, computed without the picture.
    fn depths(&self) -> Vec<(f32, f32)> {
        let pictures = self.draw(depths);
        let facing = Mat3::from_rotation_z(FRAC_PI_4) * Vec3::NEG_X;
        let of_pictures = pictures.iter().flat_map(|(view, [_, with_wall])| {
            let normal = view.view.transform_vector3(facing).as_dvec3();
            let middle = view.view.transform_vector3(PLACE - view.position).as_dvec3();
            let scale = [view.projection.x_axis.x, view.projection.y_axis.y].map(f64::from);
            with_wall.iter().enumerate().map(move |(index, &depth)| {
                let [x, y] =
                    [index % SIZE, SIZE - 1 - index / SIZE].map(|place| (place as f64 + 0.5) / SIZE as f64 * 2.0 - 1.0);
                let way = DVec3::new(x / scale[0], y / scale[1], 1.0);
                (depth, (middle.dot(normal) / way.dot(normal)) as f32)
            })
        });
        of_pictures.collect()
    }
}

/// The depths of a picture, once the commands are done.
fn depths(device: &Device, queue: &Queue, mut commands: CommandEncoder, targets: &Targets) -> Vec<f32> {
    let buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size: (SIZE * SIZE * 4) as u64,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE as u32 * 4), rows_per_image: None };
    let from = TexelCopyTextureInfo { aspect: TextureAspect::DepthOnly, ..targets.depth.as_image_copy() };
    commands.copy_texture_to_buffer(from, TexelCopyBufferInfo { buffer: &buffer, layout }, targets.depth.size());
    queue.submit([commands.finish()]);
    buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
    device.poll(PollType::wait_indefinitely()).unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    bytes.as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes)).collect()
}

/// A look that has nothing special but these features.
fn plain(features: Features) -> Look {
    Look { features, ..Look::new(Features::empty(), &Surface::read(b"{}").unwrap()) }
}

#[test]
#[ignore = "needs the game's files"]
fn signs_are_before_their_walls() {
    /// How far the sign of the station hangs before its wall.
    const BEFORE: f32 = 0.01;
    for distance in [500.0, 1300.0, 2100.0, 3500.0, 6000.0, 10_000.0] {
        let Count { seen, lost } = Scene { distance, before: BEFORE, ..Scene::default() }.count();
        assert!(seen > 20_000, "only {seen} pixels at {distance}");
        assert_eq!(lost, 0, "of {seen} at {distance}");
    }
}

#[test]
#[ignore = "needs the game's files"]
fn decals_are_before_their_walls() {
    let decal = Scene { look: plain(Features::DECAL), ..Scene::default() };
    for has_own_place in [false, true] {
        for distance in [30.0, 100.0, 1000.0, 10_000.0, 20_000.0] {
            let Count { seen, lost } = Scene { distance, has_own_place, ..decal.clone() }.count();
            assert_eq!(lost, 0, "of {seen} at {distance}, own place: {has_own_place}");
        }
    }
    // The original brings them 1.2 units closer at 10,000.
    let Count { lost, .. } = Scene { distance: 10_000.0, before: -0.5, ..decal.clone() }.count();
    assert_eq!(lost, 0, "just inside of the wall");
    // What is really behind a wall is hidden.
    let Count { seen, lost } = Scene { distance: 1000.0, before: -2.0, ..decal }.count();
    assert_eq!(lost, seen, "behind the wall");
}

/// The distances that shaders compute from depths: ours, and those of the game, which get the depths of the game.
#[test]
#[ignore = "needs the game's files"]
fn depths_say_how_far_away_things_are() {
    for distance in [1000.0, 2000.0, 10_000.0, 100_000.0] {
        let depths = Scene { distance, before: -1.0, ..Scene::default() }.depths();
        assert_eq!(depths.len(), 40 * SIZE * SIZE);
        for (depth, expected) in depths {
            let is_close = |ours: f32, part: f32| (ours - expected).abs() <= expected * part;
            let ours = NEAR * FAR / (NEAR + depth / 0.99 * (FAR - NEAR));
            assert!(is_close(ours, 1e-6), "{ours} is not {expected}");
            let of_game = NEAR * FAR / (FAR - (1.0 - depth - 0.01) / 0.99 * (FAR - NEAR));
            // The game's depths have steps of 1 / 2^24, and so many of them are lost in this.
            let steps = 2.0 / (1 << 24) as f32;
            assert!(is_close(of_game, 1e-6 + steps * expected / NEAR), "{of_game} is not {expected}");
        }
    }
}
