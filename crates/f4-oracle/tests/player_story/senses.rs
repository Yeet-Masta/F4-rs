//! How the player sees that they are badly hurt, against the game.

use std::{
    ffi::c_void,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_gameplay::player::{
    Senses,
    senses::{CONCUSSION_STRENGTH, ConcussionSettings, HeartbeatSettings, Picture},
};
use f4_oracle::shading::Memory;

use crate::original::{Original, lasting, nothing};

/// What the game did to the picture: for its heartbeat, which has a form, and for a blur, which has none here.
#[derive(Default)]
struct Shown {
    heartbeat: usize,
    pictures: Vec<Picture>,
    health: f32,
}

static SHOWN: LazyLock<Mutex<Shown>> = LazyLock::new(Mutex::default);

fn shown() -> MutexGuard<'static, Shown> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn zero() -> f32 {
    0.0
}

extern "win64" fn health(_: usize) -> f32 {
    shown().health
}

extern "win64" fn change_picture(form: usize, strength: f32, _: usize) {
    let mut shown = shown();
    let picture = if form == shown.heartbeat {
        Picture::Beats(strength)
    } else {
        assert_eq!(strength, CONCUSSION_STRENGTH);
        Picture::Blurs
    };
    shown.pictures.push(picture);
}

pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_4039_6840, change_picture as *const c_void),
    (0x1_4039_6c50, nothing as *const c_void),
    (0x1_4039_b5d0, nothing as *const c_void),
    (0x1_40d7_a290, health as *const c_void),
    // Other times of the player and of every actor.
    (0x1_40e4_57a0, zero as *const c_void),
    (0x1_40e4_5770, nothing as *const c_void),
    (0x1_40e3_ce00, nothing as *const c_void),
    (0x1_40e3_ce70, zero as *const c_void),
    (0x1_40e3_ce90, nothing as *const c_void),
    (0x1_40e7_96e0, nothing as *const c_void),
    (0x1_40e7_a670, nothing as *const c_void),
    (0x1_40eb_82a0, nothing as *const c_void),
    (0x1_40eb_86d0, nothing as *const c_void),
    (0x1_40f0_6120, nothing as *const c_void),
    (0x1_4040_0470, nothing as *const c_void),
];

#[test]
#[ignore = "needs the game's executable"]
fn the_picture_shows_wounds_the_same() {
    const HEALTH_CHANGED: usize = 0x1_40eb_3850;
    const STOP_HEARTBEAT: usize = 0x1_40eb_38a0;
    const HEAD_CHANGED: usize = 0x1_40eb_38c0;
    const GO_ON: usize = 0x1_40eb_d2f0;
    /// The form for the heartbeat, and what says that its settings were looked at, which the game does only once.
    const HEARTBEAT: usize = 0x1_45ac_7bc8;
    const KNOWS_SETTINGS: usize = 0x1_45ac_8aec;
    /// Whether the picture beats and blurs, and how long until then.
    const FLAGS: [usize; 2] = [0x1_45ac_7bb7, 0x1_45ac_7bc0];
    const TIMES: [usize; 2] = [0x1_4379_5a00, 0x1_4379_5a04];

    let original = Original::new();
    original.player.set(0x300, lasting().address());
    let form = lasting().address();
    shown().heartbeat = form;
    // SAFETY: what the game has at its start, but for the form, which it would look up.
    unsafe {
        original.game.global::<usize>(HEARTBEAT).write(form);
        for (flag, time) in FLAGS.into_iter().zip(TIMES) {
            original.game.global::<bool>(flag).write(false);
            original.game.global::<f32>(time).write(-1.0);
        }
    }
    let mut ours = Senses::default();
    let mut random = Random::new(6);
    // This also checks the names and the defaults, which it can do only before anything else changes them.
    let mut settings: (HeartbeatSettings, ConcussionSettings) = (original.game.settings(0), original.game.settings(0));
    let (mut beats, mut blurs) = (0, 0);
    for step in 0..30_000 {
        if random.below(20) == 0 {
            let seed = random.number();
            settings = if random.below(3) == 0 {
                (original.game.settings(seed), original.game.settings(seed))
            } else {
                // Those of the game, with times that fit the test.
                let mut quarters = |most| random.below(most) as f32 * 0.25;
                let beat = HeartbeatSettings { interval: quarters(12), ..HeartbeatSettings::default() };
                let blur = ConcussionSettings { interval: quarters(20) };
                // SAFETY: two settings of the game. The rest gets its own values again.
                unsafe {
                    write_settings(&original, &beat);
                    original.game.global::<f32>(0x1_4372_b668 + 8).write(blur.interval);
                }
                (beat, blur)
            };
            // SAFETY: a number of the game.
            unsafe { original.game.global::<u32>(KNOWS_SETTINGS).write(0) };
        }
        let (heartbeat, concussion) = &settings;
        let health = match random.below(12) {
            0 => f32::NAN,
            1 => heartbeat.begins_at,
            _ => random.between(-0.1, 0.5),
        };
        {
            let mut shown = shown();
            shown.health = health;
            shown.pictures.clear();
        }
        let player = &raw mut *original.player;
        // SAFETY: the signatures are those of the original.
        unsafe {
            match random.below(8) {
                0 => {
                    type Changed = unsafe extern "win64" fn(*mut Memory, f32) -> bool;
                    let is_low = original.game.function::<Changed>(HEALTH_CHANGED)(player, health);
                    assert_eq!(ours.health_changed(health, heartbeat), is_low, "step {step}");
                }
                1 => {
                    let is_hurt = random.below(2) == 0;
                    original.game.function::<unsafe extern "win64" fn(*mut Memory, bool)>(HEAD_CHANGED)(
                        player, is_hurt,
                    );
                    ours.head_changed(is_hurt);
                }
                2 if random.below(4) == 0 => {
                    original.game.function::<unsafe extern "win64" fn()>(STOP_HEARTBEAT)();
                    ours.stop_heartbeat();
                }
                _ => {
                    // Often a part of the interval, so that it is over to the point.
                    let is_part = random.below(4) > 0;
                    let seconds = if is_part { random.below(4) as f32 * 0.25 } else { random.between(0.0, 0.7) };
                    original.game.function::<unsafe extern "win64" fn(*mut Memory, f32)>(GO_ON)(player, seconds);
                    let pictures: Vec<_> = ours.go_on(seconds, health, heartbeat, concussion).collect();
                    let theirs = std::mem::take(&mut shown().pictures);
                    assert_eq!(format!("{pictures:?}"), format!("{theirs:?}"), "step {step}: {health} {settings:?}");
                    beats += pictures.iter().filter(|picture| matches!(picture, Picture::Beats(_))).count();
                    blurs += pictures.iter().filter(|&&picture| picture == Picture::Blurs).count();
                }
            }
        }
    }
    println!("{beats} beats, {blurs} blurs");
    assert!(beats > 500 && blurs > 500);
}

/// Gives the game these settings.
unsafe fn write_settings(original: &Original, settings: &HeartbeatSettings) {
    let numbers = [
        (0x1_4379_6178, settings.interval),
        (0x1_4379_6190, settings.weakest),
        (0x1_4379_61a8, settings.strongest),
        (0x1_4372_a768, settings.begins_at),
        (0x1_4372_a780, settings.strongest_at),
    ];
    // SAFETY: the caller vouches that nobody else uses the game. Settings have their value there.
    unsafe {
        original.game.global::<bool>(0x1_4379_6160 + 8).write(settings.is_on);
        for (setting, value) in numbers {
            original.game.global::<f32>(setting + 8).write(value);
        }
    }
}
