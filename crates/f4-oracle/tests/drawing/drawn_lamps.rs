//! Which lamps light what in a picture, and sharper shadows of the sun.

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::{Blend, Effect, Surface, Tiling},
    shader::read_shaders,
};
use f4_render::{
    Features, FrameBuffer, draw_layers,
    effect_pass::{self, EffectPass},
    forward_pass::{self, ForwardPass},
    geometry_pass::{GeometryPass, Slot, Targets},
    light::{
        Ambient, Lamp, LampShape, LightPass, LightTargets, Lights, Sun,
        reach::{MOST_ON_CLEAR, MOST_ON_EFFECTS, lamps_on},
    },
    mesh::{Mesh, Pose},
    shadow_pass::Shadow,
    surface::Look,
    texture::upload,
};
use glam::Vec3;
use wgpu::CommandEncoderDescriptor;

use super::{
    NIGHT, SIZE, frame_of, from_small, lights_of, over, pixels, processor, shaders,
    shadows::{Kind, Scene, Shadows, throw_shadows},
    square, texture, view_from,
};

/// The light at each pixel, as one number.
fn brightness(pixels: &[[u8; 4]]) -> Vec<f32> {
    pixels.iter().map(|&pixel| from_small(pixel).element_sum()).collect()
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn lamps_with_shadows_shine_far_away() {
    /// How far away lamps with shadows ended before.
    const ONCE: f32 = 3000.0;
    let scene = Scene::new(80.0);
    let tests = scene.tests(40.0);
    // Without a shadow, around the lamp, and a cone.
    let cone = LampShape::Cone { angle: 70_f32.to_radians(), power: 1.0 };
    let chosen = [tests[0].0, tests[4].0, Lamp { shape: cone, rotation: scene.camera.rotation, ..tests[7].0 }];
    let was_gone = |lamp: &Lamp| {
        let Sphere { center, radius } = lamp.bound();
        center.distance_squared(scene.camera.translation) - radius * radius > ONCE * ONCE
    };
    assert!(chosen.iter().all(was_gone));
    let lights = chosen.map(|lamp| (lights_of(NIGHT, vec![lamp]), Kind::Solid, Shadows::Usual));
    let images = throw_shadows(&scene, lights.into_iter()).iter().map(|image| brightness(image)).collect::<Vec<_>>();
    let [plain, around, cone] = &images[..] else { panic!("three images") };
    let lit = |image: &[f32]| image.iter().filter(|&&light| light > 0.05).count();
    assert!(lit(plain) > 500, "{}", lit(plain));
    for image in [around, cone] {
        // The squares are half of the way to the wall and hide most of what the lamps light there.
        assert!((50..lit(plain) / 2).contains(&lit(image)), "{} of {}", lit(image), lit(plain));
    }
    // What is beside their shadow is as bright as without it.
    let same = around.iter().zip(plain).filter(|(light, plain)| **plain > 0.05 && (*light - *plain).abs() < 0.02);
    let same = same.count();
    assert!(same * 3 > lit(around) * 2, "{same} of {}", lit(around));
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn sharper_shadows_are_where_the_others_are() {
    let scene = Scene::new(7.0);
    let sun = scene.sun();
    let kinds = [Kind::Solid, Kind::WithHoles, Kind::WithBones, Kind::FromBehind, Kind::Without, Kind::Clear];
    let tests = kinds.map(|kind| (kind, Shadows::Sharper));
    let others = [(Kind::Solid, Shadows::OfTwo), (Kind::Solid, Shadows::Mixed), (Kind::WithHoles, Shadows::Mixed)];
    let tests: Vec<_> = tests.into_iter().chain(others).collect();
    let images =
        throw_shadows(&scene, tests.iter().map(|&(kind, shadows)| (lights_of(sun, Vec::new()), kind, shadows)));
    for (light, &(kind, shadows)) in images.iter().zip(&tests) {
        scene.check_sun(light, &sun, kind, scene.softness(&sun, shadows));
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn sharper_shadows_are_sharper() {
    // As near as somebody in a talk.
    let scene = Scene::new(2.0);
    let sun = scene.sun();
    let [usual, sharper] = [Shadows::Usual, Shadows::Sharper].map(|shadows| scene.softness(&sun, shadows));
    assert!(sharper < usual, "{sharper} {usual}");
    let tests = [Shadows::Usual, Shadows::Sharper].map(|shadows| (lights_of(sun, Vec::new()), Kind::Solid, shadows));
    let images = throw_shadows(&scene, tests.into_iter());
    let between = images.iter().map(|image| {
        let light = brightness(image);
        let most = light.iter().copied().fold(0.0, f32::max);
        light.iter().filter(|&&light| (0.2..0.8).contains(&(light / most))).count()
    });
    let [usual, sharper] = between.collect::<Vec<_>>()[..] else { panic!("two images") };
    assert!(sharper * 3 < usual * 2, "{sharper} of {usual}");
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn sharper_shadows_only_take_the_light_of_the_sun() {
    let scene = Scene::new(7.0);
    let ambient = Ambient { sides: [[Vec3::new(0.5, 0.6, 0.4); 2]; 3] };
    let (lamp, _) = scene.tests(70.0)[4];
    let images = |sun: Sun, lamps: Vec<Lamp>, shadows| {
        let lights = Lights { ambient, ..lights_of(sun, lamps) };
        brightness(&throw_shadows(&scene, [(lights, Kind::Solid, shadows)].into_iter())[0])
    };
    let sun = scene.sun();
    let only_ambient = images(NIGHT, Vec::new(), Shadows::Usual);
    let darkest = only_ambient[0];
    assert!(darkest > 0.1 && only_ambient.iter().all(|light| (light - darkest).abs() < 0.01));
    let in_sun = images(sun, Vec::new(), Shadows::Sharper);
    let dark = in_sun.iter().filter(|&&light| (light - darkest).abs() < 0.01).count();
    assert!(in_sun.iter().all(|&light| light > darkest - 0.01) && dark > 100, "{dark}");

    // Lamps come after all of this. Who has a sharper shadow of the sun has a usual one of them, in the night too.
    for sun in [NIGHT, Sun { strength: 0.0, ..sun }] {
        let [usual, sharper] = [Shadows::Usual, Shadows::Sharper].map(|shadows| images(sun, vec![lamp], shadows));
        assert!(usual.iter().zip(&sharper).all(|(usual, sharper)| (usual - sharper).abs() < 0.01));
        assert!(usual.iter().any(|light| *light > darkest + 0.1));
    }
}

/// What a clear surface and an effect look like that are close to each other, each with one color.
fn clear_and_effect(all: &[Vec<Lamp>]) -> Vec<[Vec3; 2]> {
    const STANDARD: Option<Blend> = Some(Blend { source: 6, destination: 7 });
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let mut effect_pass = EffectPass::new(&device, &groups, &frame).unwrap();
    let mut forward_pass = ForwardPass::new(&device, &groups, &frame).unwrap();
    let view = view_from(&Transform::IDENTITY);
    frame.set(&queue, &frame_of(view));
    let white = texture(&device, &queue, [[255; 3]; 4], true);
    let normals = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let cube = f4_formats::texture::Texture {
        width: 1,
        height: 1,
        levels: 1,
        sides: 6,
        format: f4_formats::texture::Format::Bgra8,
        data: vec![0; 24],
    };
    let environment = &upload(&device, &queue, &cube, true);
    let tiling = Tiling { u: false, v: false };
    let surface = Surface::read(b"{}").unwrap();
    let clear_look = Look {
        blend: STANDARD,
        back_light_power: 0.0,
        subsurface_rolloff: 0.0,
        features: Features::DEPTH_TEST,
        ..Look::new(Features::empty(), &surface)
    };
    let mut effect_look = effect_pass::Look {
        color: Vec3::ONE,
        alpha: 1.0,
        blend: STANDARD,
        has_texture: true,
        lighting_influence: 255,
        ..effect_pass::Look::new(Features::DEPTH_TEST, &Effect::read(b"{}").unwrap())
    };
    effect_look.features |= Features::EFFECT_LIGHTING;
    let mesh = Mesh::new(&device, &square(Vec3::ZERO, Vec3::Z * 10.0, Vec3::Y * 10.0, -Vec3::X));
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    all.iter()
        .map(|lamps| {
            let lights = lights_of(NIGHT, lamps.clone());
            let images = LightTargets::new(&device, SIZE as u32, SIZE as u32);
            let [left, right] = PLACES.map(|translation| Transform { translation, ..Transform::IDENTITY });
            let textures = &[(Slot::Diffuse, &white), (Slot::Normal, &normals), (Slot::SmoothSpecular, &white)];
            let material =
                forward_pass::Material { look: &clear_look, textures, environment, tiling, two_sided: false };
            let clear = forward_pass.prepare(&mesh, &material, Pose::from(&left), (&view, &lights)).unwrap();
            let textures = &[(effect_pass::Slot::Base, &white)];
            let material = effect_pass::Material { look: &effect_look, textures, tiling, two_sided: false };
            let pose = Pose::from(&right);
            let effect = over(effect_pass.prepare(&mesh, &material, pose, (&view, &lights), &targets.depth));
            let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
            pass.draw(&mut commands, &targets, &view, []);
            light_pass.draw(&mut commands, &targets, &images, &view, &lights_of(NIGHT, Vec::new()), []).unwrap();
            draw_layers(&mut commands, &images.image, &targets.depth, &[clear, effect]);
            let [image] = pixels(&device, &queue, commands, [&images.image]);
            [SIZE / 4, SIZE * 3 / 4].map(|x| from_small(image[SIZE / 2 * SIZE + x]))
        })
        .collect()
}

/// Where the clear surface and the effect are.
const PLACES: [Vec3; 2] = [Vec3::new(100.0, 0.0, -25.0), Vec3::new(100.0, 0.0, 25.0)];

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn what_is_not_solid_gets_the_lamps_of_the_game() {
    // Each has a color of its own and is farther away than the one before.
    let lamp = |number: u8| {
        let number = f32::from(number);
        let position = Vec3::new(70.0 - number * 5.0, 0.0, 0.0);
        let color = Vec3::new(0.3 + number * 0.07, 1.0 - number * 0.07, 0.5);
        Lamp { position, color, radius: 200.0, strength: 0.3, falloff: [0.0, 1.0, 1.0], ..Lamp::default() }
    };
    let lamps: Vec<_> = (0..7).map(lamp).collect();
    let of = |numbers: &[usize]| numbers.iter().map(|&number| lamps[number]).collect::<Vec<_>>();
    let shadow = Some(Shadow { near: 1.0, bias: 1.0, never_fades: false });
    let images = clear_and_effect(&[
        Vec::new(),
        of(&[0]),
        vec![Lamp { shadow, ..lamps[0] }],
        // The game keeps those that hardly reach such a thing.
        lamps.clone(),
        of(&[6, 5, 4, 3, 2, 1]),
        of(&[6, 5, 4, 3]),
        of(&[0, 1, 2, 3]),
        // One less than there is room for.
        of(&[6, 5, 4, 3, 2]),
        of(&[6, 5, 4]),
    ]);
    let [none, one, shadowy, all, clear, effect, nearest, less_clear, less_effect] = images[..] else {
        panic!("nine images")
    };
    let is_close = |a: Vec3, b: Vec3| (a - b).abs().max_element() < 0.01;
    for side in [0, 1] {
        assert!(one[side].min_element() > none[side].min_element() + 0.01, "{one:?} {none:?}");
        assert!(is_close(shadowy[side], none[side]), "{shadowy:?} {none:?}");
    }
    // There are seven, and six have room in the shader for clear surfaces and four in that for effects.
    assert!(is_close(all[0], clear[0]), "{all:?} {clear:?}");
    assert!(is_close(all[1], effect[1]), "{all:?} {effect:?}");
    assert!(!is_close(all[0], less_clear[0]), "{all:?} {less_clear:?}");
    assert!(!is_close(all[1], less_effect[1]), "{all:?} {less_effect:?}");
    assert!(!is_close(all[1], nearest[1]), "{all:?} {nearest:?}");
    let thing = Sphere { center: PLACES[1], radius: 15.0 };
    assert_eq!([MOST_ON_CLEAR, MOST_ON_EFFECTS].map(|most| lamps_on(&lamps, thing, most).len()), [7, 4]);
}
