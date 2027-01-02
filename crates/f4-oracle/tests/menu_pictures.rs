//! What the game works out for the pictures of menus: which part each has, and how old monitors flicker.
//!
//! The pictures of them are in `drawing`.

use std::{ffi::c_void, sync::Mutex};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_render::{
    finish_pass::screens::Monitor,
    menus::{
        monitor::{Habits, OldMonitor},
        part_of,
    },
};
use f4_scene::wind::Noise;
use proptest::prelude::*;

/// Something that disturbs an old monitor, with its two numbers.
#[derive(Clone, Copy, Debug)]
enum Disturbance {
    Burst(f32, f32),
    Shake(f32, f32),
    Roll(f32, f32),
}

fn disturbance() -> impl Strategy<Value = Option<Disturbance>> {
    let numbers = (0.0_f32..2.0, 0.5_f32..20.0);
    prop_oneof![
        20 => Just(None),
        1 => numbers.clone().prop_map(|(strength, fading)| Some(Disturbance::Burst(strength, fading))),
        1 => numbers.clone().prop_map(|(strength, duration)| Some(Disturbance::Shake(strength, duration))),
        1 => numbers.prop_map(|(count, rate)| Some(Disturbance::Roll(count * 2.0, rate))),
    ]
}

/// The numbers of the game's `OldScreenEffectControl`.
type GameMonitor = [f32; 28];

/// Lets the game's own monitor go on.
fn advance_theirs(game: &Game, monitor: &mut GameMonitor, seconds: f32) -> [f32; 4] {
    const SECONDS: usize = 0x1_45b5_b6d4;
    const UPDATE: usize = 0x1_401e_2570;
    // SAFETY: the type of the global, and the signature of `OldScreenEffectControl::Update`.
    unsafe {
        game.global::<f32>(SECONDS).write(seconds);
        game.function::<unsafe extern "win64" fn(*mut GameMonitor)>(UPDATE)(monitor);
    }
    let [_, slip, burst, brightness, bar, ..] = *monitor;
    [slip, burst, brightness, bar]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    #[ignore = "needs the game's executable"]
    fn old_monitors_flicker_the_same(
        seed: u32, frames in prop::collection::vec((disturbance(), 1.0_f32 / 128.0..0.25), 1_000),
    ) {
        const NEW: usize = 0x1_401e_24d0;
        const SEED: usize = 0x1_41b1_2b10;
        const NOISE_IS_READY: usize = 0x1_4609_8fd0;
        /// Where the numbers that settings change begin, and those of disturbances.
        const HABITS: usize = 5;
        const BURST: usize = 17;
        const SHAKEN: usize = 19;
        const ROLL: usize = 22;
        const SHAKE: usize = 23;
        const ROLL_RATE: usize = 25;

        let habits = Habits::default();
        let game = game();
        let mut theirs: GameMonitor = [f32::NAN; 28];
        // SAFETY: the signatures of the constructor and of `BSRandom::Init`, and the type of the global.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut GameMonitor)>(NEW)(&raw mut theirs);
            game.function::<unsafe extern "win64" fn(u32)>(SEED)(seed);
            game.global::<bool>(NOISE_IS_READY).write(false);
        }
        theirs[HABITS..HABITS + 11].copy_from_slice(&[
            habits.bar_rate, habits.pulse, habits.pulse_rate, habits.flicker_pause_min, habits.flicker_pause_max,
            habits.flicker_min, habits.flicker_max, habits.flicker_rate, habits.flicker_brightness,
            habits.bar_pause_min, habits.bar_pause_max,
        ]);
        // The game makes its curve when it first needs it. That is after the first frame has used its random numbers,
        // which are none: nothing happens in the first seconds.
        let mut dice = Random::new(seed);
        let noise = Noise::new(&mut dice);
        let mut ours = OldMonitor::default();
        for (disturbance, seconds) in frames {
            match disturbance {
                Some(Disturbance::Burst(strength, fading)) => {
                    ours.burst(strength, fading);
                    theirs[BURST..BURST + 2].copy_from_slice(&[strength, fading]);
                }
                Some(Disturbance::Shake(strength, duration)) => {
                    ours.shake(strength, duration);
                    theirs[SHAKE..SHAKE + 2].copy_from_slice(&[strength, duration]);
                    theirs[SHAKEN] = 0.0;
                }
                Some(Disturbance::Roll(count, rate)) => {
                    ours.roll(count, rate);
                    (theirs[ROLL], theirs[ROLL_RATE]) = (count, rate);
                }
                None => {}
            }
            let Monitor { burst, bar, slip, brightness, lines } =
                ours.advance(seconds, &habits, &mut dice, |place| noise.at(place));
            let theirs = advance_theirs(&game, &mut theirs, seconds);
            prop_assert_eq!([slip, burst, brightness, bar], theirs);
            prop_assert_eq!(lines, habits.lines);
        }
    }
}

/// What the game gives a movie to say where it is.
static VIEWPORT: Mutex<[i32; 6]> = Mutex::new([0; 6]);

proptest! {
    #[test]
    #[ignore = "needs the game's executable"]
    fn menus_have_the_same_part_of_a_picture(
        size in [1_u32..4000, 1_u32..4000], sides in [0.0_f32..0.5, 0.5_f32..1.0], ends in [0.0_f32..0.5, 0.5_f32..1.0],
    ) {
        /// `Interface3D_Renderer_SetViewport`
        const SET_VIEWPORT: usize = 0x1_40ae_6c80;
        /// The widths and heights of all textures that one draws into, each among 32 bytes.
        const TEXTURES: usize = 0x1_4384_fd30;
        /// Where a renderer has the number of a texture of its own, and that for the way there.
        const OWN_TEXTURES: usize = 0x1c0 / 4;
        /// The number of the function of a movie that takes its place.
        const MOVIE_PLACE: usize = 12;
        const TEXTURE: usize = 7;
        unsafe extern "win64" fn take(_: *const c_void, place: *const [i32; 6]) {
            // SAFETY: the game gives a pointer to what begins with these numbers.
            *VIEWPORT.lock().unwrap() = unsafe { *place };
        }

        let game = game();
        let mut renderer = [0_u32; 0x250 / 4];
        renderer[OWN_TEXTURES..OWN_TEXTURES + 2].fill(TEXTURE as u32);
        let mut functions = [0_usize; MOVIE_PLACE + 1];
        functions[MOVIE_PLACE] = take as unsafe extern "win64" fn(_, _) as usize;
        let movie = functions.as_ptr();
        let area = [sides[0], sides[1], ends[0], ends[1]];
        // SAFETY: the type of the global, and the signature of the function, which only reads what it is given.
        unsafe {
            game.global::<[u32; 2]>(TEXTURES + TEXTURE * 32).write(size);
            type Set = unsafe extern "win64" fn(*const u32, *const *const usize, *const [f32; 4]);
            game.function::<Set>(SET_VIEWPORT)(renderer.as_ptr(), &raw const movie, &raw const area);
        }
        let [corner, part] = part_of(size, sides, ends);
        let theirs = VIEWPORT.lock().unwrap().map(i32::cast_unsigned);
        prop_assert_eq!([size[0], size[1], corner[0], corner[1], part[0], part[1]], theirs);
    }
}
