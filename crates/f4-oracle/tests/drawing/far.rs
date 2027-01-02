//! Grass, and what is beyond the loaded cells.

use std::f32::consts::FRAC_PI_2;

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::{Surface, Tiling},
    nif::shape::{TriShape, VertexLayout},
    shader::read_shaders,
};
use f4_render::{
    Features, FrameBuffer, View,
    distant::{Shine, Surroundings},
    geometry_pass::{GeometryPass, Material, Object, Shape, Slot, Targets, Technique},
    grass::{Breeze, NUMBERS, Patch, Walker, Wind},
    light::LightTargets,
    mesh::{Mesh, Pose},
    surface::Look,
    water_pass::{self, WaterFlags, WaterPass},
};
use glam::{Mat3, Vec2, Vec3, Vec4};
use half::f16;
use wgpu::{CommandEncoderDescriptor, Device, Queue};

use super::{
    COLORS, NIGHT, OTHER_COLOR, SIZE, frame_of, from_small, lights_of, pixels, prepare, processor, shaders, square,
    texture, view_from,
};

/// The point from which places of plants count.
const ORIGIN: Vec2 = Vec2::new(49152.0, -98304.0);
/// How solid something has to be so that one sees it, of 255.
const THRESHOLD: u8 = 99;

/// The colors of a picture with these objects.
fn draw<'a>(
    (device, queue): (&Device, &Queue),
    pass: &GeometryPass<'_>,
    view: &View,
    objects: &[Object<'a>],
) -> Vec<[u8; 3]> {
    let targets = Targets::new(device, SIZE as u32, SIZE as u32);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, view, objects);
    let [color] = pixels(device, queue, commands, [&targets.images[0]]);
    color.into_iter().map(|[red, green, blue, _]| [red, green, blue]).collect()
}

/// A square plant that faces west. Only its upper corners move with the wind.
fn plant(half: f32) -> TriShape {
    const COLOR: u64 = 1 | 7 << 24 | 1 << 49;
    let mut shape = square(Vec3::ZERO, Vec3::Z * half, Vec3::Y * half, Vec3::NEG_X);
    let size = shape.geometry.layout.size();
    let corners = shape.vertices.chunks(size).enumerate();
    shape.vertices = corners
        .flat_map(|(number, corner)| [corner, &[255, 255, 255, if number < 2 { 255 } else { 0 }]].concat())
        .collect();
    shape.geometry.layout.bits += COLOR;
    shape
}

/// Plants at places, as large as their model and with its axes.
fn patch(device: &Device, places: &[Vec3]) -> Patch {
    let plants: Vec<[f16; NUMBERS]> = places
        .iter()
        .map(|place| {
            let [x, y, z] = place.to_array();
            #[rustfmt::skip]
            let numbers = [
                x, y, z, 1.0,
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 1.0,
                0.0, 0.0, 0.0, 0.0,
            ];
            numbers.map(f16::from_f32)
        })
        .collect();
    let low = places.iter().copied().reduce(Vec3::min).unwrap() - 30.0;
    let high = places.iter().copied().reduce(Vec3::max).unwrap() + 30.0;
    Patch::new(device, &plants, (low + high) / 2.0 + ORIGIN.extend(0.0), (high - low) / 2.0)
}

/// What one sees of plants in a wind that blows up in the picture with the same speed all the time. Each is so far ahead,
/// and so far to the right as a part of that.
fn see_grass(places: &[(f32, f32)], speed: f32) -> Option<Vec<[u8; 3]>> {
    /// Where the camera is from the origin.
    const CAMERA: Vec3 = Vec3::new(64.0, 32.0, 16.0);
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let translation = CAMERA + ORIGIN.extend(0.0);
    let view = view_from(&Transform { translation, ..Transform::IDENTITY });
    frame.set(&queue, &frame_of(view));

    let mut look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    look.features |= Features::VERTEX_COLORS;
    look.alpha_threshold = THRESHOLD;
    let shape = Shape { is_grass: true, has_alpha_test: true, ..Shape::default() };
    let color = texture(&device, &queue, [OTHER_COLOR; 4], true);
    let [flat, gloss] = [[128, 128, 255], [255; 3]].map(|color| texture(&device, &queue, [color; 4], false));
    let material = Material {
        technique: Technique::new(look.features, &shape),
        look: &look,
        textures: &[(Slot::Diffuse, &color), (Slot::Normal, &flat), (Slot::SmoothSpecular, &gloss)],
        tiling: Tiling { u: false, v: false },
        two_sided: true,
    };
    let grass = pass.prepare_grass(&Mesh::new(&device, &plant(10.0)), &material, ORIGIN, 1.0).unwrap();
    let breeze = Breeze {
        wind: Wind { angle: FRAC_PI_2, speeds: [speed; 2], frequency: 1.0 },
        seconds: [0.0, 1.0],
        fade: 150.0..250.0,
        walkers: [Walker::NOBODY; 4],
    };
    grass.set_breeze(&queue, &breeze, view.position);
    let places: Vec<_> =
        places.iter().map(|&(ahead, right)| CAMERA + Vec3::X * ahead + Vec3::Z * ahead * right).collect();
    let patch = patch(&device, &places);
    let object = grass.object([&patch], &view, breeze.fade.end)?;
    Some(draw((&device, &queue), &pass, &view, &[object]))
}

/// The pixel that shows what is so far to the right and up, as parts of the distance.
fn at(right: f32, up: f32) -> usize {
    let pixel = |part: f32| ((part + 0.5) * SIZE as f32) as usize;
    pixel(-up) * SIZE + pixel(right)
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn grass_fades_with_the_distance() {
    // Half of the third plant is left, and less than is needed of the fourth. The last one is gone.
    let places = [(100.0, -0.35), (100.0, 0.35), (200.0, 0.0), (225.0, -0.15), (240.0, 0.15)];
    let seen = see_grass(&places, 0.0).unwrap();
    let colors = places.map(|(_, right)| seen[at(right, 0.0)]);
    assert_eq!(colors, [OTHER_COLOR, OTHER_COLOR, OTHER_COLOR, [0; 3], [0; 3]]);
    // The near ones are 10 high at a distance of 100.
    assert_eq!([0.08, 0.12].map(|up| seen[at(-0.35, up)]), [OTHER_COLOR, [0; 3]]);
    // What is behind the camera or too far away is not drawn at all.
    for ahead in [-100.0, 300.0] {
        assert!(see_grass(&[(ahead, 0.0)], 0.0).is_none(), "{ahead}");
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn wind_bends_grass() {
    // Shaders take half of the speed, which is 300 times that of the weather.
    const SPEED: f32 = 0.1;
    let seen = see_grass(&[(100.0, 0.0)], SPEED).unwrap();
    // The upper edge was 10 above the middle, and is 15 higher now. The lower one stays.
    let colors = [-0.12, -0.08, 0.22, 0.28].map(|up| seen[at(0.0, up)]);
    assert_eq!(colors, [[0; 3], OTHER_COLOR, OTHER_COLOR, [0; 3]]);
}

/// Distant land from west to east, flat and as high as its place. It has only places and those in the texture.
fn land(device: &Device, west: f32, east: f32) -> Mesh {
    const LAYOUT: VertexLayout = VertexLayout { bits: 0x3000_0000_0203 };
    const HALF: f32 = 500.0;
    let corner = |x: f32, y: f32| {
        let texture = [x, y].map(|place| if place > 0.0 { 1.0 } else { 0.0 });
        [x, y, 0.0, 1.0, texture[0], texture[1]].map(|number| f16::from_f32(number).to_le_bytes())
    };
    let corners = [corner(west, HALF), corner(east, HALF), corner(west, -HALF), corner(east, -HALF)];
    let bound = Sphere { center: Vec3::ZERO, radius: 1000.0 };
    Mesh::from_corners(device, corners.as_flattened().as_flattened(), &[[0, 2, 1], [1, 2, 3]], LAYOUT, bound)
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn real_land_hides_distant_land() {
    /// Turns the spots on land off, as the shader has 3.78 * 203 / 255 - 2.01.
    const NO_SPOTS: [u8; 3] = [203; 3];
    const PLACE: Vec3 = Vec3::new(-20000.0, 7000.0, 300.0);
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    // The camera is 600 above and sees 300 to each side. North is up.
    let camera = Transform {
        rotation: Mat3::from_cols(-Vec3::Z, Vec3::Y, Vec3::X),
        translation: PLACE + Vec3::Z * 600.0,
        scale: 1.0,
    };
    let view = view_from(&camera);
    frame.set(&queue, &frame_of(view));

    let shine = Shine::default();
    let mut look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    look.features = Features::DISTANT_LAND | Features::MODEL_SPACE_NORMALS;
    let [color, up, gloss, spots, detail] =
        [COLORS[1], [128, 128, 255], [255; 3], NO_SPOTS, [128, 128, 255]].map(|color| [color; 4]);
    let color = texture(&device, &queue, color, true);
    let [up, gloss, spots, detail] = [up, gloss, spots, detail].map(|color| texture(&device, &queue, color, false));
    let textures = [
        (Slot::Diffuse, &color),
        (Slot::Normal, &up),
        (Slot::SmoothSpecular, &gloss),
        (Slot::DistantNoise, &spots),
        (Slot::DistantDetail, &detail),
    ];
    let material = Material {
        technique: Technique::new(look.features, &Shape::default()),
        look: &look,
        textures: &textures,
        tiling: Tiling { u: false, v: false },
        two_sided: false,
    };
    let place = Transform { translation: PLACE, ..Transform::IDENTITY };
    let halves = [land(&device, -500.0, -20.0), land(&device, 20.0, 500.0)];
    let distant = halves.each_ref().map(|half| pass.prepare(half, &material, [Pose::from(&place); 2]).unwrap());
    // Real land is 100 lower. Distant land sinks by 230 where it is there.
    let real = Mesh::new(&device, &square(Vec3::NEG_Z * 100.0, Vec3::X * 800.0, Vec3::Y * 800.0, Vec3::Z));
    let plain = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    let real = prepare(&device, &queue, &mut pass, &real, &plain, &place);
    let [west, east] = distant;
    let objects = [west, east, real];

    let mut see = |loaded| {
        pass.set_surroundings(&queue, &Surroundings { loaded, camera: view.position, shine });
        let seen = draw((&device, &queue), &pass, &view, &objects);
        [-0.25, 0.25].map(|right| seen[at(right, 0.0)])
    };
    let corners = |west: f32, east: f32| {
        Some([Vec2::new(west, -1000.0), Vec2::new(east, 1000.0)].map(|corner| corner + PLACE.truncate()))
    };
    let is_near = |ours: [u8; 3], expected: [u8; 3]| {
        ours.iter().zip(expected).all(|(&ours, expected)| ours.abs_diff(expected) <= 1)
    };
    let [near, far] = [OTHER_COLOR, COLORS[1]];
    for (loaded, expected) in [
        (None, [far, far]),
        (corners(-1000.0, 0.0), [near, far]),
        (corners(0.0, 1000.0), [far, near]),
        (corners(-1000.0, 1000.0), [near, near]),
        // Land that is no more than 15 inside of the edge stays.
        (corners(-1000.0, -6.0), [far, far]),
    ] {
        let seen = see(loaded);
        assert!(seen.iter().zip(expected).all(|(&ours, expected)| is_near(ours, expected)), "{loaded:?}: {seen:?}");
    }

    // Spots repeat all over the world, though the place in the land's own texture does not.
    let spots = texture(&device, &queue, [NO_SPOTS, [150; 3], NO_SPOTS, [150; 3]], false);
    let mut textures = textures;
    textures[3].1 = &spots;
    let spotted = pass.prepare(&halves[0], &Material { textures: &textures, ..material }, [Pose::from(&place); 2]);
    pass.set_surroundings(&queue, &Surroundings { loaded: None, camera: view.position, shine });
    let seen = draw((&device, &queue), &pass, &view, &[spotted.unwrap()]);
    let brightest = |pixel: usize| seen[pixel].into_iter().max().unwrap_or(0);
    let all =
        (0..SIZE).map(|row| brightest(row * SIZE + SIZE / 4)).chain((0..SIZE / 4).map(|column| brightest(column)));
    let (least, most) = all.fold((u8::MAX, 0), |(least, most), part| (least.min(part), most.max(part)));
    assert!(most - least > 10, "{least} to {most}");
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn blocks_that_change_places_fill_the_picture() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let view = view_from(&Transform::IDENTITY);
    frame.set(&queue, &frame_of(view));
    let place = Transform { translation: Vec3::X * 100.0, ..Transform::IDENTITY };
    let mesh = Mesh::new(&device, &square(Vec3::ZERO, Vec3::Z * 60.0, Vec3::Y * 60.0, Vec3::NEG_X));
    let [flat, gloss] = [[128, 128, 255], [255; 3]].map(|color| texture(&device, &queue, [color; 4], false));
    let mut block = |color: [u8; 3], amount: f32, is_appearing: bool| {
        let mut look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
        look.features |= Features::DISTANT_OBJECT;
        let look = look.faded(amount, is_appearing);
        let color = texture(&device, &queue, [color; 4], true);
        let material = Material {
            technique: Technique::new(look.features, &Shape { is_see_through: amount < 1.0, ..Shape::default() }),
            look: &look,
            textures: &[(Slot::Diffuse, &color), (Slot::Normal, &flat), (Slot::SmoothSpecular, &gloss)],
            tiling: Tiling { u: false, v: false },
            two_sided: false,
        };
        pass.prepare(&mesh, &material, [Pose::from(&place); 2]).unwrap()
    };
    let [new, old] = [COLORS[2], OTHER_COLOR];
    let pairs = [0.25, 0.5, 0.75].map(|part| (part, [block(new, part, true), block(old, 1.0 - part, false)]));
    for (part, [appearing, disappearing]) in pairs {
        let alone = draw((&device, &queue), &pass, &view, &[appearing]);
        let count = |seen: &[[u8; 3]], color| seen.iter().filter(|&&pixel| pixel == color).count();
        let all = SIZE * SIZE;
        let expected = (all as f32 * part) as usize;
        let shown = count(&alone, new);
        assert!(shown.abs_diff(expected) <= all / 16, "{shown} of {all} for {part}");
        // The other one is exactly in the points that were left out.
        let rest = draw((&device, &queue), &pass, &view, &[disappearing]);
        for (pixel, (new, old)) in alone.iter().zip(&rest).enumerate() {
            assert_ne!(*new == [0; 3], *old == [0; 3], "pixel {pixel} for {part}");
        }
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn distant_water_mirrors_the_sky() {
    /// Only places, as in the files.
    const LAYOUT: VertexLayout = VertexLayout { bits: 0x1000_0000_0002 };
    const FAR: Vec4 = Vec4::new(0.05, 0.1, 0.3, 0.25);
    const SKY: Vec3 = Vec3::new(0.6, 0.7, 0.9);
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let rotation = Mat3::from_cols(-Vec3::Z, Vec3::Y, Vec3::X);
    let view = view_from(&Transform { rotation, translation: Vec3::Z * 100.0, scale: 1.0 });
    frame.set(&queue, &frame_of(view));
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let images = LightTargets::new(&device, SIZE as u32, SIZE as u32);
    let mut pass = WaterPass::new(&device, &groups, &frame, &images.image).unwrap();

    // It covers the eastern half.
    let corners = [[0.0, 90.0], [90.0, 90.0], [0.0, -90.0], [90.0, -90.0]];
    let corners = corners.map(|[x, y]| [x, y, 0.0, 1.0].map(|number| f16::from_f32(number).to_le_bytes()));
    let bound = Sphere { center: Vec3::ZERO, radius: 130.0 };
    let triangles = [[0, 2, 1], [1, 2, 3]];
    let mesh = Mesh::from_corners(&device, corners.as_flattened().as_flattened(), &triangles, LAYOUT, bound);
    let look = water_pass::Look { far: FAR, reflected: [SKY.extend(1.0); 3], ..water_pass::Look::default() };
    let waves = texture(&device, &queue, [[128, 128, 255]; 4], false);
    let flags = WaterFlags::DISTANT | WaterFlags::REFLECTIONS;
    let material = water_pass::Material { look: &look, flags, is_in_room: false, waves: [&waves; 3] };
    let lights = lights_of(NIGHT, Vec::new());
    let water = [pass.prepare(&mesh, &material, &Transform::IDENTITY, (&view, &lights), &targets).unwrap()];

    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    // Clears the images.
    let geometry = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    geometry.draw(&mut commands, &targets, &view, &[]);
    pass.draw_below(&mut commands, &images.image, &targets, &water);
    pass.draw_surface(&mut commands, &images.image, &targets.depth, &water);
    let [seen, marks] = pixels(&device, &queue, commands, [&images.image, &targets.images[3]]);
    let expected = FAR.truncate() + (SKY - FAR.truncate()) * FAR.w;
    let ours = from_small(seen[at(0.25, 0.0)]);
    assert!(ours.abs_diff_eq(expected, 0.01), "{ours} and {expected}");
    assert_eq!(from_small(seen[at(-0.25, 0.0)]), Vec3::ZERO);
    // Nothing is under it, so it marks nothing.
    assert!(marks.iter().all(|pixel| *pixel == [0; 4]));
}
