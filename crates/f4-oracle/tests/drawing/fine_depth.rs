//! Things that are just before others, far away.

use std::f32::consts::{FRAC_PI_4, TAU};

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

/// How many pixels of the sign there are, and how many of them show the wall, at a distance.
struct Count {
    seen: usize,
    lost: usize,
}

/// Draws a sign so far before a wall, both turned by 45 degrees, from all directions.
fn count(distance: f32, before: f32, sign_look: &Look) -> Count {
    const SIGN_COLOR: [u8; 3] = COLORS[0];
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let place = Transform { rotation: Mat3::from_rotation_z(FRAC_PI_4), translation: PLACE, scale: 1.0 };
    let wall = square(Vec3::ZERO, Vec3::NEG_Y * WALL, Vec3::Z * WALL, Vec3::NEG_X);
    // Its corners are not where those of the wall are, also seen from the middle.
    let right = Vec3::new(0.0, -0.9, 0.3) * SIGN;
    let sign = square(Vec3::NEG_X * before, right, Vec3::NEG_X.cross(right), Vec3::NEG_X);
    let [wall, sign] = [wall, sign].map(|shape| Mesh::new(&device, &shape));
    let of_wall = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let colors = [OTHER_COLOR, SIGN_COLOR].map(|color| texture(&device, &queue, [color; 4], true));
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let gloss = texture(&device, &queue, [[255; 3]; 4], false);
    let [wall, sign] = [(&wall, &of_wall, &colors[0]), (&sign, sign_look, &colors[1])].map(|(mesh, look, color)| {
        let textures = [(Slot::Diffuse, color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)];
        let material = Material {
            technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS,
            look,
            textures: &textures,
            tiling: Tiling { u: false, v: false },
            two_sided: false,
        };
        pass.prepare(mesh, &material, [(&place).into(); 2]).unwrap()
    });
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let mut count = Count { seen: 0, lost: 0 };
    for direction in directions() {
        let view = camera(place.rotation * direction, distance);
        frame.set(&queue, &frame_of(view));
        let mut draw = |objects: &[&Object<'_>]| {
            let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
            pass.draw(&mut commands, &targets, &view, objects.iter().copied());
            let [color] = pixels(&device, &queue, commands, [&targets.images[0]]);
            color
        };
        let is_sign = |pixel: &[u8; 4]| pixel[..3] == SIGN_COLOR;
        let alone = draw(&[&sign]);
        // What is drawn last wins where both are as far away.
        let before_wall = draw(&[&sign, &wall]);
        let of_sign = alone.iter().zip(&before_wall).filter(|(alone, _)| is_sign(alone));
        for (_, shown) in of_sign {
            count.seen += 1;
            count.lost += usize::from(!is_sign(shown));
        }
    }
    count
}

#[test]
#[ignore = "needs the game's files"]
fn signs_are_before_their_walls() {
    /// How far the sign of the station hangs before its wall.
    const BEFORE: f32 = 0.01;
    let look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    for distance in [500.0, 1300.0, 2100.0, 3500.0, 6000.0, 10_000.0] {
        let Count { seen, lost } = count(distance, BEFORE, &look);
        println!("{distance}: {lost} of {seen}");
    }
}
