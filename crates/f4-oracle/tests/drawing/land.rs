//! Land with a mix of up to four sorts of ground.

use std::array;

use f4_core::maths::{Frustum, Transform};
use f4_formats::{
    material::Tiling,
    nif::material::Wetness,
    shader::{Shader, read_shaders},
};
use f4_forms::{
    form::{FormId, Link},
    land::{Land, Layer, Quarter},
};
use f4_render::{
    FrameBuffer,
    geometry_pass::{GeometryPass, Material, Shape, Slot, Targets, Technique},
    mesh::{Mesh, Pose},
    surface::Look,
};
use f4_scene::land::{self, Ground};
use glam::{Mat3, Vec2, Vec3};
use wgpu::CommandEncoderDescriptor;

use super::{FRUSTUM, SIZE, View, frame_of, from_srgb, pixels, processor, shaders, texture};

/// The package's group of the shaders that write what light needs.
const GROUP: usize = 8;
/// The colors, the directions and the shine of the sorts of ground, as they are in their textures.
const COLORS: [[u8; 3]; Ground::GROUNDS] = [[200, 30, 40], [50, 210, 60], [70, 80, 220], [230, 220, 90]];
const NORMALS: [[u8; 3]; Ground::GROUNDS] = [[128, 128, 255], [200, 128, 230], [128, 60, 230], [90, 180, 230]];
const SHINE: [[u8; 3]; Ground::GROUNDS] = [[250, 20, 0], [40, 200, 0], [120, 90, 0], [10, 240, 0]];
/// How much of each layer there is, in four stripes from west to east.
const AMOUNTS: [[u8; Ground::GROUNDS - 1]; 4] = [[0; 3], [255, 0, 0], [100, 60, 35], [0, 128, 127]];

/// Compares pictures of the colors, the directions and the shine with the mix.
fn check([color, normals, shine]: [&[[u8; 4]]; 3]) {
    // The middle of each stripe. Between them, points of both share a square.
    for (stripe, layers) in AMOUNTS.iter().enumerate() {
        let pixel = SIZE / 2 * SIZE + stripe * SIZE / 4 + SIZE / 8;
        let amounts = [255 - layers.iter().sum::<u8>(), layers[0], layers[1], layers[2]];
        let mix = |value: &dyn Fn(usize) -> Vec3| -> Vec3 {
            (0..Ground::GROUNDS).map(|ground| value(ground) * f32::from(amounts[ground]) / 255.0).sum()
        };
        let expected = mix(&|ground| Vec3::from(COLORS[ground].map(from_srgb)));
        let [red, green, blue, _] = color[pixel];
        let ours = Vec3::from([red, green, blue].map(from_srgb));
        assert!(ours.abs_diff_eq(expected, 0.004), "color of {stripe}: {ours} and {expected}");
        let part =
            |ground: usize, texture: [[u8; 3]; Ground::GROUNDS]| Vec3::from(texture[ground].map(f32::from)) / 255.0;
        let expected = mix(&|ground| {
            let flat = part(ground, NORMALS).truncate() * 2.0 - 1.0;
            flat.extend((1.0 - flat.length_squared()).sqrt())
        })
        .normalize();
        let [a, b, c, d] = normals[pixel];
        let ours = Vec2::new(f32::from(u16::from_le_bytes([a, b])), f32::from(u16::from_le_bytes([c, d]))) / 65535.0;
        // Of a direction to the right, up and to the camera.
        let packed = |normal: Vec3| normal.truncate() / (8.0 + 8.0 * normal.z).sqrt() + 0.5;
        let expected = packed(expected);
        assert!(ours.abs_diff_eq(expected, 0.0015), "normal of {stripe}: {ours} and {expected}");
        let expected = mix(&|ground| part(ground, SHINE));
        // The shader swaps the two.
        let [smoothness, specular, ..] = shine[pixel].map(|byte| f32::from(byte) / 255.0);
        let ours = Vec2::new(specular, smoothness);
        assert!(ours.abs_diff_eq(expected.truncate(), 0.004), "shine of {stripe}: {ours} and {expected}");
    }
}

#[test]
#[ignore = "needs the game's files"]
fn all_shaders_for_land_know_how_the_lowest_ground_gets_wet() {
    const LOWEST_GROUND: usize = 8;
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let is_for_land = |shader: &&Shader| shader.number & Technique::LANDSCAPE.bits() != 0;
    let shaders: Vec<_> = groups[GROUP].pixel.iter().filter(is_for_land).collect();
    assert_eq!(shaders.len(), 4);
    assert!(shaders.iter().all(|shader| shader.constants[LOWEST_GROUND] != 0xff));
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn sorts_of_ground_mix() {
    const HEIGHT: f32 = 300.0;
    const WIDTH: f32 = 2048.0;
    let id = |number: usize| FormId(number as u32);
    // The quarter in the north-east.
    const QUARTER: usize = 3;
    let mut land = Land::default();
    land.quarters[QUARTER].layers = array::from_fn(|layer| {
        // Four squares are in each stripe.
        let amount = |point: usize| AMOUNTS[(point % Quarter::WIDTH / 4).min(3)].get(layer).copied();
        amount(0)?;
        let amounts = Box::new(array::from_fn(|point| amount(point).unwrap()));
        Some(Layer { texture: Some(Link::new(id(layer + 1))), amounts })
    });
    let ground = &land::grounds(&land, HEIGHT, |texture| Some(Link::new(texture.id)))[QUARTER];
    assert_eq!(
        ground.textures,
        [None, Some(1), Some(2), Some(3)].map(|number| number.map(|number| Link::new(id(number))))
    );

    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    // The camera is above the middle of the quarter and sees all of it. North is up.
    let place = land::place([1, -2], &land);
    let middle = place.translation + Vec3::new(WIDTH / 2.0, WIDTH / 2.0, HEIGHT);
    let camera = Transform {
        rotation: Mat3::from_cols(-Vec3::Z, Vec3::Y, Vec3::X),
        translation: middle + Vec3::Z * WIDTH,
        scale: 1.0,
    };
    let frustum = Frustum { far: 1e4, ..FRUSTUM };
    let view = View::new(&camera, &frustum);
    frame.set(&queue, &frame_of(view));

    let dry = Wetness {
        specular_scale: -1.0,
        specular_power: -1.0,
        specular_min: -1.0,
        environment_scale: -1.0,
        fresnel_power: -1.0,
        metalness: -1.0,
    };
    let mut look = Look::land([dry; Ground::GROUNDS]);
    look.features = look.features.fit_to(Ground::LAYOUT, false, Vec3::ONE);
    let textures: Vec<_> = (0..Ground::GROUNDS)
        .flat_map(|number| {
            let slots = [Slot::GroundDiffuse, Slot::GroundNormal, Slot::GroundSmoothSpecular];
            let colors = [COLORS, NORMALS, SHINE].map(|colors| colors[number]);
            let has_colors = [true, false, false];
            array::from_fn::<_, 3, _>(|kind| {
                (slots[kind](number as u8), texture(&device, &queue, [colors[kind]; 4], has_colors[kind]))
            })
        })
        .collect();
    let textures: Vec<_> = textures.iter().map(|(slot, texture)| (*slot, texture)).collect();
    let mesh = Mesh::from_corners(&device, &ground.corners, &Ground::triangles(), Ground::LAYOUT, ground.bound);
    let technique = Technique::new(look.features, &Shape::default());
    let tiling = Tiling { u: true, v: true };
    let material = Material { technique, look: &look, textures: &textures, tiling, two_sided: false };
    let object = pass.prepare(&mesh, &material, [Pose::from(&place); 2]).unwrap();
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, &[object]);
    let [color, normals, _, shine, ..] = pixels(&device, &queue, commands, targets.images.each_ref());

    check([&color, &normals, &shine]);
}
