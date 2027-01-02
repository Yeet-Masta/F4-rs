//! What one sees in the sky: the sun, clouds and stars.

use std::{array, ffi::c_void};

use f4_forms::weather::{CloudLayer, SkyColor, Weather};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_render::sky_pass::Look;
use f4_scene::sky::{Drift, Sky};
use glam::{Mat3, Vec2, Vec3, Vec4};
use proptest::prelude::*;

use super::{climate, color, hour, original_sky, weather};

/// The layers that the game's mesh for clouds has.
const LAYERS: usize = 16;
/// A day for which the stars are turned.
static mut DAYS: u32 = 0;

/// Stands for `Calendar::GetDaysPassed`.
unsafe extern "win64" fn days_passed() -> u32 {
    // SAFETY: the test sets it while it holds the lock of the game, and the game calls this from the same thread.
    unsafe { DAYS }
}

/// What the game's objects in the sky know after their updates.
struct Seen {
    /// The colors of the sky itself, from its horizon up.
    dome: [Vec4; 3],
    /// The colors of the sun and its glare, with how much one sees of them.
    sun: [Vec4; 2],
    sun_place: Vec3,
    /// The same for the layers of clouds, and how far they have moved.
    clouds: [(Vec4, Vec2); LAYERS],
    /// How much one sees of the stars, and the rows of how they are turned.
    stars: (f32, [[f32; 4]; 3]),
}

fn original(game: &mut Game, object: &mut Memory, days: u32, seconds: f32) -> Seen {
    const OFFSETS: usize = 0x1467_32a10;
    const DOME_COLORS: usize = 0x1467_329d8;
    /// In a `NiAVObject`.
    const ROTATION: usize = 0x30;
    const PLACE: usize = 0x60;
    const FLAGS: usize = 0x108;
    const IS_COMPLETE: u32 = 0x20;
    const PROPERTY: usize = 0x138;
    /// In a `BSSkyShaderProperty`.
    const COLOR: usize = 0x70;

    let functions = [nothing as *const c_void; 0x60];
    let [mut node, mut geometry, mut glare, mut property, mut of_glare] = [(); 5].map(|()| Memory::new());
    let [mut layer, mut dome, mut sun, mut layers, mut stars] = [(); 5].map(|()| Memory::new());
    for object in [&mut node, &mut geometry, &mut glare, &mut dome, &mut sun, &mut layers, &mut stars, &mut layer] {
        object.set(0, functions.as_ptr());
    }
    node.set(FLAGS, IS_COMPLETE);
    for (place, object) in [(0x8, &node), (0x10, &node), (0x18, &node), (0x20, &geometry), (0x28, &geometry)] {
        sun.set(place, object.address());
    }
    sun.set(0x30, glare.address());
    sun.set(0x38, [node.address(); 2]);
    layers.set(0x10, [layer.address(); LAYERS]);
    layers.set(0x510, LAYERS as u16);
    dome.set(0x10, node.address());
    stars.set(0x8, node.address());
    let mut of_stars = Memory::new();
    of_stars.set(0, functions.as_ptr());
    stars.set(0x10, of_stars.address());
    object.set(0x80, sun.address());
    object.set(0x88, layers.address());

    // SAFETY: the signatures of the constructor of `BSSkyShaderProperty`, of `UpdateColors` and of the updates of the
    // dome, the sun, the clouds and the stars. What is replaced gets the fog, moves the sky, loads a texture, and asks for the day.
    let (offsets, dome) = unsafe {
        (&raw mut DAYS).write(days);
        game.replace(0x1427d61d0, nothing as *const c_void);
        game.replace(0x140658cd0, nothing as *const c_void);
        game.replace(0x141c979c0, nothing as *const c_void);
        game.replace(0x140d1db00, days_passed as *const c_void);
        game.global::<[Vec2; 32]>(OFFSETS).write([Vec2::ZERO; 32]);
        let new: unsafe extern "win64" fn(*mut Memory) = game.function(0x14287c260);
        for (property, geometry) in [(&mut property, &mut geometry), (&mut of_glare, &mut glare)] {
            new(&raw mut **property);
            geometry.set(PROPERTY, property.address());
        }
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x14064ea90)(object);
        for (address, updated) in
            [(0x140644bd0, &mut dome), (0x14065a8d0, &mut sun), (0x140645e20, &mut layers), (0x140658fd0, &mut stars)]
        {
            let update: unsafe extern "win64" fn(*mut Memory, *mut Memory, f32) = game.function(address);
            update(&raw mut **updated, object, seconds);
        }
        (game.global::<[Vec2; 32]>(OFFSETS).read(), game.global::<[Vec4; 3]>(DOME_COLORS).read_unaligned())
    };
    let colors: [Vec3; LAYERS] = layers.get(0x310);
    let alphas: [f32; LAYERS] = layers.get(0x490);
    Seen {
        dome,
        sun: [&property, &of_glare].map(|property| property.get(COLOR)),
        sun_place: node.get(PLACE),
        clouds: array::from_fn(|layer| (colors[layer].extend(alphas[layer]), offsets[layer])),
        stars: (stars.get(0x18), of_stars.get(ROTATION)),
    }
}

/// The game's sky with the clouds of a weather that does not change.
fn original_clouds(sky: &Sky<'_>) -> [Box<Memory>; 3] {
    let [object, climate, mut of_weather] = original_sky(sky);
    let clouds = &sky.weather.clouds;
    of_weather.set(0x228, array::from_fn::<u8, 32, _>(|layer| clouds[layer].speed[1]));
    of_weather.set(0x248, array::from_fn::<u8, 32, _>(|layer| clouds[layer].speed[0]));
    of_weather.set(0x268, array::from_fn::<_, 32, _>(|layer| clouds[layer].colors));
    of_weather.set(0x668, array::from_fn::<_, 32, _>(|layer| clouds[layer].alphas));
    of_weather.set(0xdf0, sky.weather.cloud_count);
    [object, climate, of_weather]
}

/// A weather in which all layers of clouds are there.
fn cloudy() -> impl Strategy<Value = Weather> {
    let layer = (any::<[u8; 2]>(), prop::array::uniform8(color()), prop::array::uniform8(0.015625_f32..1.0));
    let layer = layer.prop_map(|(speed, colors, alphas)| CloudLayer {
        texture: Some("clouds.dds".to_owned()),
        speed,
        colors,
        alphas,
    });
    (weather(), prop::collection::vec(layer, 32), 1_u32..=32).prop_map(|(mut weather, clouds, cloud_count)| {
        weather.clouds = clouds;
        weather.cloud_count = cloud_count;
        weather
    })
}

/// Sets the days that are over, for everything in the game that asks for them.
pub fn set_days(days: u32) {
    // SAFETY: as for `days_passed`.
    unsafe { (&raw mut DAYS).write(days) };
}

/// Compares what one sees in the sky with the game, whose clouds have moved as `drift` says. Gives how much one sees of the
/// stars.
pub fn compare(game: &mut Game, sky: &Sky<'_>, object: &mut Memory, days: u32, seconds: f32, drift: &Drift) -> f32 {
    let theirs = original(game, object, days, seconds);
    let is_close = |ours: Vec4, theirs: Vec4| ours.abs_diff_eq(theirs, 1e-4);
    // Nothing is there if one sees nothing of it.
    let is_same =
        |ours: Option<Look>, theirs: Vec4| ours.map_or(theirs.w <= 0.0, |ours| is_close(ours.colors[0], theirs));

    for (ours, theirs) in sky.dome(1.0).colors.into_iter().zip(theirs.dome) {
        assert!(is_close(ours, theirs), "{ours} {theirs}");
    }
    for (ours, theirs) in [sky.disc(1.0), sky.glare()].into_iter().zip(theirs.sun) {
        assert!(is_same(ours, theirs) || super::is_edge(sky), "{ours:?} {theirs}");
    }
    // Without any night, neither place is a number when the sun is gone.
    if theirs.sun_place.is_finite() {
        assert!(sky.sun_place().abs_diff_eq(theirs.sun_place, 0.01), "{} {}", sky.sun_place(), theirs.sun_place);
    }
    for (layer, (color, offset)) in theirs.clouds.into_iter().enumerate() {
        assert!(drift.offset(layer).abs_diff_eq(offset, 1e-3), "{layer}: {drift:?} {offset}");
        // While the weather changes, there can be two textures, which share the alpha. A layer can also have none.
        let ours = sky.clouds(layer, drift, 1.0);
        let Some((_, first)) = ours.first() else { continue };
        let alpha: f32 = ours.iter().map(|(_, look)| look.colors[0].w).sum();
        assert!(
            first.offset == drift.offset(layer) && first.colors[0].truncate().abs_diff_eq(color.truncate(), 1e-4),
            "{ours:?} {color}"
        );
        let has_both = sky.change.is_none() || ours.len() == 2;
        assert!(!has_both || (alpha - color.w).abs() < 1e-4, "{layer}: {ours:?} {color}");
    }
    let (visible, rows) = theirs.stars;
    let stars = sky.stars(1.0);
    if sky.color(SkyColor::Stars) == Vec3::ZERO {
        // Black stars are not shown.
        assert!(stars.is_none(), "{stars:?}");
    } else {
        let ours = stars.map_or(0.0, |stars| stars.colors[0].w);
        assert!((ours - visible).abs() < 1e-4, "{stars:?} {visible}");
    }
    if stars.is_some() {
        // Its rows are the columns of ours.
        let turn = Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]));
        assert!(sky.stars_turn(days).abs_diff_eq(turn, 1e-3), "{} {turn}", sky.stars_turn(days));
    }
    visible
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn what_is_seen_is_the_same(
        weather in cloudy().boxed(),
        climate in climate(),
        hour in hour(),
        days in 0_u32..1000,
        seconds in 0.0_f32..1000.0,
    ) {
        let sky = Sky::new(&weather, &climate, hour);
        let [mut original, _climate, _weather] = original_clouds(&sky);
        let mut drift = Drift::default();
        drift.go_on(&sky, seconds);
        compare(&mut game(), &sky, &mut original, days, seconds, &drift);
    }
}
