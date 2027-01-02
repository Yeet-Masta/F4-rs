//! Flares of a lens, compared with the game.

use std::{f32::consts::PI, ffi::c_void};

use f4_core::maths::{Frustum, Transform};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, is_close},
};
use f4_render::{
    View,
    finish_pass::flares::{Beam, Flare, FlareLight, FlareLook, Habits, LampKey, Origin, Row, Shown, Sprite, sprite},
};
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};
use proptest::prelude::*;
use wgpu::{TextureFormat, TextureViewDescriptor};

use super::{camera, frustum, nothing, pictures::Card, same};

/// Where the game has the lights with flares of a picture, as a list.
const LIGHTS: usize = 0x1467_22bf0;
/// Where it has what it knows of the sun: its flare, its place seen from the camera, and how much of it is seen.
const SUN_FLARE: usize = 0x1467_22bd0;
const SUN_PLACE: usize = 0x1467_22c08;
const SUN_STRENGTH: usize = 0x1467_22d2c;
const SKY_COLOR: usize = 0x1467_22d30;
/// Where it has the scene, which has the light of the sun.
const SCENE: usize = 0x1467_21b70;
/// The places that it gives the shader, and the number of the sun among them.
const PLACES: usize = 0x1467_22c20;
const SUN_INDEX: usize = 0x1467_22be4;
const PICTURE: usize = 0x1465_41f88;
const SCREEN: usize = 0x1465_41f68;
/// Which part of a pixel the game writes in this picture.
const PART: usize = 0x1467_22be8;

/// A light in the world.
#[derive(Clone, Copy, Debug)]
struct Lamp {
    color: Vec3,
    place: Vec3,
    radius: f32,
    beam: Option<Beam>,
}

fn part() -> impl Strategy<Value = f32> {
    0.0_f32..1.0
}

fn color() -> impl Strategy<Value = Vec3> {
    [part(), part(), part()].prop_map(Vec3::from)
}

fn place(size: f32) -> impl Strategy<Value = Vec3> {
    [-size..size, -size..size, -size..size].prop_map(Vec3::from)
}

fn rotation() -> impl Strategy<Value = Mat3> {
    [-PI..PI, -PI..PI, -PI..PI].prop_map(|[x, y, z]| Mat3::from_quat(Quat::from_euler(EulerRot::XYZ, x, y, z)))
}

/// A camera that looks more or less to the east.
fn turn() -> impl Strategy<Value = Mat3> {
    [-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0]
        .prop_map(|[x, y, z]| Mat3::from_quat(Quat::from_euler(EulerRot::XYZ, x, y, z)))
}

/// The lamp, but in the east.
fn before(lamp: Lamp) -> Lamp {
    Lamp { place: lamp.place.with_x(lamp.place.x.abs() + 100.0), ..lamp }
}

fn lamp() -> impl Strategy<Value = Lamp> {
    let beam = (rotation(), part()).prop_map(|(rotation, border)| Beam { direction: rotation.x_axis, border });
    (color(), place(1500.0), 1.0_f32..1000.0, proptest::option::of(beam))
        .prop_map(|(color, place, radius, beam)| Lamp { color, place, radius, beam })
}

/// The game's `BSLight` with its `NiLight`.
struct Light {
    light: Box<Memory>,
    _node: Box<Memory>,
}

impl Light {
    fn new(lamp: &Lamp, flare: &Memory) -> Self {
        const BEAM: u32 = 6;
        let mut node = Memory::new();
        let direction = lamp.beam.map_or(Vec3::X, |beam| beam.direction);
        node.set(0x70, direction);
        node.set(0xa0, lamp.place);
        node.set(0x12c, lamp.color);
        node.set(0x138, lamp.radius);
        let mut light = Memory::new();
        light.set(0xb8, node.address());
        light.set(0x188, flare.address());
        if let Some(beam) = lamp.beam {
            light.set(0xa4, beam.border);
            light.set(0x180, BEAM);
        }
        Self { light, _node: node }
    }
}

/// A camera of the game and of ours.
fn cameras(rotation: Mat3, place: Vec3, frustum: &Frustum) -> (Box<Memory>, View) {
    let transform = Transform { rotation, translation: place, scale: 1.0 };
    let view = View::new(&transform, frustum);
    let mut camera = camera(&transform, frustum);
    camera.set(0x120, (view.combined() * Mat4::from_translation(-place)).transpose().to_cols_array());
    (camera, view)
}

fn flare() -> impl Strategy<Value = [f32; 2]> {
    (0.25_f32..3.0, part()).prop_map(|(reach, influence)| [reach, influence])
}

/// The game's `BSLensFlareRenderData`.
fn flare_of_game([reach, color_influence]: [f32; 2]) -> Box<Memory> {
    let mut flare = Memory::new();
    flare.set(0, [reach, color_influence]);
    flare
}

/// Lets the game find places for lights in the next picture, or in one long after the last. The sun has a flare, its place
/// seen from the camera, and how much of it is seen.
fn look_for(game: &Game, camera: &Memory, lights: &[usize], is_first: bool, sun: Option<(&Memory, Vec3, f32)>) {
    /// `BSImagespaceShaderLensFlare::SetupVisLightData`.
    const LOOK_FOR: usize = 0x1428_18b80;
    // SAFETY: the signature of the function, and its globals have these types.
    unsafe {
        if let Some((flare, place, strength)) = sun {
            game.global::<usize>(SUN_FLARE).write(flare.address());
            game.global::<Vec3>(SUN_PLACE).write(place);
            game.global::<f32>(SUN_STRENGTH).write(strength);
        }
        game.global::<usize>(LIGHTS).write(lights.as_ptr() as usize);
        game.global::<[u32; 2]>(LIGHTS + 0x10).write([lights.len() as u32, 0]);
        *game.global::<u32>(PICTURE) += if is_first { 100 } else { 1 };
        let look_for: unsafe extern "win64" fn(*const Memory) = game.function(LOOK_FOR);
        look_for(camera);
        game.global::<usize>(LIGHTS).write(0);
        game.global::<[u32; 2]>(LIGHTS + 0x10).write([0; 2]);
        game.global::<usize>(SUN_FLARE).write(0);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn there_is_room_for_as_many() {
    let frustum = Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 1e4, orthographic: false };
    let (camera, _) = cameras(Mat3::IDENTITY, Vec3::ZERO, &frustum);
    let theirs = flare_of_game([1.0, 0.0]);
    let ours = Flare { reach: 1.0, color_influence: 0.0, sprites: Vec::new() };
    let lamps: Vec<_> = (0..16_u8)
        .map(|index| Lamp {
            color: Vec3::ONE,
            place: Vec3::new(100.0, f32::from(index), 0.0),
            radius: 1000.0,
            beam: None,
        })
        .collect();
    let originals: Vec<_> = lamps.iter().map(|lamp| Light::new(lamp, &theirs)).collect();
    let addresses: Vec<_> = originals.iter().map(|light| light.light.address()).collect();
    look_for(&game(), &camera, &addresses, true, None);
    let lights = lamps.iter().zip((0..).map(LampKey)).map(|(&Lamp { color, place, radius, beam }, key)| {
        let origin = Origin::Lamp { key, place, radius, beam };
        FlareLight { color, flare: &ours, origin }
    });
    let lights: Vec<_> = lights.collect();
    let mut row = Row::default();
    row.arrange(&lights);
    for (index, (light, original)) in lights.iter().zip(&originals).enumerate() {
        let original = original.light.get::<u32>(0x16c) as usize;
        // The last one has the place of the first one in the game, and none here.
        assert_eq!(row.find(light).map(|(place, _)| place), (index < 15).then_some(original), "{index}");
        assert_eq!(original, if index < 15 { index } else { 0 });
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Which lights have a place in the row, and where they are in the picture, over some pictures.
    #[test]
    #[ignore = "needs the game's executable"]
    fn lights_are_looked_for(
        lamps in proptest::collection::vec(lamp().prop_map(before), 0..20),
        flare in flare(),
        sun in (place(5000.0), prop_oneof![Just(0.0), part()]),
        frustum in frustum(),
        pictures in proptest::collection::vec((turn(), prop_oneof![any::<u32>(), Just(u32::MAX)]), 1..8),
    ) {
        /// How many places there are. More lights come in, but the camera does not see most of them.
        const MOST: usize = 15;
        let theirs = flare_of_game(flare);
        let ours = Flare { reach: flare[0], color_influence: flare[1], sprites: Vec::new() };
        let originals: Vec<_> = lamps.iter().map(|lamp| Light::new(lamp, &theirs)).collect();
        let game = game();
        let look: FlareLook = game.settings(0);
        let (sun_place, sun_strength) = sun;
        let mut lights = vec![FlareLight {
            color: Vec3::ONE,
            flare: &ours,
            origin: Origin::Sun { place: sun_place, strength: sun_strength, sky_color: Vec3::ONE },
        }];
        lights.extend(lamps.iter().zip((0..).map(LampKey)).map(|(&Lamp { color, place, radius, beam }, key)| {
            FlareLight { color, flare: &ours, origin: Origin::Lamp { key, place, radius, beam } }
        }));
        let mut row = Row::default();
        for (number, (rotation, there)) in pictures.into_iter().enumerate() {
            let (camera, view) = cameras(rotation, Vec3::new(10.0, 20.0, 30.0), &frustum);
            // Some lights are off in some pictures. The sun is the first.
            let is_there = |index: &usize| *index == 0 || there >> index & 1 == 1;
            let in_list: Vec<_> = (1..=lamps.len()).filter(is_there).map(|index| &originals[index - 1].light).collect();
            let addresses: Vec<_> = in_list.iter().map(|light| light.address()).collect();
            look_for(&game, &camera, &addresses, number == 0, Some((&theirs, sun_place, sun_strength)));
            let shown: Vec<_> = (0..lights.len()).filter(is_there)
                .filter_map(|index| Some((index, lights[index].shown(&view, &look)?))).collect();
            // With more, the game gives them no place but draws them, which ours does not.
            prop_assume!(shown.len() <= MOST);
            row.arrange(shown.iter().map(|&(index, _)| &lights[index]));
            for (index, Shown { place, depth, .. }) in shown {
                let (ours, _) = row.find(&lights[index]).unwrap();
                // SAFETY: a number.
                let sun_index = || unsafe { game.global::<u32>(SUN_INDEX).read() };
                let original = if index == 0 { sun_index() } else { originals[index - 1].light.get(0x16c) };
                prop_assert_eq!(ours, original as usize, "the place of light {}", index);
                // SAFETY: the list has 16 of these.
                let original = unsafe { game.global::<[f32; 4]>(PLACES).add(ours).read() };
                // What is far beside the picture is nearly beside the camera, where small differences grow.
                let scale = place.abs().max_element().max(1.0).powi(2);
                let ours = [place.x, 1.0 - place.y, depth];
                let same = ours.iter().zip(original).all(|(ours, original)| (ours - original).abs() <= scale * 1e-4);
                prop_assert!(same, "{ours:?} is not {original:?}");
            }
        }
    }

    /// The constants for a picture of a flare.
    #[test]
    #[ignore = "needs the game's executable"]
    fn sprites_look_the_same(
        (rotation, aside, distance) in (rotation(), place(0.5), 1.0_f32..3000.0),
        lamp in lamp(), flare in flare(), frustum in frustum(),
        (tint, size, position, angular_fade, strength, flags) in
            (color(), [part(), part()], -1.0_f32..2.0, part(), 0.0_f32..4.0, 0_u32..4),
        sun in proptest::option::of((part(), color())),
        (screen, pictures, number) in ([640_u32..4000, 480_u32..2200], 1_usize..8, 0_usize..16),
    ) {
        /// `SetupLensFlare` and `SetupLensFlareSprite` of `BSImagespaceShaderLensFlare`.
        const SET_LIGHT: usize = 0x1428_19560;
        const SET_SPRITE: usize = 0x1428_19b10;
        let theirs = flare_of_game(flare);
        let eye = Vec3::new(100.0, -50.0, 25.0);
        let (camera, view) = cameras(rotation, eye, &frustum);
        // Most lights are before the camera.
        let away = (rotation.x_axis + aside) * distance;
        let lamp = Lamp { place: eye + away, ..lamp };
        let original = Light::new(&lamp, &theirs);
        let mut scene = Memory::new();
        scene.set(0x1f8, original.light.address());
        let card = Card::get();
        let texture = card.image([1; 2], TextureFormat::Rgba8Unorm, &[255; 4]);
        let picture = Sprite {
            texture: texture.create_view(&TextureViewDescriptor::default()),
            tint: tint.to_array(), size, position, angular_fade, strength, habits: Habits::from_bits(flags),
        };
        let ours = Flare { reach: flare[0], color_influence: flare[1], sprites: Vec::new() };
        let Lamp { color, place, radius, beam } = lamp;
        let origin = match sun {
            Some((strength, sky_color)) => Origin::Sun { place: away, strength, sky_color },
            None => Origin::Lamp { key: LampKey(1), place, radius, beam },
        };
        let light = FlareLight { color, flare: &ours, origin };

        let mut corners = [[0.0_f32; 4]; 4];
        let mut pixels = [[0.0_f32; 4]; 4];
        let mut this = Memory::new();
        this.set(0x270, corners.as_mut_ptr());
        this.set(0x280, pixels.as_mut_ptr());
        let mut data = Memory::new();
        data.set(0, tint);
        data.set(0xc, size);
        data.set(0x14, [position, angular_fade, strength]);
        data.set(0x20, flags);
        let no_texture = [0_usize; 2];
        let mut game = game();
        let look: FlareLook = game.settings(0);
        // Ours counts pictures itself.
        let mut row = Row::default();
        (0..pictures).for_each(|_| row.arrange([&light]));
        // SAFETY: the signatures of the functions, and the globals have these types. The stand-ins leave out which textures
        // are bound.
        let is_drawn = unsafe {
            game.replace(0x1428_cd980, nothing as *const c_void);
            game.replace(0x1428_cf2d0, nothing as *const c_void);
            game.global::<usize>(SCENE).write(scene.address());
            game.global::<usize>(SUN_FLARE).write(theirs.address());
            game.global::<Vec3>(SUN_PLACE).write(away);
            game.global::<[u32; 2]>(SCREEN).write(screen);
            game.global::<u32>(PART).write(pictures as u32 % 4);
            if let Some((strength, sky_color)) = sun {
                game.global::<f32>(SUN_STRENGTH).write(strength);
                game.global::<Vec3>(SKY_COLOR).write(sky_color);
            }
            let set_light: unsafe extern "win64" fn(*mut Memory, *const Memory, *const Memory) -> bool =
                game.function(SET_LIGHT);
            let lamp = if sun.is_some() { std::ptr::null() } else { &raw const *original.light };
            let is_drawn = set_light(&raw mut *this, &raw const *camera, lamp);
            if is_drawn {
                let set_sprite: unsafe extern "win64" fn(
                    *mut Memory, *const Memory, *const usize, bool, u32, u32,
                ) = game.function(SET_SPRITE);
                let (seen, number) = (pictures as u32, number as u32);
                set_sprite(&raw mut *this, &raw const *data, no_texture.as_ptr(), sun.is_some(), seen, number);
            }
            game.global::<usize>(SCENE).write(0);
            game.global::<usize>(SUN_FLARE).write(0);
            is_drawn
        };
        let Some(shown) = light.shown(&view, &look) else {
            prop_assert!(!is_drawn);
            return Ok(());
        };
        let aspect = screen[0] as f32 / screen[1] as f32;
        let (_, counts) = row.find(&light).unwrap();
        let ours = sprite(&light, &picture, &shown, &view, aspect, (number, counts));
        if !is_drawn {
            // The game does not draw at all what is outside of its beam.
            prop_assert!(ours.pixels[0][..3].iter().all(|&part| part == 0.0), "{ours:?}");
            return Ok(());
        }
        // SAFETY: the game has written both through the pointers in its object.
        let (corners, pixels) = unsafe { ((&raw const corners).read_volatile(), (&raw const pixels).read_volatile()) };
        for (ours, original) in ours.corners.iter().zip(&corners) {
            prop_assert!(ours.iter().zip(original).all(|(ours, original)| (ours - original).abs() < 2e-3),
                "{ours:?} is not {original:?}");
        }
        let [color, number, counts] = ours.pixels;
        // High powers of a cosine: its last digits count 254 times.
        prop_assert!(color.iter().zip(pixels[0]).all(|(ours, original)| (ours - original).abs() < 1e-3),
            "{color:?} is not {:?}", pixels[0]);
        prop_assert!(same(number, &pixels[1]));
        // A third of it is 0.33 or 0.34 in the game.
        prop_assert!(counts.iter().zip(pixels[2]).all(|(ours, original)| (ours - original).abs() < 0.007),
            "{counts:?} is not {:?}", pixels[2]);
        prop_assert!(is_close(counts.iter().sum(), 1.0));
    }
}
