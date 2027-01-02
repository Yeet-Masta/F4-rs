//! What one hears of the weather, when it thunders, and how wet all gets.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_forms::{Link, form::FormId};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_world::weather::{Course, Downpour, Falling, Lightning, WetnessSettings, falling, heard};

use super::records::Records;

/// Fields of the game's `Sky`.
const WEATHER: usize = 0x48;
const BEFORE: usize = 0x50;
const PROGRESS: usize = 0x360;
const MODE: usize = 0x36c;
const SOUNDS: usize = 0x370;
const FLASH: usize = 0x378;
const FLAGS: usize = 0x394;
/// The weather is new.
const IS_NEW: u32 = 1;
/// No rain is shown.
const IS_DRY: u32 = 4;
const OUTSIDE: u32 = 3;
/// Where the address of `GetTickCount64` is.
const TICKS: usize = 0x142c17510;
/// A place for the address of what loads saves.
const SAVES: usize = 0x145a73360;

thread_local! {
    /// The numbers of the sounds that the game plays, with their volumes.
    static PLAYED: RefCell<Vec<(u32, f32)>> = const { RefCell::new(Vec::new()) };
    /// The number of the last spell that hit the player.
    static SPELL: RefCell<u32> = const { RefCell::new(0) };
    /// How much falls of the new and of the old weather, and the strength of the last rings on water.
    static FALLING: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static RINGS: RefCell<Option<f32>> = const { RefCell::new(None) };
}

/// Stands for `SkySound::Play`.
unsafe extern "win64" fn play(sound: *const usize, volume: f32) {
    const FORM: usize = 2;
    const NUMBER: usize = 0x14;
    // SAFETY: a sound of the sky has the address of its form there, which is one of `Records`.
    let number = unsafe { *((*sound.add(FORM) + NUMBER) as *const u32) };
    PLAYED.with_borrow_mut(|played| played.push((number, volume)));
}

/// Stands for `TESObjectREFR::QuickRelease`, which lets somebody cast a spell.
extern "win64" fn cast(_: usize, spell: u32) {
    SPELL.set(spell);
}

/// Stands for `GetTickCount64`, so that the game never has to wait for the next thunder.
extern "win64" fn milliseconds() -> u64 {
    1
}

/// Stands for the question whether a sound is there.
extern "win64" fn yes() -> bool {
    true
}

/// Stands for `UpdateParticles`.
extern "win64" fn show_particles(_: usize, density: f32, _: f32, _: f32) {
    FALLING.with_borrow_mut(|falling| falling.push(density));
}

/// Stands for `TESWaterSystem::ToggleWaterRipples`.
unsafe extern "win64" fn show_rings(water: *mut u8, are_shown: bool, strength: f32) {
    // SAFETY: the test gives the water this field.
    unsafe { *water.add(HAS_RINGS) = are_shown.into() };
    RINGS.set(are_shown.then_some(strength));
}

/// Whether there are rings, in the water of the game.
const HAS_RINGS: usize = 0xbf;

/// A change between two weathers of the owner, or one weather alone.
fn change(weathers: &[FormId], random: &mut Random) -> Course {
    let mut one = || Link::new(weathers[random.below(weathers.len() as u32) as usize]);
    let (weather, before) = (one(), one());
    let before = (random.below(5) != 0 && before != weather).then_some(before);
    let progress = if before.is_some() { random.between(0.0, 1.0) } else { 1.0 };
    Course { weather: Some(weather), before, progress, is_new: true, ..Course::default() }
}

/// The game's sky during that change.
fn original_sky(records: &Records, course: &Course) -> Box<Memory> {
    let mut sky = Memory::new();
    for (field, weather) in [(WEATHER, course.weather), (BEFORE, course.before)] {
        sky.set(field, weather.map_or(0, |weather| records.address(weather.id)));
    }
    sky.set(PROGRESS, course.progress);
    sky.set(MODE, OUTSIDE);
    sky.set(FLAGS, IS_NEW);
    sky
}

/// What is heard at a moment in the game, and whether the sky flashes.
fn original_sounds(game: &Game, records: &Records, course: &Course) -> (Vec<(u32, f32)>, bool) {
    const COUNT_OF_THUNDERS: usize = 0x1459db988;
    let mut sky = original_sky(records, course);
    let mut list = [0_usize; 2];
    sky.set(SOUNDS, list.as_mut_ptr());
    // SAFETY: a number of the game, and the signatures of `ActivateWeatherSounds` and `UpdateSound`. The list stays until
    // both are over.
    unsafe {
        game.global::<u8>(COUNT_OF_THUNDERS).write(0);
        if let Some(before) = course.before {
            let add: unsafe extern "win64" fn(*mut Memory, usize) = game.function(0x140654800);
            add(&raw mut *sky, records.address(before.id));
        }
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x140650510)(&raw mut *sky);
    }
    (PLAYED.take(), sky.get::<f32>(FLASH) > 0.0)
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn weathers_sound_the_same() {
    const CHANGES: u32 = 60_000;
    let mut game = game();
    let records = Records::new(&mut game);
    // The game keeps its address, so it stays.
    let saves = &*Box::leak(Memory::new());
    // SAFETY: a place for an address, that of an imported function, and the signatures of what the functions stand for. What
    // does nothing starts, asks for and ends sounds.
    unsafe {
        game.global::<*const c_void>(TICKS).write(milliseconds as *const c_void);
        game.global::<usize>(SAVES).write(saves.address());
        game.replace(0x14064bf20, play as *const c_void);
        game.replace(0x140402290, cast as *const c_void);
        game.replace(0x141ac81f0, yes as *const c_void);
        for address in [0x141ac88c0, 0x141ac8150, 0x141ac8110, 0x141ac9a70, 0x141aca5d0] {
            game.replace(address, nothing as *const c_void);
        }
    }
    let forms = &records.forms;
    let settings: WetnessSettings = game.settings(0);
    let noisy = Records::ids(forms.weathers.iter());
    let noisy: Vec<_> =
        noisy.into_iter().filter(|&id| !forms.weathers.get(id).unwrap().data.sounds.is_empty()).collect();
    let mut plan = Random::new(11);
    let (mut strikes, mut spells) = (0, 0);
    for seed in 1..=CHANGES {
        let course = change(&noisy, &mut plan);
        let mut dice = game.random(seed);
        let struck = Lightning::default().go_on(1, &course, forms, |_| false, &mut dice);
        let (theirs, flashes) = original_sounds(&game, &records, &course);

        let thunder = struck.iter().map(|strike| (strike.sound, strike.volume));
        let ours = heard(&course, forms, &settings).into_iter().chain(thunder);
        let in_order = |sounds: &mut Vec<(u32, f32)>| {
            sounds.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            // At the very same volume, the game plays a sound of both weathers twice.
            sounds.dedup();
        };
        let (mut ours, mut theirs): (Vec<_>, _) = (ours.map(|(sound, volume)| (sound.id.0, volume)).collect(), theirs);
        in_order(&mut ours);
        in_order(&mut theirs);
        assert_eq!(ours, theirs, "{course:?}");
        assert_eq!(!struck.is_empty(), flashes, "{course:?}");
        let spell = struck.iter().rev().find_map(|strike| strike.spell).map_or(0, |spell| spell.id.0);
        assert_eq!(spell & 0xff_ffff, SPELL.replace(0) & 0xff_ffff, "{course:?}");
        strikes += struck.len();
        spells += usize::from(spell != 0);
    }
    assert!(strikes > 50 && spells > 0, "{strikes} strikes, {spells} of them with a spell");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn rain_makes_the_world_as_wet() {
    const CHANGES: u32 = 4_000;
    /// Where the game has the scene and the water, and the scene how wet it is and how strong the rain is.
    const SCENE: usize = 0x146721b70;
    const WATER: usize = 0x1458d0ab0;
    const WETNESS: usize = 0x2f8;
    const SKY: usize = 0x1459db980;
    let mut game = game();
    let records = Records::new(&mut game);
    // The game keeps their addresses, so they stay.
    let [saves, water, scene] = [(); 3].map(|()| &*Box::leak(Memory::new()));
    // SAFETY: places for addresses, and the signatures of what the functions stand for. What does nothing makes the drops,
    // and looks for what rain does not reach and for a texture.
    unsafe {
        game.global::<usize>(SAVES).write(saves.address());
        game.global::<usize>(WATER).write(water.address());
        game.global::<usize>(SCENE).write(scene.address());
        game.replace(0x14064a720, show_particles as *const c_void);
        game.replace(0x1407e0a20, show_rings as *const c_void);
        for address in [0x14038ed20, 0x14064a610, 0x140649090] {
            game.replace(address, nothing as *const c_void);
        }
    }
    let forms = &records.forms;
    let settings: WetnessSettings = game.settings(0);
    let rainy = Records::ids(forms.weathers.iter());
    let (wet, dry): (Vec<_>, Vec<_>) =
        rainy.into_iter().partition(|&id| forms.weathers.get(id).unwrap().data.precipitation.is_some());
    let mut plan = Random::new(3);
    let mut original = Memory::new();
    // SAFETY: the constructor of `Precipitation`.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(0x140649110)(&raw mut *original) };
    let mut downpour = Downpour::default();
    let mut before = None;
    for _ in 0..CHANGES {
        // Half of the weathers are rainy, and the next one begins when the last change is over.
        let from = if plan.below(2) == 0 { &wet } else { &dry };
        let weather = Link::new(from[plan.below(from.len() as u32) as usize]);
        let before = before.replace(weather).filter(|&before| before != weather);
        let mut course = Course { weather: Some(weather), before, is_new: true, ..Course::default() };
        while course.progress < 1.0 || course.is_new {
            let step = plan.between(0.0, 0.3);
            course.progress = if course.before.is_some() { (course.progress + step).min(1.0) } else { 1.0 };
            if course.progress == 1.0 {
                course.before = None;
            }
            let is_hidden = plan.below(20) == 0;
            let seconds = plan.between(0.0, 20.0);
            let mut sky = original_sky(&records, &course);
            sky.set(FLAGS, u32::from(course.is_new) * IS_NEW + u32::from(is_hidden) * IS_DRY);
            // SAFETY: a place for the address of the sky, which gets its own back, and the signature of
            // `Precipitation::Update`.
            unsafe {
                let usual = game.global::<usize>(SKY).replace(sky.address());
                game.function::<unsafe extern "win64" fn(*mut Memory, f32)>(0x140649480)(&raw mut *original, seconds);
                game.global::<usize>(SKY).write(usual);
            }
            downpour.go_on(seconds, &course, is_hidden, forms, &settings);
            let context = (course, is_hidden, seconds);
            let [wetness, rain] = scene.get::<[f32; 2]>(WETNESS);
            assert_eq!([downpour.wetness, downpour.rain], [wetness, rain], "{context:?}");
            assert_eq!(downpour.ripples, RINGS.with_borrow(|rings| *rings), "{context:?}");
            let densities = FALLING.take();
            for ((ours, theirs), weather) in
                falling(&course, forms, &settings).into_iter().zip(densities).zip([course.weather, course.before])
            {
                // What does not fall has no drops in the game, whatever their number is.
                let falls = weather.is_some_and(|weather| forms.get(weather).unwrap().data.precipitation.is_some());
                let ours = ours.map_or(0.0, |Falling { density, .. }| density);
                assert!(is_hidden || !falls || (ours - theirs.min(40.0)).abs() < 1e-5, "{ours} {theirs} {context:?}");
            }
            course.is_new = false;
        }
    }
}
