//! Still water above a floor, seen from straight above.

use f4_core::maths::Transform;
use f4_formats::{material::Surface, shader::read_shaders};
use f4_render::{
    Features, FrameBuffer,
    geometry_pass::{GeometryPass, Targets},
    light::{Lamp, LightPass, LightTargets, Sun},
    mesh::Mesh,
    surface,
    water_pass::{Look, Material, WaterFlags, WaterPass},
};
use glam::{Mat3, Vec3, Vec4, Vec4Swizzles};
use wgpu::CommandEncoderDescriptor;

use super::{
    NIGHT, SIZE, frame_of, from_small, lights_of, pixels, prepare, processor, shaders, square, texture, view_from,
};

/// The camera looks down. Right in the picture is the x axis, and up is the y axis.
const CAMERA: Vec3 = Vec3::new(700.0, 800.0, 900.0);
/// How far below the camera a thing, the water and the floor are. The edges of the picture are half as far to the side.
const THING: f32 = 50.0;
const WATER: f32 = 100.0;
const FLOOR: f32 = 150.0;
/// What the thing and the floor look like, as they glow.
const GLOW: Vec3 = Vec3::new(0.8, 0.5, 0.6);
const MARK: u8 = 2;

const LOOK: Look = Look {
    shallow: Vec4::new(0.1, 0.5, 0.3, 1.0),
    deep: Vec4::new(0.05, 0.2, 0.4, 0.0),
    far: Vec4::ZERO,
    reflected: [Vec4::new(0.6, 0.7, 0.9, 1.0); 3],
    light_silt: Vec4::ZERO,
    dark_silt: Vec4::ZERO,
    surface: Vec4::new(50.0, 0.8, 1.0, 250.0),
    // It is deep where the floor is 100 below it.
    distances: Vec4::new(1000.0, 0.5, 0.0, 100.0),
    waves: Vec4::new(0.25, 1.0, 2.0, 1.0),
    alpha: Vec4::new(1.0, 0.0, 0.2, 0.9),
    colors: Vec4::new(0.8, 0.1, 0.4, 20.0),
    amplitudes: Vec4::new(1.0, 0.0, 0.0, 0.0),
    scales: Vec3::splat(100.0),
    offsets: [glam::Vec2::ZERO; 3],
};

/// Draws the water. Its waves are the same everywhere, and its surface faces `normal`.
fn draw(normal: Vec3, lamps: Vec<Lamp>) -> [Vec<[u8; 4]>; 2] {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let camera = Mat3::from_cols(Vec3::NEG_Z, Vec3::Y, Vec3::X);
    let view = view_from(&Transform { translation: CAMERA, rotation: camera, ..Transform::IDENTITY });
    frame.set(&queue, &frame_of(view));
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());

    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let mut look = surface::Look::new(Features::SPECULAR, &Surface::read(b"{}").unwrap());
    look.emissive = GLOW;
    let flat = |left: f32, right: f32, [lower, upper]: [f32; 2], depth: f32| {
        let center = Vec3::new(left + right, lower + upper, -2.0 * depth) / 2.0;
        let [to_right, to_top] = [Vec3::X * (right - left), Vec3::Y * (upper - lower)].map(|side| side / 2.0);
        Mesh::new(&device, &square(center, to_right, to_top, Vec3::Z))
    };
    // The floor is in the right half, and the thing in the left quarter of the lower half.
    let meshes = [flat(0.0, 100.0, [-100.0, 100.0], FLOOR), flat(-50.0, -12.5, [-50.0, 0.0], THING)];
    let place = Transform { translation: CAMERA, ..Transform::IDENTITY };
    let solid = meshes.each_ref().map(|mesh| prepare(&device, &queue, &mut pass, mesh, &look, &place));
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let images = LightTargets::new(&device, SIZE as u32, SIZE as u32);
    let lights = lights_of(Sun { image_strength: 1.0, ..NIGHT }, Vec::new());
    pass.draw(&mut commands, &targets, &view, &solid);
    light_pass.draw(&mut commands, &targets, &images, &view, &lights, &[]).unwrap();

    let waves =
        texture(&device, &queue, [((normal + 1.0) * 127.5).round().to_array().map(|part| part as u8); 4], false);
    let material = Material {
        look: &LOOK,
        flags: WaterFlags::DEPTH | WaterFlags::REFLECTIONS | WaterFlags::REFRACTIONS,
        is_in_room: false,
        waves: [&waves; 3],
    };
    let mut pass = WaterPass::new(&device, &groups, &frame, &images.image).unwrap();
    // The surface of water is where its mesh has its origin.
    let mesh = flat(-100.0, 100.0, [-100.0, 100.0], 0.0);
    let place = Transform { translation: CAMERA - Vec3::Z * WATER, ..Transform::IDENTITY };
    let lights = lights_of(NIGHT, lamps);
    let water = [pass.prepare(&mesh, &material, &place, (&view, &lights), &targets).unwrap()];
    pass.draw_below(&mut commands, &images.image, &targets, &water);
    pass.draw_surface(&mut commands, &images.image, &targets.depth, &water);
    pixels(&device, &queue, commands, [&images.image, &targets.images[3]])
}

/// From 0 to 1 between two places.
fn smooth(value: f32, from: f32, to: f32) -> f32 {
    let part = ((value - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// What the camera sees through a pixel, 1 below it.
fn direction([x, y]: [usize; 2]) -> Vec3 {
    let part = |pixel: usize| (pixel as f32 + 0.5) / SIZE as f32 - 0.5;
    Vec3::new(part(x), -part(y), -1.0)
}

/// How much is reflected where one looks at it from `direction`.
fn mirrored(direction: Vec3, normal: Vec3) -> f32 {
    let fresnel = LOOK.colors.z;
    fresnel + (1.0 - fresnel) * (1.0 - (-direction.normalize()).dot(normal)).powi(5)
}

/// What is under the water, as one sees it through it, and how shallow it is.
fn below(direction: Vec3, has_floor: bool) -> (Vec3, f32) {
    let (behind, depth) = if has_floor { (GLOW.powf(2.2), FLOOR - WATER) } else { (Vec3::ZERO, f32::INFINITY) };
    let [along, straight] = [direction.length(), 1.0].map(|way| (1.0 - way * depth / LOOK.distances.w).max(0.0));
    let [shallow_range, deep_range, shallow, deep] = LOOK.alpha.to_array();
    let alpha = shallow + (deep - shallow) * (1.0 - smooth(along, deep_range, shallow_range)).powf(0.33);
    let color = LOOK.deep.xyz().lerp(LOOK.shallow.xyz(), smooth(straight, LOOK.colors.y, LOOK.colors.x));
    (behind.lerp(color, alpha), straight)
}

/// The color of the water, if one sees `bent` through it because of its waves.
fn surface(direction: Vec3, normal: Vec3, has_floor: bool, bent: Option<Vec3>) -> Vec3 {
    let (own, shallowness) = below(direction, has_floor);
    let behind = bent.unwrap_or(own);
    let all = behind.lerp(LOOK.reflected[0].xyz(), mirrored(direction, normal) * LOOK.surface.y);
    all.lerp(behind, smooth(shallowness, LOOK.waves.x, 1.0))
}

fn check(image: &[[u8; 4]], [x, y]: [usize; 2], expected: Vec3) {
    let ours = from_small(image[y * SIZE + x]);
    // The image has 5 bits for blue, and loses what is below them each time that something is drawn.
    let is_close = (ours - expected).abs().cmple(expected / 16.0 + 0.005).all();
    assert!(is_close, "{ours} and {expected} at {x} {y}");
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn still_water_looks_as_computed() {
    let lamp = Lamp {
        position: CAMERA + Vec3::new(10.0, 20.0, 50.0),
        radius: 300.0,
        color: Vec3::new(0.9, 0.7, 0.5),
        strength: 2.0,
        fade: 0.9,
        ..Lamp::default()
    };
    let to_lamp = lamp.position - CAMERA;
    let light = lamp.color.powf(2.2) * lamp.strength * lamp.fade;
    let fading = 1.0 - to_lamp.length_squared() / lamp.radius.powi(2);
    let dark = Lamp { shines_on_water: false, ..lamp };
    for (lamps, count) in [(vec![], 0.0), (vec![lamp], 1.0), (vec![lamp, dark, lamp], 2.0)] {
        let [image, marks] = draw(Vec3::Z, lamps);
        for place in [[48, 16], [60, 60], [34, 40], [8, 16], [30, 4], [24, 48]] {
            let direction = direction(place);
            let between = (to_lamp.normalize() - direction.normalize()).normalize();
            let shine = light * between.z.powf(LOOK.colors.w) * fading * mirrored(direction, Vec3::Z) * count;
            check(&image, place, surface(direction, Vec3::Z, place[0] >= SIZE / 2, None) + shine);
            assert_eq!(marks[place[1] * SIZE + place[0]][3], MARK, "{place:?}");
        }
        for place in [[4, 40], [15, 60]] {
            check(&image, place, GLOW.powf(2.2));
            assert_ne!(marks[place[1] * SIZE + place[0]][3], MARK, "{place:?}");
        }
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn waves_bend_only_what_is_below() {
    /// One sees what is this many pixels to the left: 0.6 * 0.8 / 16 of the picture.
    const SHIFT: usize = 2;
    let normal = Vec3::new(0.6, 0.0, 0.8);
    let [image, _] = draw(normal, Vec::new());
    for x in [32, 33] {
        // There is the floor, but one sees the water next to it.
        let place = [x, 16];
        let (beside, _) = below(direction([x - SHIFT, 16]), false);
        check(&image, place, surface(direction(place), normal, true, Some(beside)));
    }
    for (place, has_floor) in [([36, 16], true), ([20, 48], false), ([16, 48], false), ([17, 48], false)] {
        // The last two are next to the thing, which one does not see in the water as it is above it.
        check(&image, place, surface(direction(place), normal, has_floor, None));
    }
}
