//! What drawing the same things again costs.

use std::time::{Duration, Instant};

use f4_render::{
    Made,
    finish_pass::{Finish, FinishPass},
    shadow_pass::Shadow,
    texture::color_table,
};

use super::*;

/// Things in rows before the camera, each with triangles of its own.
struct Crowd {
    meshes: Vec<Mesh>,
    places: Vec<Transform>,
}

impl Crowd {
    fn new(device: &Device, count: usize) -> Self {
        /// From the middle of one to that of the next. Nothing hides anything else.
        const APART: f32 = 2.0;
        const DISTANCE: f32 = 90.0;
        let side = (count as f32).sqrt().ceil() as usize;
        let at = |place: usize| (place as f32 - side as f32 / 2.0) * APART;
        // The camera looks along the x axis.
        let places = (0..count).map(|number| Transform {
            translation: Vec3::new(DISTANCE, at(number / side), at(number % side)),
            ..Transform::IDENTITY
        });
        let shape = square(Vec3::ZERO, Vec3::Z * 0.9, Vec3::Y * 0.9, -Vec3::X);
        Self { meshes: (0..count).map(|_| Mesh::new(device, &shape)).collect(), places: places.collect() }
    }
}

/// What it took to draw the pictures.
struct Cost {
    /// What was made for each picture.
    made: Vec<Made>,
    /// How long the processor was busy with each, until the commands were with the graphics card.
    processor: Vec<Duration>,
    /// How long it took to make ready what stays.
    ready: Duration,
    /// How long it took to put that away.
    away: Duration,
    /// What one sees in each, before the eye gets used to it.
    images: Vec<Vec<[u8; 4]>>,
}

const FINISH: Finish = Finish {
    exposure: [2.0, 0.5],
    average: 0.2,
    adapt_speed: 3.0,
    toe: 0.02,
    bloom_threshold: 0.5,
    bloom_scale: 0.5,
    saturation: 1.0,
    brightness: 1.0,
    contrast: 1.0,
    tint: [0.0; 4],
};

/// The sun and eight lamps, of which some throw shadows.
fn lights() -> Lights {
    let shadow = Some(Shadow { near: 1.0, bias: 1.0, never_fades: false });
    let lamps = (0..8).map(|number| Lamp {
        position: Vec3::new(50.0, number as f32 * 10.0 - 40.0, 0.0),
        radius: 120.0,
        shadow: shadow.filter(|_| number % 4 == 0),
        ..Lamp::default()
    });
    let sun = Sun { direction: Vec3::X, color: Vec3::ONE, strength: 1.0, image_strength: 1.0, ..NIGHT };
    lights_of(Sun { has_shadows: true, ..sun }, lamps.collect())
}

/// Draws so many things once for each place of the camera, which is that far to the side. Every fifth thing is clear, has one
/// of three colors and is made ready for each picture, in another order each time. The others stay ready and throw shadows.
///
/// All constants of a picture are written at once if they are held. Then there also were clear things before that nobody
/// has drawn, as when somebody makes shaders ready.
fn draw_crowd(count: usize, cameras: &[f32], is_held: bool) -> Cost {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut solid = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut clear = ForwardPass::new(&device, &groups, &frame).unwrap();
    let mut light = LightPass::new(&device, &groups, &frame).unwrap();
    let mut finish = FinishPass::new(&device, &groups, &frame).unwrap();
    let colors = color_table(&device, &queue, None);

    let gray = texture(&device, &queue, [[128; 3], [90; 3], [200; 3], [60; 3]], true);
    let flat = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let cube = Texture { width: 1, height: 1, levels: 1, sides: 6, format: Format::Bgra8, data: vec![0; 24] };
    let environment = upload(&device, &queue, &cube, true);
    let textures = &[(Slot::Diffuse, &gray), (Slot::Normal, &flat), (Slot::SmoothSpecular, &gray)];
    let usual = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let plain = Look { features: Features::SPECULAR | Features::CAST_SHADOWS, ..usual };
    let blend = Some(Blend { source: 6, destination: 7 });
    let glass = Look { blend, alpha: 0.5, features: Features::SPECULAR | Features::DEPTH_TEST, ..plain.clone() };
    let tiling = Tiling { u: true, v: true };
    let technique = Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS;
    let of_solid = Material { technique, look: &plain, textures, tiling, two_sided: false };
    let colors_of_clear =
        [[250, 20, 20], [20, 250, 20], [20, 20, 250]].map(|color| texture(&device, &queue, [color; 4], true));
    let of_clear = colors_of_clear.each_ref().map(|color| [(Slot::Diffuse, color), textures[1], textures[2]]);
    let of_clear = of_clear.each_ref().map(|textures| forward_pass::Material {
        look: &glass,
        textures,
        environment: &environment,
        tiling,
        two_sided: false,
    });

    let crowd = Crowd::new(&device, count);
    let things = || crowd.meshes.iter().zip(&crowd.places).enumerate();
    let is_clear = |number: usize| number.is_multiple_of(5);
    let begin = Instant::now();
    let mut casters = Vec::new();
    let mut objects = Vec::new();
    for (_, (mesh, place)) in things().filter(|(number, _)| !is_clear(*number)) {
        objects.push(solid.prepare(mesh, &of_solid, [place.into(); 2]).unwrap());
        casters.extend(light.shadows.prepare(mesh, &of_solid, false, place.into()).unwrap());
    }
    let ready = begin.elapsed();
    assert_eq!(casters.len(), objects.len());

    let lights = lights();
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let lit = LightTargets::new(&device, SIZE as u32, SIZE as u32);
    if is_held {
        let elsewhere = Transform { translation: Vec3::new(50.0, 7.0, 7.0), ..Transform::IDENTITY };
        for (number, (mesh, _)) in things().filter(|(number, _)| is_clear(*number)) {
            let view = view_from(&Transform::IDENTITY);
            clear.prepare(mesh, &of_clear[number % 3], (&elsewhere).into(), (&view, &lights)).unwrap();
        }
    }
    let mut cost = Cost { made: Vec::new(), processor: Vec::new(), ready, away: Duration::ZERO, images: Vec::new() };
    for (picture, &side) in cameras.iter().enumerate() {
        let (begin, before) = (Instant::now(), Made::so_far());
        let camera = Transform { translation: Vec3::Y * side, ..Transform::IDENTITY };
        let view = view_from(&camera);
        frame.set(&queue, &frame_of(view));
        let held = is_held.then(|| frame.hold());
        let mut shown: Vec<_> = things().filter(|(number, _)| is_clear(*number)).collect();
        shown.rotate_left(picture);
        let clear = shown.into_iter().map(|(number, (mesh, place))| {
            clear.prepare(mesh, &of_clear[number % 3], place.into(), (&view, &lights)).unwrap()
        });
        let clear: Vec<_> = clear.collect();
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        solid.draw(&mut commands, &targets, &view, &objects);
        light.draw(&mut commands, &targets, &lit, &view, &lights, &casters).unwrap();
        draw_layers(&mut commands, &lit.image, &targets.depth, &clear);
        finish.draw(&mut commands, &lit.image, (&FINISH, 1.0 / 60.0), &colors).unwrap();
        drop((clear, held));
        let made = Made::so_far().since(before);
        queue.submit([commands.finish()]);
        cost.processor.push(begin.elapsed());
        cost.made.push(made);
        let commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let [image] = pixels(&device, &queue, commands, [&lit.image]);
        cost.images.push(image);
    }
    let begin = Instant::now();
    drop((objects, casters));
    cost.away = begin.elapsed();
    cost
}

/// The camera goes to the side all the time, so the constants are others in each picture.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn pictures_of_the_same_things_need_no_new_buffers() {
    /// If nobody got a place again, ten pictures of so many would need another page.
    const COUNT: usize = 2_000;
    let cameras = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|picture| picture as f32 * 5.0);
    let Cost { made, images, .. } = draw_crowd(COUNT, &cameras, true);
    assert!(Made::so_far().buffers > COUNT as u64, "nobody counts the buffers of the meshes");
    // The last pass draws into new images each time, and 400 things are clear.
    assert!(made[2..].iter().all(|made| made.buffers == 0 && made.groups < 10), "{made:?}");
    // What the last pictures have left behind must not be seen in this one.
    for picture in [0, 1, 9] {
        let alone = draw_crowd(COUNT, &cameras[picture..=picture], false);
        assert!(alone.images[0] == images[picture], "picture {picture} is another one without those before it");
    }
    assert!(images.array_windows().all(|[one, next]| one != next), "the camera stands still");
}

/// Says how long it takes. This is for comparing two versions of the program, and cannot fail.
#[test]
#[ignore = "measures, and needs the game's files, and llvmpipe"]
fn five_thousand_things_take_their_time() {
    let cameras: [f32; 12] = std::array::from_fn(|picture| picture as f32 * 0.5);
    let Cost { made, mut processor, ready, away, .. } = draw_crowd(5_000, &cameras, true);
    let first = processor[0];
    processor.drain(..2);
    processor.sort_unstable();
    let (middle, longest) = (processor[processor.len() / 2], processor[processor.len() - 1]);
    println!(
        "{made:?}\nready in {ready:.1?}, put away in {away:.1?}\n\
         processor: first {first:.1?}, half below {middle:.1?}, longest {longest:.1?}"
    );
}
