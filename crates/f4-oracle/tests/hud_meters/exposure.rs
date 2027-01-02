//! Radiation and the sound of the counter: `HUDRadiationModel`.

use std::{
    ffi::{CString, c_char, c_void},
    sync::{LazyLock, Mutex},
};

use f4_core::name::Name;
use f4_oracle::game::game;
use f4_ui::hud::radiation::{
    Change, Counter, Dosage, Exposure, Radiation, RadiationShare, RadiationSources, Situation, Source, Ticking,
};
use proptest::prelude::*;

use super::{
    player::Replaced,
    run,
    world::{Address, Given, World, call, get, lock, memory, set, stand_ins, text_at},
};

/// How many effects there are.
const EFFECTS: usize = 5;

/// An effect, and whether it comes from food.
#[derive(Clone, Copy, Debug)]
struct Effect {
    source: Source,
    is_eaten: bool,
}

#[derive(Clone, Debug)]
enum Step {
    /// Something happens to an effect, after which it is like this.
    Change(usize, Effect, Change),
    /// An effect changes without news.
    Become(usize, Effect),
    Situation {
        sees_pipboy: bool,
        wears_power_armor: bool,
        share: f32,
    },
    Pause(bool),
    Wait(u64),
}

fn any_effect() -> impl Strategy<Value = Effect> {
    let magnitude = prop::sample::select(vec![0.0, 0.5, 1.0, 5.0, 9.0, 24.0, 60.0, -2.0]);
    let weight = prop::option::weighted(0.3, prop::sample::select(vec![0.0, 0.5, 2.0]));
    (magnitude, prop::bool::weighted(0.8), weight, prop::bool::weighted(0.8), prop::bool::weighted(0.4)).prop_map(
        |(magnitude, is_first, second_weight, is_active, is_eaten)| Effect {
            source: Source { magnitude, is_first, second_weight, is_active },
            is_eaten,
        },
    )
}

fn any_step() -> impl Strategy<Value = Step> {
    let change = prop::sample::select(vec![Change::Began, Change::Began, Change::Ended, Change::Switched]);
    let situation = (prop::bool::weighted(0.3), prop::bool::weighted(0.3), 0.0..=1.0_f32);
    prop_oneof![
        5 => (0..EFFECTS, any_effect(), change).prop_map(|(number, effect, change)| Step::Change(number, effect, change)),
        1 => (0..EFFECTS, any_effect()).prop_map(|(number, effect)| Step::Become(number, effect)),
        2 => situation.prop_map(|(sees_pipboy, wears_power_armor, share)| Step::Situation {
            sees_pipboy,
            wears_power_armor,
            share,
        }),
        1 => prop::bool::weighted(0.3).prop_map(Step::Pause),
        5 => prop::sample::select(vec![0_u64, 33, 400, 999, 1000, 2000]).prop_map(Step::Wait),
    ]
}

/// What was done with the sound.
#[derive(Clone, Debug, PartialEq)]
enum Sound {
    Fade(u16),
    Play(Name),
}

/// What the game asks, and what it does with the sound.
#[derive(Default)]
struct Answers {
    sees_pipboy: bool,
    share: f32,
    is_paused: bool,
    sounds: Vec<Sound>,
    /// The name that it has asked a sound for.
    sound: Option<Name>,
}

static ANSWERS: LazyLock<Mutex<Answers>> = LazyLock::new(Mutex::default);

extern "win64" fn sees_pipboy() -> bool {
    lock(&ANSWERS).sees_pipboy
}

extern "win64" fn share() -> f32 {
    lock(&ANSWERS).share
}

/// `ActiveEffect::GetMagnitude`, without what time does to it.
extern "win64" fn magnitude(effect: Address) -> f32 {
    get(effect, 0x80)
}

extern "win64" fn fade(_: Address, milliseconds: u16) -> bool {
    lock(&ANSWERS).sounds.push(Sound::Fade(milliseconds));
    true
}

extern "win64" fn is_paused() -> bool {
    lock(&ANSWERS).is_paused
}

/// `BSAudioManager::GetSoundHandleByName`
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn find_sound(_: Address, _: Address, name: *const c_char) -> bool {
    lock(&ANSWERS).sound = Some(Name::new(&text_at(name)));
    true
}

extern "win64" fn play() -> bool {
    let mut answers = lock(&ANSWERS);
    let sound = answers.sound.take().expect("a sound that was asked for");
    answers.sounds.push(Sound::Play(sound));
    true
}

extern "win64" fn audio() -> usize {
    1
}

/// The `ActorValue` with radiation and the resistance against it in food, and another actor value.
static VALUES: LazyLock<[usize; 4]> = LazyLock::new(|| {
    let (all, [rads, food, other]) = (memory(0x800), [(); 3].map(|()| memory(0x20)));
    set(all, 0x1d0, rads);
    set(all, 0x300, food);
    [all, rads, food, other].map(|object| object as usize)
});

extern "win64" fn actor_values() -> usize {
    VALUES[0]
}

/// The effects of the player, in the form of a `BSTArray` with a count of its readers.
static EFFECTS_OF_PLAYER: LazyLock<usize> = LazyLock::new(|| memory(0x20) as usize);

extern "win64" fn effects_of_player() -> usize {
    *EFFECTS_OF_PLAYER
}

/// An `ActiveEffect` with its `EffectItem` and its `EffectSetting`.
fn new_effect() -> Address {
    let (effect, item, setting) = (memory(0x100), memory(0x30), memory(0x1c0));
    // One user is left, so that it is never destroyed.
    set(effect, 0x8, 1_u32);
    set(effect, 0x50, item);
    set(item, 0x10, setting);
    effect
}

fn write_effect(effect: Address, Effect { source, is_eaten }: &Effect) {
    const IS_INACTIVE: u32 = 1 << 15;
    let [_, rads, food, other] = *VALUES;
    set(effect, 0x84, if source.is_active { !IS_INACTIVE } else { IS_INACTIVE });
    set(effect, 0x80, source.magnitude);
    let setting: Address = get(get(effect, 0x50), 0x10);
    set(setting, 0xd8, if source.is_first { rads } else { other });
    set(setting, 0xf8, if source.second_weight.is_some() { rads } else { 0 });
    // What does not count has a weight too.
    set(setting, 0xcc, source.second_weight.unwrap_or(7.0));
    set(setting, 0x88, if *is_eaten { food } else { other });
}

/// Our counter.
#[derive(Default)]
struct Ours {
    is_paused: bool,
    sounds: Vec<Sound>,
}

impl Counter for Ours {
    fn fade(&mut self, milliseconds: u32) {
        self.sounds.push(Sound::Fade(milliseconds as u16));
    }

    fn is_paused(&self) -> bool {
        self.is_paused
    }

    fn play(&mut self, sound: Name) {
        self.sounds.push(Sound::Play(sound));
    }
}

/// A value of a `BSTValueEventSource`, if there is one.
fn value<T: Copy>(source: Address) -> Option<T> {
    get::<bool>(source, 0xc).then(|| get(source, 0x8))
}

#[test]
#[ignore = "needs the game's executable"]
fn radiation_looks_and_sounds_the_same() {
    /// Where the value of `sRadSoundTierThresholds` is.
    const STEPS: usize = 0x1_4373_0010;

    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    // SAFETY: the signatures of the functions, but for what nobody looks at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4006_b1f0, actor_values as *const c_void),
                (0x1_40c1_ffd0, sees_pipboy as *const _),
                (0x1_40bc_4c00, share as *const _),
                (0x1_40c4_eb90, magnitude as *const _),
                (0x1_41ac_8a60, fade as *const _),
                (0x1_41ac_81a0, is_paused as *const _),
                (0x1_41ac_9a70, audio as *const _),
                (0x1_41ac_a530, find_sound as *const _),
                (0x1_41ac_8040, play as *const _),
            ],
        )
    };
    let objects: Vec<_> = (0..EFFECTS).map(|_| new_effect()).collect();
    let thresholds = prop::sample::select(vec![
        "1,5,10,17,25,35",
        "35,1,25,5,17,10",
        "3",
        "",
        ",,2,,8, 4x,30",
        "2,x,4",
        "1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28",
    ]);
    let begun = prop::collection::vec(any_effect(), EFFECTS);
    let seed = prop_oneof![2 => Just(0), 1 => any::<u32>()];
    let values = (thresholds, begun, prop::collection::vec(any_step(), 1..60), seed);
    run(3000, &values, |(thresholds, mut effects, steps, seed)| {
        let dosage: Dosage = game.settings(seed);
        let mut world = World::new(Given::default());
        let text = CString::new(thresholds).unwrap();
        world.set_global(STEPS, text.as_ptr() as u64);
        // The player has all effects at the beginning.
        let table = memory(0x80);
        set(table, 0x38, effects_of_player as *const c_void);
        set(world.player, 0x110, table);
        let list = *EFFECTS_OF_PLAYER as Address;
        set(list, 0, objects.as_ptr());
        set(list, 0x10, EFFECTS as u32);
        for (object, effect) in objects.iter().zip(&effects) {
            write_effect(*object, effect);
        }
        *lock(&ANSWERS) = Answers::default();

        let (ticking, mut counter) = (Ticking::new(thresholds), Ours::default());
        let (mut exposure, mut situation) = (Exposure::default(), Situation::default());
        let gives_rads = |effect: &Effect| effect.source.is_first || effect.source.second_weight.is_some();
        for (number, Effect { source, is_eaten }) in effects.iter().enumerate().filter(|(_, effect)| gives_rads(effect))
        {
            exposure.change(number, source, *is_eaten, Change::Began, &dosage, 0);
        }
        let model = memory(0x278);
        call!(0x1_40aa_a120, (Address) -> Address, model);

        for step in std::iter::once(Step::Wait(0)).chain(steps) {
            match step {
                Step::Change(number, effect, change) => {
                    effects[number] = effect;
                    write_effect(objects[number], &effect);
                    if gives_rads(&effect) {
                        exposure.change(number, &effect.source, effect.is_eaten, change, &dosage, situation.now);
                    }
                    let event = memory(0x10);
                    set(event, 0, objects[number]);
                    set(event, 8, change as u32);
                    call!(0x1_40aa_a6c0, (Address, Address) -> u32, model, event);
                }
                Step::Become(number, effect) => {
                    effects[number] = effect;
                    write_effect(objects[number], &effect);
                }
                Step::Situation { sees_pipboy, wears_power_armor, share } => {
                    situation = Situation { sees_pipboy, wears_power_armor, share, ..situation };
                    world.change(|given| given.wears_power_armor = wears_power_armor);
                    let mut answers = lock(&ANSWERS);
                    (answers.sees_pipboy, answers.share) = (sees_pipboy, share);
                }
                Step::Pause(is_paused) => {
                    counter.is_paused = is_paused;
                    lock(&ANSWERS).is_paused = is_paused;
                }
                Step::Wait(milliseconds) => situation.now += milliseconds,
            }
            world.set_time(situation.now, 0.0);
            exposure.update(|number| Some(effects[number].source), &situation, &dosage, &ticking, &mut counter);
            call!(0x1_40aa_a390, (Address), model);

            let source = |offset: usize| model.wrapping_byte_add(offset);
            prop_assert_eq!(exposure.radiation.get().copied(), value(source(0xb0)).map(Radiation), "{:?}", step);
            prop_assert_eq!(exposure.share.get().copied(), value(source(0xc8)).map(RadiationShare));
            prop_assert_eq!(exposure.sources.get().copied(), value(source(0xe0)).map(RadiationSources), "{:?}", step);
            let sounds = std::mem::take(&mut lock(&ANSWERS).sounds);
            prop_assert_eq!(std::mem::take(&mut counter.sounds), sounds, "{:?}", step);
        }
        call!(0x1_40aa_a290, (Address), model);
        Ok(())
    });
    let _: Dosage = game.settings(0);
}
