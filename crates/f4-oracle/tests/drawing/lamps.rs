//! Lamps with other shapes than a ball, with pictures in front of them, and what else they do.

use std::{collections::HashMap, fs, time::SystemTime};

use f4_core::maths::Transform;
use f4_formats::{material::Surface, plugin, shader::read_shaders};
use f4_forms::{
    Forms,
    load_order::{Found, LoadOrder},
    placed::PlacedObject,
};
use f4_oracle::data;
use f4_render::{
    Features, FrameBuffer,
    geometry_pass::{GeometryPass, Targets},
    light::{Ambient, Lamp, LampFeatures, LampShape, LightPass, LightTargets, Lights, Sun},
    mesh::Mesh,
    surface::Look,
};
use glam::{Mat3, Quat, Vec2, Vec3};
use wgpu::CommandEncoderDescriptor;

use super::{SIZE, frame_of, from_small, pixels, prepare, processor, shaders, square, texture, view_from};

/// The colors of the picture in front of lamps, from its upper left corner on.
const PICTURE: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];

/// How much of a lamp's light goes to a place, without what is in front of it, and how far inside of its shape this is.
pub(super) fn part(lamp: &Lamp, place: Vec3) -> (f32, f32) {
    let from_lamp = lamp.rotation.transpose() * (place - lamp.position);
    let [gone, more, power] = lamp.falloff;
    let distance = (from_lamp.length() / lamp.radius).min(1.0);
    let left = (1.0 - gone - more * distance.powf(power)).clamp(0.0, 1.0).powf(2.2);
    match lamp.shape {
        LampShape::Ball => (left, f32::MAX),
        LampShape::HalfBall => (left, from_lamp.x),
        LampShape::Box { middle, half_size, rotation } => {
            let from_middle = rotation.transpose() * (place - middle);
            (left, (half_size * lamp.scale - from_middle.abs()).min_element())
        }
        LampShape::Cone { angle, power } => {
            let half = angle / 2.0;
            // With shadows it is the way from the middle of what the lamp sees, else the angle.
            let away = if lamp.shadow.is_some() {
                from_lamp.y.hypot(from_lamp.z) / from_lamp.x / half.tan()
            } else {
                (1.0 - from_lamp.normalize().x) / (1.0 - half.cos())
            };
            let fade = if lamp.shadow.is_some() { 1.0 - away.powf(power) } else { (1.0 - away).max(0.0).powf(power) };
            (left * fade.max(0.0), (lamp.radius * lamp.scale - from_lamp.x).min(from_lamp.x))
        }
    }
}

/// Where the picture in front of a lamp has the color for a place, from its upper left corner on.
fn place_in_picture(lamp: &Lamp, place: Vec3) -> Vec2 {
    let Vec3 { x: forward, y: up, z: right } = lamp.rotation.transpose() * (place - lamp.position);
    let to_picture = |place: Vec2| (place + 1.0) / 2.0;
    if let LampShape::Cone { angle, .. } = lamp.shape {
        return to_picture(Vec2::new(right, -up) / forward / (angle / 2.0).tan());
    }
    // One half of it is for what is before the lamp and the other for what is behind it, each as in a round mirror. The
    // shader only takes the other half from one unit behind the lamp on.
    let direction = Vec3::new(right, -up, forward).normalize();
    let side = if forward < -1.0 { -1.0 } else { 1.0 };
    let ball = to_picture(direction.truncate() / (direction.z + side));
    Vec2::new(ball.x, if side < 0.0 { 1.0 - ball.y / 2.0 } else { ball.y / 2.0 })
}

/// The color of the picture at a place, mixed from the nearest pixels. It has four in each direction.
fn color_in_picture(place: Vec2) -> Vec3 {
    let pixel = |x: f32, y: f32| {
        let [x, y] = [x, y].map(|place| place.clamp(0.0, 3.0) as usize / 2);
        Vec3::from(PICTURE[y * 2 + x].map(f32::from)) / 255.0
    };
    let place = place * 4.0 - 0.5;
    let (Vec2 { x, y }, part) = (place.floor(), place - place.floor());
    let row = |y| pixel(x, y).lerp(pixel(x + 1.0, y), part.x);
    row(y).lerp(row(y + 1.0), part.y)
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn lamps_light_what_is_in_their_shape() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let night =
        Sun { direction: Vec3::X, color: Vec3::ZERO, strength: 0.0, image_strength: 0.0, glare: 0.0, fog_power: 1.0 };
    let picture = texture(&device, &queue, PICTURE, false);

    let camera = Transform {
        rotation: Mat3::from_quat(Quat::from_xyzw(0.7, 0.3, -0.2, 0.4).normalize()),
        translation: Vec3::new(500.0, -800.0, 300.0),
        scale: 1.0,
    };
    let [forward, up, right] = [camera.rotation.x_axis, camera.rotation.y_axis, camera.rotation.z_axis];
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));
    let place = Transform { translation: camera.translation + forward * 100.0, ..Transform::IDENTITY };
    let mesh = Mesh::new(&device, &square(Vec3::ZERO, right * 60.0, up * 60.0, -forward));
    // Rough things are darker, unless the lamp ignores that.
    let [smooth, rough] = [1.0, 0.5].map(|smoothness| {
        let look = Look { smoothness, ..Look::new(Features::SPECULAR, &Surface::read(b"{}").unwrap()) };
        prepare(&device, &queue, &mut pass, &mesh, &look, &place)
    });

    let turned = |angle: f32, axis: Vec3| Mat3::from_axis_angle(axis, angle) * camera.rotation;
    // Before the wall, and obliquely to it.
    let whole = Lamp {
        position: place.translation - forward * 20.0 + right * 5.0 - up * 3.0,
        rotation: turned(0.5, (up + right * 0.5).normalize()),
        radius: 60.0,
        strength: 2.0,
        falloff: [0.0, 1.0, 2.0],
        ..Lamp::default()
    };
    let middle = place.translation + right * 10.0;
    let shaped = |shape| Lamp { shape, ..whole };
    let cone = |angle: f32, power| shaped(LampShape::Cone { angle: angle.to_radians(), power });
    let sideways = Lamp { rotation: turned(1.4, up), ..whole };
    let backwards = Lamp { rotation: turned(2.8, up), ..whole };
    let endless = [0.0, 0.0, 1.0];
    let lamps = [
        whole,
        Lamp { shape: LampShape::HalfBall, ..sideways },
        shaped(LampShape::Box { middle, half_size: Vec3::new(30.0, 20.0, 8.0), rotation: turned(0.3, forward) }),
        // The camera is inside, and the box is smaller than its thing.
        Lamp {
            scale: 0.5,
            ..shaped(LampShape::Box { middle, half_size: Vec3::new(300.0, 20.0, 30.0), rotation: camera.rotation })
        },
        cone(80.0, 1.0),
        cone(120.0, 3.0),
        // Their light is as strong at their end as anywhere, so that is where the wall is dark from.
        Lamp { radius: 25.0, falloff: endless, ..cone(130.0, 1.0) },
        Lamp { radius: 50.0, scale: 0.5, falloff: endless, ..cone(130.0, 1.0) },
        Lamp { mask: Some(0), ..whole },
        Lamp { mask: Some(0), ..backwards },
        Lamp { mask: Some(0), ..cone(100.0, 1.0) },
        Lamp { features: LampFeatures::ONLY_DISTANCE, ..whole },
        Lamp { features: LampFeatures::SHINE, ..whole },
        Lamp { features: LampFeatures::SHINE | LampFeatures::IGNORE_ROUGHNESS, ..whole },
        Lamp { features: LampFeatures::NO_RIM, ..whole },
    ];
    // The marks of one lamp must not change the next.
    let dark = Lamp { strength: 0.0, radius: 300.0, ..whole };
    for lamp in lamps {
        let object = if lamp.features.contains(LampFeatures::IGNORE_ROUGHNESS) { &rough } else { &smooth };
        let masks = vec![picture.clone()];
        let lights = Lights { sun: night, ambient: Ambient::default(), lamps: vec![dark, lamp], masks };
        let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
        let lit = LightTargets::new(&device, SIZE as u32, SIZE as u32);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, std::slice::from_ref(object));
        light_pass.draw(&mut commands, &targets, &lit, &view, &lights, &[]).unwrap();
        let [light, reflection] = pixels(&device, &queue, commands, [&lit.light, &lit.reflection]);
        let mut counts = [0; 2];
        for (number, &pixel) in light.iter().enumerate() {
            let [x, y] = [number % SIZE, number / SIZE]
                .map(|place| (place as f32 + 0.5 - SIZE as f32 / 2.0) * 100.0 / SIZE as f32);
            let at = place.translation + right * x - up * y;
            let (part, inside) = part(&lamp, at);
            if inside.abs() < 0.05 {
                continue;
            }
            let color = lamp.mask.map_or(Vec3::ONE, |_| color_in_picture(place_in_picture(&lamp, at)));
            let facing = (lamp.position - at).normalize().dot(-forward);
            let facing = if lamp.features.contains(LampFeatures::ONLY_DISTANCE) { 1.0 } else { facing };
            let expected = if inside > 0.0 { color * part * facing * lamp.strength / 3.0 } else { Vec3::ZERO };
            let ours = from_small(pixel);
            assert!(
                (ours - expected).abs().max_element() < 0.01 + expected.max_element() / 32.0,
                "{ours} and {expected} at {x}, {y} with {lamp:?}"
            );
            counts[usize::from(expected.max_element() > 0.05)] += 1;
        }
        let shines = reflection.iter().any(|&pixel| from_small(pixel).max_element() > 0.05);
        assert_eq!(shines, lamp.features.contains(LampFeatures::SHINE), "{lamp:?}");
        assert!(counts.into_iter().all(|count| count > SIZE * SIZE / 20), "{counts:?} with {lamp:?}");
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn every_lamp_has_its_shader() {
    let mut contents = HashMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written: SystemTime::UNIX_EPOCH, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    for plugin in order.plugins() {
        forms.load(plugin, &contents[&plugin.name], None).unwrap();
    }

    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let masks = vec![texture(&device, &queue, PICTURE, false)];
    let night =
        Sun { direction: Vec3::X, color: Vec3::ZERO, strength: 0.0, image_strength: 0.0, glare: 0.0, fog_power: 1.0 };
    let mut kinds = HashMap::new();
    let mut with_shadows = 0;
    for form in &forms.lights {
        let thing = PlacedObject::default();
        let Some(lamp) = f4_scene::light::lamp(&form.data, &thing, 0, &Transform::IDENTITY, None) else { continue };
        let lamp = Lamp { mask: form.data.gobo.as_ref().map(|_| 0), ..lamp };
        with_shadows += usize::from(lamp.shadow.is_some());
        let shape = std::mem::discriminant(&lamp.shape);
        kinds.insert((shape, lamp.features.bits(), lamp.mask.is_some(), lamp.shadow.is_some()), lamp);
    }
    let count = kinds.len();
    let lights = Lights { sun: night, ambient: Ambient::default(), lamps: kinds.into_values().collect(), masks };
    let targets = Targets::new(&device, 1, 1);
    let lit = LightTargets::new(&device, 1, 1);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    light_pass.draw(&mut commands, &targets, &lit, &view_from(&Transform::IDENTITY), &lights, &[]).unwrap();
    assert!(count >= 25 && with_shadows >= 209);
}
