//! What shaders know about grass, wind and distant land, compared with the game.

use std::{ffi::c_void, ptr};

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::{plugin::Header, shader::Shader};
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Plugin, Slot},
    weather::WeatherNumbers,
};
use f4_oracle::{
    game::{Game, game},
    shading::{Level, MAP, Memory, SIZE, constants, is_close, map, nothing},
};
use f4_render::{
    Features, View,
    distant::{Shine, Surroundings},
    geometry_pass::Technique,
    grass::{Breeze, Walker, Wind, vertex_geometry},
};
use f4_world::weather::{self, Course, Gusts, WindSettings};
use glam::{Mat3, Quat, Vec2, Vec3};
use proptest::prelude::*;

/// Where the game's state for drawing has the place of the camera.
const CAMERA: usize = 0x1b70 + 0x6b0;
/// The table of virtual functions of `BSGrassShaderProperty`.
const GRASS_PROPERTY: usize = 0x143095b98;
const SHAPE: usize = 0x142e16ae8;
const ANGLE: usize = 0x1467_21ad4;
const LEAST_SPEED: usize = 0x1467_21ad8;
const MOST_SPEED: usize = 0x1438c5098;
const FREQUENCY: usize = 0x1438c509c;

fn camera() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-1.5e5_f32..1.5e5).prop_map(Vec3::from)
}

fn breeze() -> impl Strategy<Value = Breeze> {
    let wind = (0.0_f32..6.25, prop::array::uniform2(0.0_f32..1.5), 0.5_f32..4.0);
    let wind = wind.prop_map(|(angle, speeds, frequency)| Wind { angle, speeds, frequency });
    let walker = (prop::array::uniform2(-1e5_f32..1e5), 0.0_f32..2.0, -1.0_f32..200.0);
    let walker = walker.prop_map(|(place, strength, size)| Walker { place: place.into(), strength, size });
    let times = (0.0_f32..1e5, 0.0_f32..0.125);
    (wind, times, 0.0_f32..7000.0, 0.0_f32..2000.0, prop::array::uniform4(walker)).prop_map(
        |(wind, (before, passed), start, range, walkers)| Breeze {
            wind,
            seconds: [before, before + passed],
            fade: start..start + range,
            walkers,
        },
    )
}

/// What `BSDFPrePassShader::SetupGeometry` writes for the corners of a sort of grass.
fn original_grass(
    game: &Game,
    shader: &Shader<'_>,
    (technique, features): (Technique, Features),
    origin: Vec2,
    wave_period: f32,
    (breeze, camera): (&Breeze, Vec3),
) -> Vec<f32> {
    const SCENE: usize = 0x1467_21b70;
    const SECONDS: usize = 0x1467_21bac;
    const WALKERS: usize = 0x1467_21a70;
    const SET_FADE: usize = 0x1_4282_5830;
    const SET_UP: usize = 0x142863c20;
    /// As the game has the parts of a turn.
    #[expect(clippy::approx_constant, reason = "the original has only these digits")]
    const TURNS: f32 = 6.28318 / 600.0;

    let [mut material, mut property, mut geometry, mut pass, mut alpha] = [(); 5].map(|()| Memory::new());
    let functions = [nothing as *const c_void; 8];
    material.set(0, functions.as_ptr());
    let own_light = Vec3::ZERO;
    let [before, now] = breeze.seconds;
    property.set(0, GRASS_PROPERTY);
    property.set(0x28, 1.0_f32);
    property.set(0x30, features.bits());
    property.set(0x58, material.address());
    property.set(0xb8, &raw const own_light);
    property.set(0xc8, 1.0_f32);
    property.set(0xf4, wave_period);
    property.set(0xf8, before * TURNS * wave_period);
    alpha.set(0x28, 0_u16);
    let place = Transform { translation: origin.extend(0.0), ..Transform::IDENTITY };
    geometry.set(0, SHAPE);
    geometry.set_transform(0x70, &place);
    geometry.set_transform(0xc0, &place);
    geometry.set(0x130, alpha.address());
    geometry.set(0x138, property.address());
    geometry.set(0x158, 10_u8);
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x48, technique.bits());
    let mut state = Memory::new();
    state.set(CAMERA, camera);
    let scene = Memory::new();
    // SAFETY: the types of the globals and the signature of `SetFadeParameters`, and the objects have all that
    // `SetupGeometry` reads. The test holds the game's lock.
    unsafe {
        game.global::<*const Memory>(SCENE).write(&raw const *scene);
        game.global::<f32>(SECONDS).write(now);
        game.global::<f32>(ANGLE).write(breeze.wind.angle);
        game.global::<f32>(LEAST_SPEED).write(breeze.wind.speeds[0]);
        game.global::<f32>(MOST_SPEED).write(breeze.wind.speeds[1]);
        game.global::<f32>(FREQUENCY).write(breeze.wind.frequency);
        let walkers = breeze.walkers.map(|Walker { place, strength, size }| [place.x, place.y, strength, size]);
        game.global::<[[f32; 4]; 4]>(WALKERS).write(walkers);
        let set_fade: unsafe extern "win64" fn(f32, f32, f32, f32) = game.function(SET_FADE);
        set_fade(0.0, 0.0, breeze.fade.start, breeze.fade.end);
        let [vertex, _] = constants(game, (SET_UP, Level::Geometry), shader, technique.bits(), &pass, state);
        game.global::<*const Memory>(SCENE).write(ptr::null());
        vertex
    }
}

/// A shader for corners of grass with constants in these places.
fn shader(places: &[(usize, u8)], buffer: usize) -> Shader<'static> {
    let mut constants = [0xff; 32];
    for &(constant, place) in places {
        constants[constant] = place;
    }
    let mut buffers = [0; 4];
    buffers[buffer] = (SIZE / 4) as u8;
    Shader { number: 0, input: 0, constants, buffers, code: &[] }
}

/// Stands for `BSShader::BeginTechnique`, which takes the shaders for a number. They are there.
unsafe extern "win64" fn begin() -> bool {
    true
}

/// What `BSDFPrePassShader::SetupTechnique` writes for distant land, for corners and for pixels.
fn original_land(surroundings: &Surroundings, shaders: [&Shader<'_>; 2]) -> [Vec<f32>; 2] {
    const SCENE: usize = 0x1467_21b70;
    const BEGIN: usize = 0x142891db0;
    const SET_UP: usize = 0x142862000;
    const SET_LOADED: usize = 0x1427d6ef0;
    const SMOOTHNESS: usize = 0x1438c95a0;
    const SPECULAR_SCALE: usize = 0x1438c95b8;
    const SHADERS: [usize; 2] = [0x1467_32e10, 0x1467_32e28];
    const CONTEXT: usize = 0xb18;
    const STATE: usize = 0xb20;
    /// Where the state has the buffers of each size for a technique, for corners and for pixels.
    const BUFFERS: [usize; 2] = [0x10f0, 0x15e0];

    let mut numbers = [(); 2].map(|()| vec![0.0_f32; SIZE]);
    let [this, scene, mut state, mut vertex, mut pixel] = [(); 5].map(|()| Memory::new());
    state.set(CAMERA, surroundings.camera);
    for (place, numbers) in BUFFERS.into_iter().zip(&mut numbers) {
        state.set(place + SIZE / 4 * 8, numbers.as_mut_ptr());
    }
    vertex.set(0x18, SIZE as u32 / 4);
    vertex.set(0x68, shaders[0].constants);
    pixel.set(0x10, SIZE as u32 / 4);
    pixel.set(0x58, shaders[1].constants);
    let mut functions = [nothing as *const c_void; 128];
    functions[MAP] = map as *const c_void;
    let device = [functions.as_ptr()];
    // The south is at the bottom of a `RECT`, which has whole numbers.
    let [low, high] = surroundings.loaded.unwrap_or_default();
    let loaded = [low.x, high.y, high.x, low.y].map(|side| side as i32);
    let mut game = game();
    // SAFETY: the signatures of the functions and the types of the globals, and the objects have all that is read.
    unsafe {
        game.replace(BEGIN, begin as *const c_void);
        let set_loaded: unsafe extern "win64" fn(*const [i32; 4]) = game.function(SET_LOADED);
        set_loaded(&raw const loaded);
        game.global::<f32>(SMOOTHNESS).write(surroundings.shine.smoothness);
        game.global::<f32>(SPECULAR_SCALE).write(surroundings.shine.specular_scale);
        game.thread_local::<*const *const *const c_void>(CONTEXT).write(device.as_ptr());
        game.thread_local::<*const Memory>(STATE).write(&raw const *state);
        game.global::<*const Memory>(SCENE).write(&raw const *scene);
        for (address, shader) in SHADERS.into_iter().zip([&vertex, &pixel]) {
            game.global::<*const Memory>(address).write(&raw const **shader);
        }
        let set_up: unsafe extern "win64" fn(*const Memory, u32) -> bool = game.function(SET_UP);
        assert!(set_up(&raw const *this, (Technique::DISTANT_LAND | Technique::TEXTURE).bits()));
        for address in SHADERS.into_iter().chain([SCENE]) {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        game.global::<f32>(SMOOTHNESS).write(Shine::default().smoothness);
        game.global::<f32>(SPECULAR_SCALE).write(Shine::default().specular_scale);
        game.thread_local::<*const c_void>(CONTEXT).write(ptr::null());
        game.thread_local::<*const c_void>(STATE).write(ptr::null());
    }
    numbers
}

/// The wind of a weather in a plugin that has nothing else.
fn our_wind(weather: &WeatherNumbers) -> Wind {
    const WEATHER: FormId = FormId(0x800);
    const SIZE: usize = 20;
    let part = |tag: &[u8; 4], size: usize, id: u32| {
        let numbers = [size as u32, 0, id, 0, 131].map(u32::to_le_bytes);
        [tag, numbers.as_flattened()].concat()
    };
    let mut numbers = [0; SIZE];
    numbers[0] = weather.wind_speed;
    numbers[SIZE - 3..].copy_from_slice(&[weather.wind_direction, 0, weather.wind_turbulence]);
    let field = [&b"DATA"[..], &(SIZE as u16).to_le_bytes(), &numbers].concat();
    let record = [part(b"WTHR", field.len(), WEATHER.0), field].concat();
    let label = u32::from_le_bytes(*b"WTHR");
    let head = [record.len() as u32 + 24, label, 0, 0, 0].map(u32::to_le_bytes);
    let contents = [part(b"TES4", 0, 0), b"GRUP".to_vec(), head.as_flattened().to_vec(), record].concat();
    let plugin =
        Plugin { name: "a.esm".to_owned(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &contents, None).unwrap();

    let course = Course { weather: Some(Link::new(WEATHER)), is_new: true, ..Course::default() };
    let mut wind = weather::Wind::default();
    wind.go_on(&course, &forms, &mut Random::new(1));
    let Gusts { frequency, weakest, strongest } = wind.gusts(&WindSettings::default());
    Wind { angle: wind.angle, speeds: [weakest, strongest], frequency }
}

/// What `Sky::UpdateWind` makes of a weather whose wind always has the same direction.
fn original_wind(weather: &WeatherNumbers) -> Wind {
    const UPDATE: usize = 0x140650190;
    const SAVING: usize = 0x1_45a7_3360;
    const HAS_CHANGED: u32 = 1;
    const SHOWS_SKY: u32 = 3;
    let [mut sky, mut form, saving] = [(); 3].map(|()| Memory::new());
    form.set(0xa6c, weather.wind_speed);
    form.set(0xa7d, [weather.wind_direction, 0, weather.wind_turbulence]);
    sky.set(0x48, form.address());
    sky.set(0x31c, [-1.0_f32; 3]);
    sky.set(0x360, 1.0_f32);
    sky.set(0x36c, SHOWS_SKY);
    sky.set(0x394, HAS_CHANGED);
    let game = game();
    // SAFETY: the signature of the function and the types of the globals, and the objects have all that it reads.
    unsafe {
        let before = game.global::<usize>(SAVING).replace(saving.address());
        game.function::<unsafe extern "win64" fn(*mut Memory)>(UPDATE)(&raw mut *sky);
        game.global::<usize>(SAVING).write(before);
        let read = |address| game.global::<f32>(address).read();
        Wind { angle: read(ANGLE), speeds: [LEAST_SPEED, MOST_SPEED].map(read), frequency: read(FREQUENCY) }
    }
}

fn check(ours: &[f32], theirs: &[f32]) -> Result<(), TestCaseError> {
    for (place, (&ours, &theirs)) in ours.iter().zip(theirs).enumerate() {
        prop_assert!(is_close(ours, theirs), "at {place}: {ours} and {theirs}");
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn grass_gets_the_same_numbers(
        breeze in breeze(),
        camera in camera(),
        origin in prop::array::uniform2(-3_i32..=3),
        wave_period in 0.0_f32..50.0,
        [is_uniform, moves, is_tree] in any::<[bool; 3]>(),
    ) {
        let mut technique = Technique::GRASS | Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS;
        technique.set(Technique::VERTEX_COLORS, moves);
        technique.set(Technique::WIND, is_tree);
        let mut features = Features::empty();
        features.set(Features::GRASS_UNIFORM_SCALE, is_uniform);
        let origin = Vec2::from(origin.map(|place| (place * 0xc000) as f32));
        // The game's own shaders have all of these if they have the one for the wind.
        let places: &[_] = match (moves, is_tree) {
            (true, true) => &[(1, 0), (2, 16), (15, 32), (18, 36), (24, 40), (16, 56), (17, 60), (7, 64)],
            (true, false) => &[(1, 0), (2, 16), (15, 32), (18, 36), (24, 40), (16, 56), (17, 60)],
            (false, _) => &[(1, 0), (2, 16), (15, 32), (24, 40)],
        };
        let shader = shader(places, 2);
        let ours = vertex_geometry(&shader, (technique, features), origin, wave_period, &breeze, camera);
        let theirs = original_grass(&game(), &shader, (technique, features), origin, wave_period, (&breeze, camera));
        check(&ours, &theirs)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn distant_land_gets_the_same_numbers(
        camera in camera(),
        loaded in prop::option::of((prop::array::uniform2(-60_i32..60), 1_i32..12)),
        smoothness in 0.0_f32..1.0,
        specular_scale in 0.0_f32..1.0,
    ) {
        const CELL: f32 = 4096.0;
        let loaded = loaded.map(|(first, size)| [0, size].map(|more| Vec2::from(first.map(|cell| (cell + more) as f32)) * CELL));
        let surroundings = Surroundings { loaded, camera, shine: Shine { smoothness, specular_scale } };
        let [vertex, pixel] = [shader(&[(6, 8)], 0), shader(&[(6, 0), (18, 12)], 0)];
        let theirs = original_land(&surroundings, [&vertex, &pixel]);
        check(&surroundings.of_corners(&vertex), &theirs[0])?;
        check(&surroundings.of_pixels(&pixel), &theirs[1])?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn weather_has_the_same_gusts(wind_speed: u8, wind_direction: u8, wind_turbulence: u8) {
        let weather = WeatherNumbers { wind_speed, wind_direction, wind_turbulence, ..WeatherNumbers::default() };
        let [ours, theirs] = [our_wind(&weather), original_wind(&weather)];
        let numbers = |wind: Wind| [wind.angle, wind.speeds[0], wind.speeds[1], wind.frequency];
        check(&numbers(ours), &numbers(theirs))?;
    }
}

/// A camera that looks anywhere.
pub fn any_view() -> impl Strategy<Value = View> {
    let turn = prop::array::uniform4(-1.0_f32..1.0)
        .prop_filter("it is no direction", |turn| turn.iter().map(|part| part * part).sum::<f32>() > 0.01);
    (turn, camera()).prop_map(|(turn, translation)| {
        let rotation = Mat3::from_quat(Quat::from_array(turn).normalize());
        let frustum =
            Frustum { left: -0.8, right: 0.8, top: 0.5, bottom: -0.5, near: 5.0, far: 353_840.0, orthographic: false };
        View::new(&Transform { rotation, translation, scale: 1.0 }, &frustum)
    })
}
