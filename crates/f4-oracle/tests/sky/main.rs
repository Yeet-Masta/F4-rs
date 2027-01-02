//! The sky and the light outside, compared with the game.

mod calendar;
mod course;
mod moment;
mod records;
mod regions;
mod seen;
mod sounds;

use std::ffi::c_void;

use f4_forms::{
    light::AmbientLight,
    sky::Climate,
    weather::{SkyColor, Weather, WeatherFog},
};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_scene::sky::Sky;
use glam::{Vec2, Vec3};
use proptest::prelude::*;

/// Fields of the game's `Sky`.
const COLORS: usize = 0xa8;
const FOG: usize = 0x328;
const AMBIENT: usize = 0x3b8;
/// The direction of the light in a `NiDirectionalLight`.
const DIRECTION: usize = 0x30;

/// The game's sky at an hour. It reads the climate and the weather, which come with it.
fn original_sky(sky: &Sky<'_>) -> [Box<Memory>; 3] {
    const MODE: usize = 0x36c;
    const OUTSIDE: u32 = 3;
    const HOUR: usize = 0x358;
    /// How much of the change to this weather is over.
    const CHANGE: usize = 0x360;
    const FLAGS: usize = 0x394;
    /// The times of the climate are new.
    const NEW_TIMES: u32 = 0x7e00;
    let Sky { weather, climate, hour, .. } = *sky;
    let mut original_climate = Memory::new();
    original_climate.set(0x80, [climate.sunrise, climate.sunset]);
    let mut original_weather = Memory::new();
    let [day, night] = &weather.fog;
    let both = |value: fn(&WeatherFog) -> f32| [value(day), value(night)];
    original_weather.set(0xa70, weather.numbers.sun_glare);
    original_weather.set(0xa80, [day.distance, night.distance]);
    original_weather.set(0xa90, [both(|fog| fog.power), both(|fog| fog.limit)]);
    original_weather.set(0xaa0, [day.border, night.border]);
    original_weather.set(0xab0, both(|fog| fog.high_density));
    original_weather.set(0xab8, [day.far_border, night.far_border]);
    original_weather.set(0xac8, weather.colors);
    original_weather.set(0xd28, weather.fog_color_scales);
    for (time, ambient) in weather.ambient.iter().enumerate() {
        original_weather.set(0xe78 + time * 0x20, ambient.colors);
    }
    let mut object = Memory::new();
    object.set(0x40, original_climate.address());
    object.set(0x48, original_weather.address());
    object.set(HOUR, hour);
    object.set(CHANGE, 1.0_f32);
    object.set(MODE, OUTSIDE);
    object.set(FLAGS, NEW_TIMES);
    [object, original_climate, original_weather]
}

/// The light of the game's sun under this sky, which gets its colors.
fn original_light(game: &mut Game, object: &mut Memory) -> Box<Memory> {
    /// Whether there is a world far away. The fog would end where the camera sees no farther without one.
    const HAS_FAR_WORLD: usize = 0x1437497f1;
    let functions = [nothing as *const c_void; 0x60];
    let [mut node, mut light, mut sun] = [(); 3].map(|()| Memory::new());
    for object in [&mut node, &mut light, &mut sun] {
        object.set(0, functions.as_ptr());
    }
    for place in [0x8, 0x10, 0x18, 0x20, 0x28, 0x30] {
        sun.set(place, node.address());
    }
    sun.set(0x38, [light.address(); 2]);
    object.set(0x80, sun.address());
    // SAFETY: the signatures of `UpdateColors`, `UpdateFog` and `Sun::Update`. The objects have all that they read.
    unsafe {
        game.global::<bool>(HAS_FAR_WORLD).write(true);
        // Moves what is seen of the sun.
        game.replace(0x140658cd0, nothing as *const c_void);
        for address in [0x14064ea90, 0x14064f950] {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(address)(object);
        }
        let update: unsafe extern "win64" fn(*mut Memory, *mut Memory, f32) = game.function(0x14065a8d0);
        update(&raw mut *sun, object, 0.0);
    }
    light
}

fn color() -> impl Strategy<Value = [u8; 4]> {
    prop_oneof![Just([0; 4]), Just([255; 4]), any::<[u8; 4]>()]
}

prop_compose! {
    fn fog()(
        distance in prop::array::uniform2(-1e4_f32..2e5),
        [power, limit, high_density] in prop::array::uniform3(0.0_f32..4.0),
        borders in prop::array::uniform2(prop::array::uniform2(-1e4_f32..2e4)),
    ) -> WeatherFog {
        WeatherFog { distance, power, limit, border: borders[0], far_border: borders[1], high_density }
    }
}

prop_compose! {
    fn weather()(
        colors in prop::collection::vec(prop::array::uniform8(color()), SkyColor::COUNT),
        scales in prop::array::uniform4(prop::array::uniform8(0.0_f32..4.0)),
        fog in prop::array::uniform2(fog()),
        ambient in prop::collection::vec(prop::array::uniform6(color()), 8),
        sun_glare: u8,
    ) -> Weather {
        let mut weather = Weather::default();
        weather.colors = colors.try_into().unwrap();
        weather.fog_color_scales = scales;
        weather.fog = fog;
        weather.numbers.sun_glare = sun_glare;
        for (time, colors) in weather.ambient.iter_mut().zip(ambient) {
            let [a, b, c, d, e, f] = colors;
            *time = AmbientLight { colors: [[a, b], [c, d], [e, f]], ..AmbientLight::default() };
        }
        weather
    }
}

fn climate() -> impl Strategy<Value = Climate> {
    /// The end of the day, in 10 minutes.
    const MIDNIGHT: u8 = 24 * 6;
    let any = (0_u8..50, 1_u8..20, 1_u8..14, prop_oneof![Just(0), 0_u8..60]);
    // Without any time between two days, and others. The sun rises and sets in this order.
    prop_oneof![9 => any, 1 => Just((8, 3, 5, 0))].prop_map(|(begin, rising, setting, left)| {
        let sunrise = [begin, begin + rising];
        let sunset = [MIDNIGHT - left - setting, MIDNIGHT - left];
        Climate { sunrise, sunset, ..Climate::default() }
    })
}

/// Whether it is the very moment in which the sun starts to appear or is gone. For the game, all of it is there then.
fn is_edge(sky: &Sky<'_>) -> bool {
    let is_gone = |later| Sky { hour: sky.hour + later, ..*sky }.sun().glare == 0.0;
    is_gone(0.0) && is_gone(-0.01) != is_gone(0.01)
}

/// Whether it is the very moment at which one day ends and the next begins without a night between them. The game divides
/// 0 by 0 then, and the sun is right above.
fn is_between_days(sky: &Sky<'_>) -> bool {
    // The day can also end at midnight, where the hours begin again.
    let has_sun = |later| Sky { hour: (sky.hour + later) % 24.0, ..*sky }.sun().direction != Vec3::ZERO;
    let is_now = sky.sun().direction == Vec3::ZERO;
    is_now && has_sun(0.01)
}

/// Any hour, in steps that some of the edges of twilights are on.
fn hour() -> impl Strategy<Value = f32> {
    (0_u16..=24 * 24).prop_map(|part| f32::from(part) / 24.0)
}

/// Compares the light outside with that of the game under the same sky.
fn compare_light(game: &mut Game, sky: &Sky<'_>, theirs: &mut Memory) {
    const COLORS_OF_FOG: [SkyColor; 4] =
        [SkyColor::FogNear, SkyColor::HighFogNear, SkyColor::FogFar, SkyColor::HighFogFar];
    /// How visible the glare of the sun is.
    const GLARE: usize = 0x146722d2c;
    let light = original_light(game, theirs);
    // SAFETY: the number is part of the game.
    let glare = unsafe { game.global::<f32>(GLARE).read() };
    let is_close = |ours: Vec3, theirs: Vec3| ours.abs_diff_eq(theirs, 1e-4);

    let sun = sky.sun();
    let is_same = (sun.glare - glare).abs() < 1e-5 || is_edge(sky) && glare == 1.0;
    assert!(is_same, "{} {glare}", sun.glare);
    // Its rows are the columns of ours, and the first one is where the light goes.
    let rows: [[f32; 4]; 3] = light.get(DIRECTION);
    let direction = Vec3::from(rows[0].first_chunk::<3>().copied().unwrap());
    let is_same = is_close(sun.direction, direction) || is_between_days(sky) && direction == Vec3::NEG_Z;
    assert!(is_same, "{} {direction} {rows:?}", sun.direction);
    let colors: [Vec3; SkyColor::COUNT] = theirs.get(COLORS);
    assert!(is_close(sun.color, colors[SkyColor::Sunlight as usize]), "{} {colors:?}", sun.color);
    let on_effects = colors[SkyColor::EffectLighting as usize];
    assert!(is_close(sun.effect_color, on_effects), "{} {on_effects}", sun.effect_color);
    for which in [SkyColor::SkyUpper, SkyColor::Horizon] {
        assert!(is_close(sky.color(which), colors[which as usize]), "{which:?}");
    }
    let ambient: [[Vec3; 2]; 3] = theirs.get(AMBIENT);
    for (ours, theirs) in sky.ambient().sides.as_flattened().iter().zip(ambient.as_flattened()) {
        assert!(is_close(*ours, *theirs), "{ours} {theirs}");
    }

    let fog = sky.fog();
    let ours = [fog.near_low, fog.near_high, fog.far_low, fog.far_high];
    for (ours, which) in ours.into_iter().zip(COLORS_OF_FOG) {
        assert!(ours.abs_diff_eq(colors[which as usize], 5e-4), "{which:?}: {ours} {}", colors[which as usize]);
    }
    let distances: [Vec2; 4] = theirs.get(FOG);
    let [power, limit, high_density] = theirs.get::<[f32; 3]>(0x34c);
    let ours =
        [fog.range, fog.near_height, fog.far_height, Vec2::new(fog.power, fog.limit), Vec2::splat(fog.high_density)];
    let theirs = [distances[0], distances[2], distances[3], Vec2::new(power, limit), Vec2::splat(high_density)];
    for (ours, theirs) in ours.into_iter().zip(theirs) {
        assert!(ours.abs_diff_eq(theirs, theirs.abs().max_element().max(1.0) * 1e-3), "{ours} {theirs}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn random_skies_are_the_same(weather in weather().boxed(), climate in climate(), hour in hour()) {
        let sky = Sky::new(&weather, &climate, hour);
        let [mut original, _climate, _weather] = original_sky(&sky);
        compare_light(&mut game(), &sky, &mut original);
    }
}
