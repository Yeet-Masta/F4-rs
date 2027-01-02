//! Rain and snow in a picture, with the places and colors that they have to have.

use std::{collections::HashMap, fs, sync::Mutex};

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::{
    material::{Blend, Effect, Surface, Tiling},
    plugin,
    shader::read_shaders,
};
use f4_forms::{
    Forms,
    load_order::{Found, LoadOrder},
};
use f4_oracle::data::{self, check_archived, path_of};
use f4_render::{
    Features, Frame, FrameBuffer, View, draw_layers,
    effect_pass::{Look, Material, Slot},
    falling_pass::{COPIES, Cards, Falling, FallingPass, Kind, Shelter},
    frame::Fog,
    geometry_pass::{self, Targets, Technique},
    light::{Ambient, LightTargets, Lights, Sun},
    mesh::Mesh,
    shadow_pass::ShadowPass,
    surface,
};
use f4_scene::effects::draw::fall::Fall;
use glam::{Mat3, Vec2, Vec3};
use half::f16;
use wgpu::CommandEncoderDescriptor;

use super::{SIZE, from_small, pixels, plain_texture, processor, shaders, square};

/// Where the camera is. It looks to the east, with the sky above.
const CAMERA: Vec3 = Vec3::new(700.0, 800.0, 900.0);
/// How long each side of the box is. All of it is in front of the camera.
const BOX: f32 = 100.0;
const AHEAD: Vec3 = Vec3::new(BOX / 2.0, 0.0, 0.0);
/// The color of the texture and how solid it is, and the same for the material.
const TEXEL: [u8; 4] = [64, 128, 255, 200];
const COLOR: Vec3 = Vec3::new(0.9, 0.8, 0.7);
const ALPHA: f32 = 0.75;

/// Where a corner is in the picture, whose edges are at 1: to the right and up.
fn view() -> View {
    let rotation = Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y);
    let frustum =
        Frustum { left: -0.5, right: 0.5, top: 0.5, bottom: -0.5, near: 1.0, far: 1000.0, orthographic: false };
    View::new(&Transform { rotation, translation: CAMERA, scale: 1.0 }, &frustum)
}

fn look() -> Look {
    Look {
        color: COLOR,
        color_scale: 1.0,
        alpha: ALPHA,
        has_texture: true,
        blend: Some(Blend { source: 6, destination: 0 }),
        ..Look::new(Features::DEPTH_TEST, &Effect::read(b"{}").unwrap())
    }
}

fn lights() -> Lights {
    let black = Vec3::ZERO;
    let sun = Sun {
        direction: Vec3::NEG_Z,
        color: black,
        effect_color: black,
        strength: 0.0,
        image_strength: 1.0,
        glare: 0.0,
        fog_power: 1.0,
        has_shadows: false,
    };
    Lights { sun, ambient: Ambient { sides: [[black; 2]; 3] }, lamps: Vec::new(), masks: Vec::new() }
}

/// What a drop or flake adds to the picture.
fn light_of_one() -> Vec3 {
    let [blue, green, red, alpha] = TEXEL.map(|part| f32::from(part) / 255.0);
    // The color is that of a material, which shaders compute with. Its alpha counts for itself and for all of the effect.
    COLOR.powf(2.2) * Vec3::new(red, green, blue) * alpha * ALPHA * ALPHA
}

/// The corners of cards at places relative to the camera. Each has half of its width and height, and where its middle is.
fn cards(places: &[(Vec3, Vec2, Vec2)]) -> Cards {
    let corners = places.iter().flat_map(|&(place, half_size, middle)| {
        let in_box = place - AHEAD + Vec3::splat(BOX / 2.0) + Vec3::splat(BOX);
        [[1.0, 1.0], [1.0, -1.0], [-1.0, -1.0], [-1.0, 1.0]].into_iter().flat_map(move |corner| {
            let side = Vec2::from(corner) * half_size;
            [in_box.x, in_box.y, in_box.z, 0.0, 0.5, 0.5, side.x, side.y, middle.x, middle.y]
        })
    });
    Cards {
        corners: corners.flat_map(|number| f16::from_f32(number).to_le_bytes()).collect(),
        triangles: (0..places.len() as u16)
            .flat_map(|card| [[1, 0, 2], [2, 0, 3]].map(|triangle| triangle.map(|corner: u16| card * 4 + corner)))
            .collect(),
        shifts: [Vec3::ZERO; COPIES],
    }
}

/// Draws what falls, with roofs as squares around these places, which have this size.
fn draw(cards: &Cards, kind: Kind, density: f32, roofs: &[(Vec3, f32)]) -> Vec<Vec3> {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let view = view();
    frame.set(&queue, &Frame::still(&view, Fog::default()));
    let mut pass = FallingPass::new(&device, &groups, &frame).unwrap();
    let mut shadows = ShadowPass::new(&device, &groups).unwrap();
    let texture = plain_texture(&device, &queue, TEXEL);

    let mut plain = surface::Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
    plain.features |= Features::CAST_SHADOWS;
    let casters: Vec<_> = roofs
        .iter()
        .map(|&(place, half)| {
            let roof = Mesh::new(&device, &square(Vec3::ZERO, Vec3::NEG_Y * half, Vec3::X * half, Vec3::Z));
            let material = geometry_pass::Material {
                technique: Technique::empty(),
                look: &plain,
                textures: &[(geometry_pass::Slot::Diffuse, &texture)],
                tiling: Tiling { u: true, v: true },
                two_sided: true,
            };
            let place = Transform { translation: CAMERA + place, ..Transform::IDENTITY };
            shadows.prepare(&roof, &material, false, (&place).into()).unwrap().unwrap()
        })
        .collect();

    let falling = Falling { kind, moved: AHEAD, ahead: AHEAD, box_size: BOX, density };
    let shelter = Shelter::new(Vec3::NEG_Z, BOX, &view);
    let mesh = cards.mesh(&device);
    let look = look();
    let material = Material {
        look: &look,
        textures: &[(Slot::Base, &texture)],
        tiling: Tiling { u: true, v: true },
        two_sided: false,
    };
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let images = LightTargets::new(&device, SIZE as u32, SIZE as u32);
    let size = [SIZE as u32; 2];
    let layers = pass.prepare((&mesh, &cards.shifts), &material, &falling, &shelter, (&view, &lights()), size).unwrap();
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw_shelter(&mut commands, &shadows, &shelter, &casters.iter().collect::<Vec<_>>());
    draw_layers(&mut commands, &images.image, &targets.depth, &layers);
    let [image] = pixels(&device, &queue, commands, [&images.image]);
    image.into_iter().map(from_small).collect()
}

/// The color at a place in the picture, whose edges are at 1: to the right and up.
fn at(image: &[Vec3], [right, up]: [f32; 2]) -> Vec3 {
    let pixel = |part: f32| ((part + 1.0) / 2.0 * SIZE as f32) as usize;
    image[pixel(-up) * SIZE + pixel(right)]
}

fn check(image: &[Vec3], place: [f32; 2], count: f32) {
    let (ours, expected) = (at(image, place), light_of_one() * count);
    let is_close = (ours - expected).abs().cmple(expected / 25.0 + 0.002).all();
    assert!(is_close, "{place:?}: {ours} instead of {expected}");
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn flakes_are_where_they_should_be() {
    // 80 ahead, 20 to the right and 10 up: half way to the right edge, and a quarter to the upper one.
    let place = Vec3::new(80.0, -20.0, 10.0);
    // A width of 16 and a height of 32 at this distance: 0.1 and 0.2 to each side.
    let half_size = Vec2::new(8.0, 16.0);
    let mut cards = cards(&[(place, half_size, Vec2::new(24.0, 0.0))]);
    let image = draw(&cards, Kind::Snow { turn: 0.0 }, 1.0, &[]);
    // Its middle is 24 to the right of its place, which is 0.3.
    check(&image, [0.8, 0.25], 1.0);
    for (right, up, is_there) in
        [(0.07, 0.0, 1.0), (0.14, 0.0, 0.0), (0.0, 0.16, 1.0), (0.0, 0.25, 0.0), (-0.3, 0.0, 0.0)]
    {
        check(&image, [0.8 + right, 0.25 + up], is_there);
    }
    // After a quarter of a turn to the left, it is above its place by as much, and lies on its side.
    let image = draw(&cards, Kind::Snow { turn: std::f32::consts::FRAC_PI_2 }, 1.0, &[]);
    for (right, up, is_there) in [(0.0, 0.0, 1.0), (0.16, 0.0, 1.0), (0.25, 0.0, 0.0), (0.0, 0.14, 0.0)] {
        check(&image, [0.5 + right, 0.55 + up], is_there);
    }
    // Another copy, which is 20 farther down. What is over the edge of the box comes in on the other side.
    cards.shifts[1] = Vec3::new(0.0, 0.0, -20.0);
    cards.shifts[2] = Vec3::new(0.0, 100.0, 0.0);
    let image = draw(&cards, Kind::Snow { turn: 0.0 }, 2.5, &[]);
    check(&image, [0.8, 0.25], 2.0);
    check(&image, [0.8, -0.25], 1.0);
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn drops_are_as_long_as_their_way() {
    // The height is how much of its way a drop takes.
    let cards = cards(&[(Vec3::new(80.0, -20.0, 0.0), Vec2::new(8.0, 1.0), Vec2::ZERO)]);
    let image = draw(&cards, Kind::Rain { streak: Vec3::NEG_Z * 24.0 }, 1.0, &[]);
    // From where it is, it reaches to where it was: 24 above, which is 0.6.
    for (up, is_there) in [(0.04, 1.0), (0.3, 1.0), (0.55, 1.0), (0.68, 0.0), (-0.08, 0.0)] {
        check(&image, [0.5, up], is_there);
    }
    check(&image, [0.57, 0.3], 1.0);
    check(&image, [0.64, 0.3], 0.0);
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn roofs_keep_the_rain_out() {
    let size = Vec2::new(8.0, 1.0);
    // Two drops at the same height to the left and right, and one higher up at the right.
    let places = [Vec3::new(80.0, 20.0, -10.0), Vec3::new(80.0, -20.0, -10.0), Vec3::new(80.0, -20.0, 25.0)];
    let cards = cards(&places.map(|place| (place, size, Vec2::ZERO)));
    let streak = Vec3::NEG_Z * 8.0;
    let [left, right, high] = [[-0.5, -0.15], [0.5, -0.15], [0.5, 0.72]];
    let image = draw(&cards, Kind::Rain { streak }, 1.0, &[]);
    for place in [left, right, high] {
        check(&image, place, 1.0);
    }
    // A roof over the right half, between the heights of both drops there.
    let image = draw(&cards, Kind::Rain { streak }, 1.0, &[(Vec3::new(75.0, -30.0, 15.0), 25.0)]);
    for (place, is_there) in [(left, 1.0), (right, 0.0), (high, 1.0)] {
        check(&image, place, is_there);
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn snow_finds_shelter_too() {
    let size = Vec2::new(8.0, 8.0);
    // Below the roof, above it, and beside it.
    let places = [Vec3::new(80.0, -20.0, -10.0), Vec3::new(80.0, -20.0, 30.0), Vec3::new(80.0, 20.0, -10.0)];
    let cards = cards(&places.map(|place| (place, size, Vec2::ZERO)));
    let image = draw(&cards, Kind::Snow { turn: 0.0 }, 1.0, &[(Vec3::new(75.0, -30.0, 15.0), 25.0)]);
    // In the original, there is a flake at the first place as well.
    for (place, is_there) in [([0.5, -0.25], 0.0), ([0.5, 0.75], 1.0), ([-0.5, -0.25], 1.0)] {
        check(&image, place, is_there);
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn all_that_falls_has_its_shaders() {
    let path = data::files("esm").into_iter().find(|path| path.ends_with("Fallout4.esm")).unwrap();
    let contents = fs::read(&path).unwrap();
    let (header, _) = plugin::read(&contents).unwrap();
    let written = path.metadata().unwrap().modified().unwrap();
    let order = LoadOrder::new(vec![Found { name: "Fallout4.esm".into(), written, header }], &[], "").unwrap();
    let mut forms = Forms::default();
    forms.load(&order.plugins()[0], &contents, None).unwrap();

    let effects = Mutex::new(HashMap::new());
    check_archived(".bgem", |entry, contents| {
        let name = path_of(entry).to_ascii_lowercase().replace('/', "\\");
        effects.lock().unwrap().insert(name, Effect::read(&contents).map_err(|error| error.to_string())?);
        Ok(())
    });
    let effects = effects.into_inner().unwrap();
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let view = view();
    frame.set(&queue, &Frame::still(&view, Fog::default()));
    let mut pass = FallingPass::new(&device, &groups, &frame).unwrap();
    let texture = plain_texture(&device, &queue, TEXEL);
    let textures = &[Slot::Base, Slot::Normal, Slot::Palette, Slot::EnvironmentMask].map(|slot| (slot, &texture));
    let mut kinds = [0; 2];
    for form in forms.precipitation.iter() {
        let material = form.data.material.as_ref().unwrap().to_ascii_lowercase();
        let path = ["", "materials\\"].map(|folder| format!("{folder}{material}"));
        let effect = path.iter().find_map(|path| effects.get(path)).unwrap_or_else(|| panic!("no material {material}"));
        let look = Look::new(Features::empty(), effect);
        let mut fall = Fall::new(&form.data, Vec3::X * 300.0, &mut Random::new(1));
        fall.go_on(0.1, None);
        let falling = fall.seen_from(&view, form.data.density);
        let tiling = effect.common.tiling;
        let material = Material { look: &look, textures, tiling, two_sided: effect.common.two_sided };
        let mesh = fall.cards.mesh(&device);
        let cards = (&mesh, &fall.cards.shifts);
        let layers = pass.prepare(cards, &material, &falling, &fall.shelter(&view), (&view, &lights()), [64, 36]);
        let layers = layers.unwrap_or_else(|error| panic!("{:?}: {error}", form.data));
        assert_eq!(layers.len(), falling.copies());
        kinds[usize::from(form.data.is_snow)] += 1;
    }
    println!("{} kinds of rain and {} of snow", kinds[0], kinds[1]);
    assert!(kinds[0] > 0);
}
