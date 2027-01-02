//! Light, the stealth meter, what people do about others, things that attract them, noises, and saves.

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::detection::{
    Awareness, BodyPart, Cause, Collector, Levels, Priority, SavedKnowledge,
    attraction::{Attraction, Candidate, Glimpses, Pauses},
    light::{Exposure, Flash, Flashes, Lighting, Sample, Surrounding, TorchPlace, Torches},
    noise::{Conspicuousness, Lasting, Noises},
    reactions::{self, Action, Flight, Mind, Opponent},
    stealth::{Lessons, MeterScale, Mode, Notice, Situation},
};
use f4_core::{
    random::Random,
    settings::{Settings, Value},
};
use f4_forms::{
    FormId, Link,
    keyword::{AttractionRule, Keyword},
};
use f4_oracle::{assert_same, game::game, numbers::number};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::TimeStamp};
use glam::Vec3;
use proptest::{collection::vec, prelude::*, sample::select};
use slotmap::SlotMap;

use super::{
    knowledge::State,
    stage::{Actor, Object, offset, replaced, set_player, set_time},
};

/// What the game's calls get, by what each test makes of it, and what they did.
#[derive(Clone, Debug, Default)]
struct Answers {
    flags: Vec<bool>,
    numbers: Vec<f32>,
    addresses: Vec<usize>,
    done: Vec<Done>,
}

/// Something that the game did with what it found.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Done {
    Act(Action),
    Fight(Opponent, bool),
    Meter(f32, bool),
    Teach(f32),
    Attract(usize),
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn answers<R>(action: impl FnOnce(&mut Answers) -> R) -> R {
    action(ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

fn set_answers(made_up: Answers) {
    *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner) = Some(made_up);
}

fn done() -> Vec<Done> {
    answers(|answers| std::mem::take(&mut answers.done))
}

extern "win64" fn flag<const INDEX: usize>() -> bool {
    answers(|answers| answers.flags[INDEX])
}

extern "win64" fn numbered<const INDEX: usize>() -> f32 {
    answers(|answers| answers.numbers[INDEX])
}

extern "win64" fn address<const INDEX: usize>() -> usize {
    answers(|answers| answers.addresses[INDEX])
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn itself(this: usize) -> usize {
    this
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 5000, ..ProptestConfig::default() })]

    /// `AIProcess::CalculateLightValue`, `Actor::CalculateNormalizedLightLevel` and the flash of a weapon.
    #[test]
    #[ignore = "needs the game's executable"]
    fn light(
        seed in prop_oneof![Just(0u32), any::<u32>()],
        [ambient, directional, points, flashes] in [0.0f32..2.0, 0.0f32..2.0, 0.0f32..2.0, 0.0f32..1.0],
        directional_scale in 0.0f32..3.0,
        [is_player, is_interior, is_exterior, has_sun, is_wanted, reaches] in any::<[bool; 6]>(),
        age in prop_oneof![0.0f32..3.0, Just(0.5), Just(2.0)],
        color in prop::array::uniform3(0.0f32..1.0),
        radius in prop_oneof![0.0f32..700.0, number()],
        is_on: bool,
        seconds_left in -3.0f32..1.0,
    ) {
        const SCENE: usize = 0x1_4672_1b70;
        const IMAGE_SPACE: usize = 0x1_4672_20e8;
        const LEVEL: usize = 0x490;
        const TIME_OF_LEVEL: usize = 0x49c;
        const OLD_LEVEL: f32 = -77.0;

        let mut game = game();
        let lighting: Lighting = game.settings(seed);
        let flash_settings: Flashes = game.settings(seed);
        // 0.5 and 2 are whole in both, so that an age can be exactly the interval.
        let now = 64.0;
        let clock = set_time(&game, now);
        let last = TimeStamp::from_now(-age, clock);

        let mut actor = Actor::new(&game, 1);
        actor.functions[0x898 / 8] = zero_place as *const c_void;
        set_player(&game, if is_player { actor.address() } else { 8 });
        let mut cell = Object::new(0x50);
        cell.set(0x40, u8::from(is_interior));
        actor.actor.set(0xb8, cell.address());
        actor.middle_high.set(0x218, 1usize);
        actor.middle_high.set(0x4ac, is_wanted);
        actor.high.set(LEVEL, OLD_LEVEL);
        actor.high.set(TIME_OF_LEVEL, now - age);
        let mut scene = Object::new(0x300);
        scene.set(0x1f8, usize::from(has_sun));
        scene.set(0x208, 1usize);
        let mut image_space = Object::new(0x100);
        image_space.set(0x98, directional_scale);
        set_answers(Answers {
            flags: vec![is_exterior, reaches],
            numbers: vec![points, ambient, directional, flashes],
            ..Answers::default()
        });
        let functions = [
            (0x14065c2b0, flag::<0> as *const c_void),
            (0x140f60040, flag::<1> as *const c_void),
            (0x142811840, luminance as *const c_void),
            (0x140e8a590, light_of_flashes as *const c_void),
        ];
        // SAFETY: pointers in the image, the signatures of `AIProcess::CalculateLightValue` and
        // `Actor::CalculateNormalizedLightLevel`, and those of all in the list.
        let (was_wanted, for_scripts) = unsafe {
            *game.global::<usize>(SCENE) = scene.address();
            *game.global::<usize>(IMAGE_SPACE) = image_space.address();
            let calculate: unsafe extern "win64" fn(usize, usize, bool) = game.function(0x140e76a60);
            let (process, this) = (actor.process.address(), actor.address());
            replaced(&mut game, &functions, || calculate(process, this, false));
            let was_wanted = actor.middle_high.get::<bool>(0x4ac);
            let normalized: unsafe extern "win64" fn(usize) -> f32 = game.function(0x140dac2e0);
            // Without a world, everything that is no interior is outdoors here.
            let for_scripts = replaced(&mut game, &[(0x14040f290, nothing as *const c_void)], || normalized(this));
            (was_wanted, for_scripts)
        };

        let level: f32 = actor.high.get(LEVEL);
        let sample = Sample { ambient, directional, points, flashes, directional_scale };
        let is_in_sun = has_sun && (!is_player || !is_exterior || reaches);
        let mut exposure = Exposure { level: OLD_LEVEL, known_at: last, is_wanted };
        lighting.update(&mut exposure, is_player, is_interior, clock, || {
            lighting.level(sample, Surrounding { is_interior, is_exterior, is_in_sun })
        });
        assert_same!(exposure.level, level);
        prop_assert_eq!(exposure.known_at.elapsed(clock), now - actor.high.get::<f32>(TIME_OF_LEVEL));
        prop_assert_eq!(exposure.is_wanted, was_wanted);
        assert_same!(lighting.for_scripts(level, !is_interior), for_scripts);

        let [mut weapon, mut data, mut shot, mut lamp] =
            [Object::new(0x30), Object::new(0x30), Object::new(0x30), Object::new(0x140)];
        weapon.set(0x20, data.address());
        data.set(0x28, shot.address());
        shot.set(0, is_on);
        shot.set(4, seconds_left);
        shot.set(0x20, lamp.address());
        lamp.set(0x12c, color);
        lamp.set(0x138, radius);
        let mut sum = 0.0f32;
        // SAFETY: the signature of the function that `AIProcess::CalculateDynamicLightValue` gives to the loop over the
        // equipment.
        unsafe {
            let add: unsafe extern "win64" fn(*const *mut f32, usize) -> u32 = game.function(0x140e87020);
            add(&(&raw mut sum), weapon.address());
        }
        let flash = Flash { is_on, seconds_left, color, radius };
        assert_same!(flash_settings.light([flash]), sum);
    }

    /// `CalculateDarkEnoughForTorch`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn torches(
        seed in prop_oneof![Just(0u32), any::<u32>()],
        [is_interior, is_public, is_owned, has_torch, has_night_eyes] in any::<[bool; 5]>(),
        light in prop_oneof![0.0f32..200.0, Just(40.0), Just(120.0), Just(43.0)],
        hour in prop_oneof![0.0f32..24.0, Just(6.0), Just(20.0)],
        sky in prop::array::uniform3(0.0f32..1.5),
    ) {
        const WORLD: usize = 0x1_45aa_4288;

        let mut game = game();
        let torches: Torches = game.settings(seed);
        let mut actor = Actor::new(&game, 1);
        let mut functions = Box::new([std::ptr::null::<c_void>(); 4]);
        functions[1] = numbered::<1> as *const c_void;
        actor.actor.set(0x58, functions.as_ptr());
        let mut cell = Object::new(0x50);
        cell.set(0x40, u8::from(is_interior) | u8::from(is_public) << 5);
        actor.actor.set(0xb8, cell.address());
        actor.high.set(0x490, light);
        let [mut world, mut heaven] = [Object::new(0x200), Object::new(0x200)];
        world.set(SKY, heaven.address());
        heaven.set(0xcc, sky);
        set_answers(Answers {
            numbers: vec![hour, f32::from(u8::from(has_night_eyes))],
            addresses: vec![usize::from(is_owned)],
            flags: vec![has_torch],
            ..Answers::default()
        });
        let functions = [
            (0x140d1dae0, numbered::<0> as *const c_void),
            (0x1403b3220, address::<0> as *const c_void),
            (0x140dd7370, torch_in_hand as *const c_void),
            (0x140e768b0, set_torch_timer as *const c_void),
        ];
        // SAFETY: a pointer in the image, the signature of the function, and those of all in the list.
        let is_dark = unsafe {
            *game.global::<usize>(WORLD) = world.address();
            let is_dark: unsafe extern "win64" fn(usize) -> bool = game.function(0x140d966c0);
            replaced(&mut game, &functions, || is_dark(actor.address()))
        };
        let seconds = answers(|answers| answers.numbers[2]);
        let place = match (is_interior, is_public || is_owned) {
            (false, _) => TorchPlace::Outside { hour, sky },
            (true, true) => TorchPlace::Inhabited,
            (true, false) => TorchPlace::Abandoned { light, has_torch },
        };
        let wish = torches.wish(place, has_night_eyes);
        prop_assert_eq!(wish.is_dark, is_dark);
        assert_same!(wish.seconds, seconds);
    }

    /// `ProcessLists::RequestHighestDetectionLevelAgainstActor`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn who_notices_most(
        seed: u32,
        all in vec(([prop_oneof![Just(-20i16), -40i16..40], prop_oneof![Just(-20i16), -40i16..40]], any::<bool>()), 0..5),
    ) {
        const UPDATED: u32 = 1 << 1;

        let mut game = game();
        let scale: MeterScale = game.settings(seed);
        let mut states = Vec::new();
        let people: Vec<_> = (1u32..).zip(&all).map(|(index, &(levels, unobstructed))| {
            let mut actor = Actor::new(&game, index);
            actor.functions[0x600 / 8] = nothing as *const c_void;
            actor.actor.set(0x2d0, UPDATED);
            let mut state = Object::new(0x58);
            state.set(0x4c, levels);
            state.set(0x50, u32::from(unobstructed) << 3);
            // The stand-in for the request finds it there.
            actor.actor.set(0xd00, state.address());
            states.push(state);
            actor
        }).collect();
        let handles: Vec<_> = people.iter().map(Actor::handle).collect();
        let mut lists = Object::new(0x80);
        lists.set(0x40, handles.as_ptr());
        lists.set(0x50, handles.len() as u32);
        set_player(&game, 8);
        let mut onlookers = 77u32;
        // SAFETY: the signatures of both functions.
        let level = unsafe {
            let most: unsafe extern "win64" fn(usize, usize, &mut u32) -> i32 = game.function(0x140f0f190);
            let request = [(0x140daa340, known_state as *const c_void)];
            replaced(&mut game, &request, || most(lists.address(), 16, &mut onlookers))
        };
        let known = all.iter().map(|&([sight, sound], unobstructed)| Awareness {
            levels: Levels { sight, sound },
            unobstructed,
            ..Awareness::default()
        });
        let notice = scale.most(known);
        prop_assert_eq!((i32::from(notice.level), notice.onlookers), (level, onlookers));
    }

    /// `PlayerCharacter::ShowStealthMeter`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn stealth_meter(
        unseen in prop_oneof![Just(-20.0f32), -60.0f32..-2.0],
        [is_fighting, is_moving, is_sneaking] in any::<[bool; 3]>(),
        lost in prop_oneof![Just(1.0f32), 0.0f32..1.5],
        points in -10.0f32..150.0,
        level in -1000i16..200,
        onlookers in 0u32..3,
    ) {
        const MODE: usize = 0x1_45ac_8ae0;
        const UNSEEN: usize = 0x1_4371_95f0;
        const CROUCHING: u32 = 1 << 11;

        let mut game = game();
        let mut scale: MeterScale = game.settings(0);
        scale.visit(&mut |_, name, value| {
            if let ("fSneakVisualBaseValue", Value::Float(value)) = (name, value) {
                *value = unseen;
            }
        });
        // SAFETY: the value of that setting.
        unsafe { *game.global::<f32>(UNSEEN) = unseen };
        let mut player = Actor::new(&game, 1);
        player.functions[0x7f0 / 8] = flag::<0> as *const c_void;
        player.functions[0x840 / 8] = use_skill as *const c_void;
        player.actor.set(0x134, if is_sneaking { CROUCHING } else { 0 });
        set_player(&game, player.address());
        set_answers(Answers {
            flags: vec![is_fighting, is_moving],
            numbers: vec![lost, points, f32::from(level), onlookers as f32],
            ..Answers::default()
        });
        let functions = [
            (0x141084f90, numbered::<0> as *const c_void),
            (0x141085040, numbered::<1> as *const c_void),
            (0x140f0f190, most_noticed as *const c_void),
            (0x140db86e0, flag::<1> as *const c_void),
            (0x140b14510, nothing as *const c_void),
            (0x141b41d40, itself as *const c_void),
            (0x141b41d70, itself as *const c_void),
            (0x141b41e60, nothing as *const c_void),
            (0x140ae2a80, show_meter as *const c_void),
            (0x140ae2aa0, nothing as *const c_void),
            (0x140024370, nothing as *const c_void),
            (0x140664f80, skill_for_level as *const c_void),
        ];
        // SAFETY: a number in the image, the signature of the function, and those of all in the list.
        let mode = unsafe {
            game.actor_value(0, f4_oracle::stand_ins::Kind::Plain);
            let show: unsafe extern "win64" fn(usize, f32) = game.function(0x140eb2ea0);
            replaced(&mut game, &functions, || show(player.address(), 1.0));
            *game.global::<u32>(MODE)
        };
        let shown = done();
        // SAFETY: the signature of `PlayerCharacter::StealthMeterChanged`.
        unsafe { game.function::<unsafe extern "win64" fn(usize, bool)>(0x140eb3110)(player.address(), is_moving) };
        let lessons: Lessons = game.settings(0);
        prop_assert_eq!(lessons.for_hiding(is_fighting, is_moving).map(Done::Teach).into_iter().collect::<Vec<_>>(), done());
        let situation = match (is_fighting, lost < 1.0) {
            (true, true) => Situation::Fight { lost },
            (true, false) => Situation::Search { points },
            (false, _) => Situation::Peace { notice: Notice { level, onlookers }, is_moving },
        };
        let meter = scale.meter(situation);
        let number = match meter.mode {
            Mode::Hidden => 0,
            Mode::Detected => 1,
            Mode::Caution => 2,
            Mode::Danger => 3,
        };
        prop_assert_eq!(number, mode);
        let percent = meter.percent as f32;
        let mut expected = Vec::new();
        if is_sneaking {
            expected.push(Done::Meter(percent, meter.is_warning));
            if meter.teaches {
                expected.push(Done::Teach(percent));
            }
        }
        prop_assert_eq!(expected, shown);
    }

    /// `StandardDetectionListener::DetectionUpdated` with `HandleDetection`, and `CheckShouldListen`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn reactions(
        questions in prop::array::uniform9(prop::bool::weighted(0.25)),
        fights in any::<[bool; 3]>(),
        others in any::<[bool; 6]>(),
        flight in select(vec![Flight::None, Flight::Retreat, Flight::Panic]),
        can_react in prop::bool::weighted(0.95),
        levels in prop::option::weighted(0.9, [-5i16..20, -5i16..20]),
    ) {
        let mut game = game();
        let [mut observer, mut target, killer] = [1, 2, 3].map(|index| Actor::new(&game, index));
        let [is_fighting, is_target_fighting, has_killer, is_fighting_killer, is_near_enough, _] = others;
        let mut mind = Made { questions, fights, others, flight, can_react, done: Vec::new() };

        for actor in [&mut observer, &mut target] {
            actor.functions[0x600 / 8] = nothing as *const c_void;
            actor.functions[0x790 / 8] = yes as *const c_void;
            actor.functions[0x7c0 / 8] = flee as *const c_void;
        }
        observer.functions[0x600 / 8] = flag::<20> as *const c_void;
        observer.functions[0x7f0 / 8] = flag::<9> as *const c_void;
        target.functions[0x7f0 / 8] = flag::<10> as *const c_void;
        target.actor.set(0x384, if has_killer { killer.handle() } else { 0 });
        let mut package = Object::new(0x200);
        package.set(0x24, FLEE);
        let mut flags = questions.to_vec();
        flags.extend([is_fighting, is_target_fighting, is_fighting_killer, is_near_enough]);
        flags.extend(fights);
        flags.resize(20, false);
        flags.push(!can_react);
        set_answers(Answers {
            flags,
            numbers: vec![if flight == Flight::Panic { 0.0 } else { 1.0 }],
            addresses: vec![
                if flight == Flight::None { 0 } else { package.address() },
                target.address(),
                killer.address(),
                package.address(),
            ],
            done: Vec::new(),
        });
        let mut lists = Object::new(0x40);
        lists.set(0x30, true);
        let [mut knowledge, mut state] = [Object::new(0x58), Object::new(0x58)];
        knowledge.set(0x10, [observer.handle(), target.handle()]);
        state.set(8, 9u32);
        if let Some(levels) = levels {
            state.set(0x4c, levels);
            knowledge.set(0x28, state.address());
        }
        // SAFETY: a pointer in the image, the signatures of both functions, and those of all in the list.
        let (again, listens) = unsafe {
            *game.global::<usize>(0x1_458c_ee98) = lists.address();
            let hear: unsafe extern "win64" fn(usize, usize) -> u32 = game.function(0x140e6c530);
            let should_listen: unsafe extern "win64" fn(usize, usize) -> bool = game.function(0x140e64d70);
            replaced(&mut game, &REACTIONS, || {
                (hear(0, knowledge.address()), should_listen(observer.address(), target.address()))
            })
        };
        let levels = levels.map(|[sight, sound]| Levels { sight, sound });
        let priority = reactions::hear(levels, &mut mind);
        prop_assert!(priority.is_none() && again == 0 || priority == Some(Priority::Normal) && again == 3);
        prop_assert_eq!(&mind.done, &done());
        prop_assert_eq!(reactions::is_of_interest(&mut mind), listens);
    }

    /// `DetectionCollector`, by itself.
    #[test]
    #[ignore = "needs the game's executable"]
    fn collector(
        is_one_enough: bool,
        steps in vec(prop_oneof![
            2 => Just(None),
            3 => (-5i16..5, -5i16..5).prop_map(Some),
        ], 0..12),
        start in 0usize..12,
    ) {
        const ONE_IS_ENOUGH: u32 = 1 << 3;

        let game = game();
        let mut ours = if is_one_enough { Collector::until_noticed() } else { Collector::of_all() };
        let mut functions = Box::new([std::ptr::null::<c_void>(); 8]);
        functions[5] = finished as *const c_void;
        let mut theirs = Object::new(0x30);
        set_answers(Answers::default());
        let mut objects = Vec::new();
        let mut count = 0;
        for (number, step) in steps.iter().enumerate() {
            // SAFETY: the signatures of the constructor and the methods of `DetectionCollector`, whose last virtual
            // function is ours.
            unsafe {
                if number == 0 {
                    let new: unsafe extern "win64" fn(usize, u32) = game.function(0x140f5f660);
                    new(theirs.address(), if is_one_enough { ONE_IS_ENOUGH } else { 0 });
                    theirs.set(0, functions.as_ptr());
                }
                let mut is_done = false;
                if let &Some((sight, sound)) = step {
                    let [mut knowledge, mut state] = [Object::new(0x58), Object::new(0x58)];
                    knowledge.set(8, 9u32);
                    state.set(0x4c, [sight, sound]);
                    knowledge.set(0x28, state.address());
                    game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(0x140f5f7b0)(
                        theirs.address(),
                        knowledge.address(),
                    );
                    objects.extend([knowledge, state]);
                    is_done |= ours.take(number, Levels { sight, sound }.highest());
                } else {
                    game.function::<unsafe extern "win64" fn(usize, usize)>(0x140f5f880)(theirs.address(), 0);
                    ours.join();
                }
                if number == start {
                    game.function::<unsafe extern "win64" fn(usize)>(0x140f5f710)(theirs.address());
                    is_done |= ours.start();
                }
                count += u32::from(is_done);
            }
            let finishes = answers(|answers| answers.numbers.len());
            prop_assert_eq!(count as usize, finishes);
            prop_assert_eq!(ours.answers().len() as u32, theirs.get::<u32>(0x20));
            let flags = theirs.get::<u32>(0x2c);
            prop_assert_eq!([ours.is_done(), ours.is_noticed()], [flags & 2 != 0, flags & 4 != 0]);
        }
    }

    /// Noises and conspicuous actions of `AIProcess`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn noises(
        seed: u32,
        loudness in 0i32..300,
        place in prop::array::uniform3(-500.0f32..500.0),
        has_source: bool,
        ages in [0.0f32..4.0, 0.0f32..4.0],
        amount in 0.0f32..50.0,
        delta in 0.0f32..1.0,
    ) {
        const DELTA: usize = 0x1_45b5_b6d0;
        const NOISE: usize = 0x4b8;

        let game = game();
        let lasting: Lasting = game.settings(seed);
        let [mut actor, source] = [Actor::new(&game, 1), Actor::new(&game, 2)];
        let process = actor.process.address();
        let mut noises = Noises::default();
        let key = SlotMap::<ActorKey, ()>::with_key().insert(());
        let source_key = has_source.then(|| SlotMap::<ReferenceKey, ()>::with_key().insert(()));
        // Twice, as the second noise takes the place of the first one.
        for round in 0..2i32 {
            let clock = set_time(&game, 10.0 + round as f32);
            noises.make(key, loudness + round, Vec3::from_array(place), source_key, clock);
            let source = if has_source { source.address() } else { 0 };
            // SAFETY: the signature of `AIProcess::SetActorsDetectionEvent`.
            unsafe {
                let make: unsafe extern "win64" fn(usize, usize, &[f32; 3], i32, usize) = game.function(0x140e37ec0);
                make(process, actor.address(), &place, loudness + round, source);
            }
        }
        let mut now = 11.0;
        for age in ages {
            now += age;
            let clock = set_time(&game, now);
            noises.expire(key, &lasting, clock);
            // SAFETY: the signature of `AIProcess::CheckForExpiredDetectionEvent`.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x140e38070)(process) };
            let original: usize = actor.high.get(NOISE);
            prop_assert_eq!(noises.of(key).is_some(), original != 0);
            if let Some(noise) = noises.of(key) {
                // SAFETY: the game's `DetectionEvent`.
                let (theirs, made_at, handle) = unsafe {
                    (
                        *(original as *const (i32, [f32; 3])),
                        *((original + 0x10) as *const f32),
                        *((original + 0x14) as *const u32),
                    )
                };
                prop_assert_eq!((noise.loudness, noise.place.to_array()), theirs);
                prop_assert_eq!(noise.made_at.elapsed(clock), now - made_at);
                prop_assert_eq!(noise.source.map_or(0, |_| 2), handle);
            }
        }

        // SAFETY: the signature of `AIProcess::SetDetectionModifier`.
        unsafe { game.function::<unsafe extern "win64" fn(usize, f32)>(0x140e3ce00)(process, amount) };
        let action = Conspicuousness::of(amount, &lasting);
        prop_assert_eq!([action.amount, action.seconds], actor.high.get::<[f32; 2]>(0x488));
        // SAFETY: a number in the image, and the signature of `AIProcess::ModDetectionModifierTimer`.
        unsafe {
            *game.global::<f32>(DELTA) = delta;
            game.function::<unsafe extern "win64" fn(usize)>(0x140e45770)(process);
        }
        if action.seconds > 0.0 {
            prop_assert_eq!(action.after(delta, &lasting).seconds, actor.high.get::<f32>(0x48c));
        }
        actor.high.set(NOISE, 0usize);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    /// `AttractionObjectLOSManager`, through many frames.
    #[test]
    #[ignore = "needs the game's executable"]
    fn glimpses(
        steps in vec(prop_oneof![
            3 => (0usize..2, 0usize..3).prop_map(|(observer, thing)| Glance::Ask(observer, thing)),
            2 => vec(any::<bool>(), 8).prop_map(Glance::Run),
            2 => select(vec![0.0f32, 0.3, 1.0, 1.5, 9.0]).prop_map(Glance::Wait),
            1 => (0usize..3).prop_map(Glance::Vanish),
        ], 1..40),
        ticks in select(vec![0i64, 200, 600]),
    ) {
        const TICKS: usize = 0x1_4384_5850;

        let mut game = game();
        let settings: Attraction = game.settings(0);
        let [people, things] = [1..3u32, 3..6].map(|range| {
            range.map(|index| {
                let mut actor = Actor::new(&game, index);
                actor.functions[0x460 / 8] = itself as *const c_void;
                actor.functions[0x898 / 8] = zero_place as *const c_void;
                actor
            }).collect::<Vec<_>>()
        });
        let (mut people, mut things) = (people, things);
        let mut cell = Object::new(0x50);
        cell.set(0x44, 8u8);
        people.iter_mut().for_each(|actor| actor.actor.set(0xb8, cell.address()));
        let manager = Object::new(0x58);
        // SAFETY: the constructor of `AttractionObjectLOSManager`, in memory of its size, and a number in the image.
        unsafe {
            *game.global::<f32>(TICKS) = 1000.0;
            game.function::<unsafe extern "win64" fn(usize) -> usize>(0x140834ec0)(manager.address());
        }

        let mut ours = Glimpses::default();
        let (mut actors, mut references) = (SlotMap::<ActorKey, ()>::with_key(), SlotMap::<ReferenceKey, ()>::with_key());
        let actors: Vec<_> = people.iter().map(|_| actors.insert(())).collect();
        let references: Vec<_> = things.iter().map(|_| references.insert(())).collect();
        let mut is_there = [true; 3];
        let mut seconds = 5.0;
        let mut clock = set_time(&game, seconds);
        for step in steps {
            match step {
                Glance::Ask(_, thing) if !is_there[thing] => {}
                Glance::Ask(observer, thing) => {
                    // SAFETY: the signature of `CalculateAttractionObjectLOS`.
                    let theirs = unsafe {
                        let sees: unsafe extern "win64" fn(usize, usize, usize, f32) -> bool =
                            game.function(0x1408350f0);
                        sees(manager.address(), people[observer].address(), things[thing].address(), -1.0)
                    };
                    prop_assert_eq!(ours.sees(actors[observer], references[thing], clock), theirs);
                }
                Glance::Run(visible) => {
                    set_answers(Answers {
                        flags: visible.clone(),
                        numbers: vec![0.0, ticks as f32],
                        addresses: vec![0],
                        ..Answers::default()
                    });
                    let functions = [
                        (0x141b158f0, precise_time as *const c_void),
                        (0x140d961b0, give_handle as *const c_void),
                        (0x1400fbe70, next_hit as *const c_void),
                        (0x140408580, nothing as *const c_void),
                    ];
                    // SAFETY: the signature of `ProcessAttractionObjectLOSQueue`, and those of all in the list.
                    unsafe {
                        let run: unsafe extern "win64" fn(usize) = game.function(0x140835460);
                        replaced(&mut game, &functions, || run(manager.address()));
                    }
                    let looks = answers(|answers| answers.addresses[0]);
                    let (mut count, mut spent) = (0, 0.0);
                    ours.run(
                        &settings,
                        clock,
                        || {
                            spent += ticks as f32 * 0.001;
                            spent
                        },
                        |_, thing| {
                            let index = references.iter().position(|&other| other == thing)?;
                            is_there[index].then(|| {
                                count += 1;
                                visible[(count - 1) % visible.len()]
                            })
                        },
                    );
                    prop_assert_eq!(count, looks);
                }
                Glance::Wait(time) => {
                    seconds += time;
                    clock = set_time(&game, seconds);
                }
                Glance::Vanish(thing) => {
                    things[thing].vanish(&game);
                    is_there[thing] = false;
                }
            }
        }
    }

    /// The part of `AIProcess::UpdateDetection` that is about things: which of them attract, and which one is chosen.
    #[test]
    #[ignore = "needs the game's executable"]
    fn attraction(
        seed in any::<u32>(),
        things in vec((0usize..4, 0.0f32..900.0, prop::bool::weighted(0.7)), 0..8),
        rules in prop::array::uniform3((0.0f32..1200.0, [0.0f32..10.0, 0.0f32..10.0], any::<bool>(), prop::bool::weighted(0.2))),
        waits in vec(0.0f32..8.0, 1..5),
    ) {
        const PROCESS_LISTS: usize = 0x1_458c_ee98;
        const LOADED: usize = 0x1_459d_64c8;
        const GLIMPSES: usize = 0x1_45a5_9110;
        /// The same bit says that somebody is attracted, and that a thing attracts.
        const IS_ATTRACTIVE: u8 = 1 << 5;

        let mut game = game();
        let settings: Attraction = game.settings(0);
        let [mut observer, mut player] = [Actor::new(&game, 1), Actor::new(&game, 2)];
        observer.actor.set(0x18, IS_ATTRACTIVE);
        player.process.set(0x10, 0usize);
        set_player(&game, player.address());
        let [mut lists, loaded] = [Object::new(0x80), Object::new(0x200)];
        lists.set(0x30, true);

        // The game keeps when each keyword pauses by its address, for as long as the process runs. So they are never
        // used again.
        let keywords: Vec<usize> = (0..4).map(|_| std::mem::ManuallyDrop::new(Object::new(0x20)).address()).collect();
        let originals: Vec<_> = rules.iter().map(|&(radius, [min, more], needs_sight, is_for_fights)| {
            let mut rule = Object::new(0x40);
            rule.set(0x20, [radius, min, min + more]);
            rule.set(0x2c, [needs_sight, is_for_fights]);
            rule
        }).collect();
        let rules: Vec<_> = rules.iter().map(|&(radius, [min_delay, more], needs_sight, is_combat_target)| {
            AttractionRule { radius, min_delay, max_delay: min_delay + more, needs_sight, is_combat_target }
        }).collect();
        let people: Vec<_> = (3u32..).zip(&things).map(|(index, _)| {
            let mut thing = Actor::new(&game, index);
            thing.actor.set(0x18, IS_ATTRACTIVE);
            thing
        }).collect();
        let mut references = SlotMap::<ReferenceKey, ()>::with_key();
        let keys: Vec<_> = things.iter().map(|_| references.insert(())).collect();
        let candidates: Vec<_> = keys.iter().zip(&things).map(|(&thing, &(keyword, distance, _))| Candidate {
            thing,
            keyword: Link::<Keyword>::new(FormId(keyword as u32 + 1)),
            rule: rules.get(keyword),
            distance_squared: distance * distance,
        }).collect();

        let mut table = vec![people.len(), originals.len()];
        table.extend(people.iter().map(Actor::address));
        table.extend(things.iter().map(|&(keyword, ..)| keywords[keyword]));
        table.extend(&keywords);
        table.extend(originals.iter().map(Object::address));
        set_answers(Answers {
            addresses: table,
            numbers: things.iter().map(|&(_, distance, _)| distance * distance).collect(),
            flags: things.iter().map(|&(.., is_visible)| is_visible).collect(),
            ..Answers::default()
        });
        let functions = [
            (0x140e67b40, for_each_thing as *const c_void),
            (0x1403f72a0, keyword_of as *const c_void),
            (0x140568f70, rule_of as *const c_void),
            (0x14040f6f0, distance_of as *const c_void),
            (0x1408350f0, is_visible as *const c_void),
            (0x14040eff0, nothing as *const c_void),
            (0x1407e7e80, attraction_event as *const c_void),
            (0x14038ad70, nothing as *const c_void),
            (0x1407ed840, nothing as *const c_void),
        ];

        let mut pauses = Pauses::default();
        let mut random: Random = game.random(seed);
        let mut seconds = 1.0;
        for wait in waits {
            seconds += wait;
            let clock = set_time(&game, seconds);
            // SAFETY: pointers in the image, the signature of `AIProcess::UpdateDetection`, and those of all in the list.
            unsafe {
                *game.global::<usize>(PROCESS_LISTS) = lists.address();
                *game.global::<usize>(LOADED) = loaded.address();
                *game.global::<usize>(GLIMPSES) = loaded.address();
                let update: unsafe extern "win64" fn(usize, usize) = game.function(0x140e465d0);
                let (process, this) = (observer.process.address(), observer.address());
                replaced(&mut game, &functions, || update(process, this));
            }
            let chosen = pauses.choose(&settings, &candidates, clock, &mut random, |thing| {
                keys.iter().position(|&key| key == thing).is_some_and(|index| things[index].2)
            });
            let index = chosen.and_then(|chosen| keys.iter().position(|&key| key == chosen));
            prop_assert_eq!(index.map(Done::Attract).into_iter().collect::<Vec<_>>(), done());
        }
    }

    /// `ActorKnowledge::SaveGame` and `LoadGame`, with all that is in them.
    #[test]
    #[ignore = "needs the game's executable"]
    fn saves(
        known in prop::option::of((
            [any::<i16>(), any::<i16>()],
            (select(vec![Cause::Target, Cause::Projectile, Cause::Noise]), any::<[bool; 2]>(), 0usize..5),
            prop::array::uniform4(prop::array::uniform3(-1e5f32..1e5)),
            prop::array::uniform3(prop::option::of(0.0f32..100.0)),
        )),
        due in prop::option::of(0.0f32..100.0),
        [is_over, is_heard] in any::<[bool; 2]>(),
        [now, later] in [0.0f32..1000.0, 0.0f32..1000.0],
    ) {
        /// Says whether the game only counts how much it would write.
        const SAVING: usize = 0x1_45a7_35c8;
        const PARTS: [Option<BodyPart>; 5] =
            [None, Some(BodyPart::Eyes), Some(BodyPart::Head), Some(BodyPart::Torso), Some(BodyPart::Feet)];

        let mut game = game();
        let clock = set_time(&game, now);
        let time = |time: Option<f32>| time.map_or(TimeStamp::NEVER, |time| TimeStamp::from_now(time - now, clock));
        let saved = SavedKnowledge {
            observer: FormId(0x101),
            target: FormId(0x102),
            is_over,
            is_heard,
            due: due.map(|due| time(Some(due))),
            awareness: known.map(|([sight, sound], (cause, [in_sight, unobstructed], part), places, times)| {
                let [unobstructed_place, visible_place, noticed_place, suspicious_place] = places.map(Vec3::from_array);
                let [unobstructed_at, noticed_at, looked_at] = times.map(time);
                Awareness {
                    levels: Levels { sight, sound },
                    cause, in_sight, unobstructed, visible_part: PARTS[part],
                    unobstructed_place, visible_place, noticed_place, suspicious_place,
                    unobstructed_at, noticed_at, looked_at,
                }
            }),
        };

        let people = [Actor::new(&game, 1), Actor::new(&game, 2)];
        let mut knowledge = Object::new(0x58);
        knowledge.set(0x10, people.each_ref().map(Actor::handle));
        knowledge.set(0x48, u32::from(is_over) | u32::from(is_heard) << 1);
        let raw = |time: TimeStamp| if time == TimeStamp::NEVER { f32::MIN } else { now - time.elapsed(clock) };
        knowledge.set(0x4c, saved.due.map_or(f32::MIN, raw));
        let mut state = Object::new(0x58);
        if let Some(awareness) = &saved.awareness {
            let mut their_state = State::of(awareness, clock);
            their_state.set_times([awareness.unobstructed_at, awareness.noticed_at, awareness.looked_at].map(raw));
            state.set(0, their_state);
            knowledge.set(0x28, state.address());
        }

        let [mut buffer, bytes, counting] = [Object::new(0x28), Object::new(0x100), Object::new(0x40)];
        buffer.set(8, bytes.address());
        buffer.set(0x10, 0x100u32);
        // SAFETY: a pointer in the image, the signature of `ActorKnowledge::SaveGame`, and that of `SaveFormID`.
        unsafe {
            *game.global::<usize>(SAVING) = counting.address();
            let save: unsafe extern "win64" fn(usize, usize) = game.function(0x140f5d8a0);
            let functions = [(0x140d09aa0, save_form as *const c_void)];
            replaced(&mut game, &functions, || save(knowledge.address(), buffer.address()));
        }
        let size = buffer.get::<u32>(0x14) as usize;
        let theirs: Vec<u8> = (0..size).map(|index| bytes.get(index)).collect();
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        saved.save(&mut writer, clock);
        prop_assert_eq!(&writer.finish(), &theirs);

        // Both read it in a game with another time.
        let clock = set_time(&game, later);
        let mut reader = Reader::new(&theirs, &numbers, 68);
        let loaded = SavedKnowledge::load(&mut reader, clock).unwrap();
        prop_assert!(reader.finish().is_ok());
        prop_assert_eq!((loaded.observer, loaded.target), (saved.observer, saved.target));
        prop_assert_eq!((loaded.is_over, loaded.is_heard), (is_over, is_heard));
        let [mut buffer, mut new] = [Object::new(0x28), Object::new(0x58)];
        buffer.set(8, bytes.address());
        buffer.set(0x20, size as u32);
        new.set(0x28, 0usize);
        // SAFETY: the signature of `ActorKnowledge::LoadGame`, and that of the one for the number of a form.
        let their_state = unsafe {
            let load: unsafe extern "win64" fn(usize, usize) = game.function(0x140f5d9e0);
            let functions = [(LOAD_FORM, load_form as *const c_void)];
            replaced(&mut game, &functions, || load(new.address(), buffer.address()));
            (new.get::<usize>(0x28) as *const State).as_ref()
        };
        prop_assert_eq!(new.get::<u32>(0x48), u32::from(is_over) | u32::from(is_heard) << 1);
        prop_assert_eq!(loaded.due.unwrap_or(TimeStamp::NEVER).elapsed(clock), later - new.get::<f32>(0x4c));
        let ours = loaded.awareness.map(|awareness| State::of(&awareness, clock));
        prop_assert_eq!(ours, their_state.map(|state| state.since(later)));
    }

    /// `DetectionLevels::Merge`.
    #[test]
    #[ignore = "needs the game's executable"]
    fn merged_levels(ours in any::<[i16; 2]>(), other in prop::array::uniform2(-5i16..5), is_near: bool) {
        let ours = if is_near { ours.map(|level| level % 5) } else { ours };
        let game = game();
        let mut theirs = ours;
        // SAFETY: the signature of `DetectionLevels::Merge`.
        let is_new = unsafe {
            let merge: unsafe extern "win64" fn(&mut [i16; 2], [i16; 2]) -> bool = game.function(0x140f5f440);
            merge(&mut theirs, other)
        };
        let mut levels = Levels { sight: ours[0], sound: ours[1] };
        prop_assert_eq!(levels.merge(Levels { sight: other[0], sound: other[1] }), is_new);
        prop_assert_eq!([levels.sight, levels.sound], theirs);
    }
}

/// One thing that happens to both in the test of glimpses.
#[derive(Clone, Debug)]
enum Glance {
    Ask(usize, usize),
    Run(Vec<bool>),
    Wait(f32),
    Vanish(usize),
}

/// The function that reads the number of a form from a save into a handle.
const LOAD_FORM: usize = 0x1_4001_de60;

extern "win64" fn precise_time() -> i64 {
    answers(|answers| {
        answers.numbers[0] += answers.numbers[1];
        answers.numbers[0] as i64
    })
}

/// `TES::Pick`: nothing is between the two, or something that is not the thing.
extern "win64" fn next_hit() -> usize {
    answers(|answers| {
        let is_visible = answers.flags[answers.addresses[0] % answers.flags.len()];
        answers.addresses[0] += 1;
        usize::from(!is_visible)
    })
}

/// Calls the game's function for each thing, as the loop over all loaded ones does.
unsafe extern "win64" fn for_each_thing(_all: usize, visitor: *const usize) {
    const VISIT: usize = 0x1_40e6_4e70;
    let things = answers(|answers| answers.addresses[2..2 + answers.addresses[0]].to_vec());
    for thing in things {
        // SAFETY: the signature of the function, which the loop gives the first thing of the visitor.
        unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize) -> u32>(VISIT)(*visitor, thing) };
    }
}

/// Which of the things it is.
fn index_of(answers: &Answers, thing: usize) -> usize {
    answers.addresses[2..].iter().position(|&other| other == thing).expect("one of the things")
}

extern "win64" fn keyword_of(thing: usize) -> usize {
    answers(|answers| answers.addresses[2 + answers.addresses[0] + index_of(answers, thing)])
}

extern "win64" fn rule_of(keyword: usize) -> usize {
    answers(|answers| {
        let keywords = &answers.addresses[2 + 2 * answers.addresses[0]..];
        let index = keywords.iter().position(|&other| other == keyword).expect("one of the keywords");
        // The last keyword has no rule.
        if index < answers.addresses[1] { keywords[4 + index] } else { 0 }
    })
}

extern "win64" fn distance_of(thing: usize) -> f32 {
    answers(|answers| answers.numbers[index_of(answers, thing)])
}

extern "win64" fn is_visible(_manager: usize, _observer: usize, thing: usize) -> bool {
    answers(|answers| answers.flags[index_of(answers, thing)])
}

extern "win64" fn attraction_event(_event: usize, _observer: usize, thing: usize) {
    answers(|answers| {
        let index = index_of(answers, thing);
        answers.done.push(Done::Attract(index));
    });
}

/// `SaveFormID`, for forms of the first plugin with small numbers.
unsafe extern "win64" fn save_form(buffer: usize, form: usize) {
    // SAFETY: the buffer of the test, which has room, and one of its actors.
    unsafe {
        let id = *((form + offset::FORM_ID) as *const u32);
        let size = (buffer + 0x14) as *mut u32;
        let data = *((buffer + 8) as *const usize) + *size as usize;
        (data as *mut [u8; 3]).write([0x40, (id >> 8) as u8, id as u8]);
        *size += 3;
    }
}

unsafe extern "win64" fn load_form(buffer: usize, handle: *mut u32) {
    // SAFETY: the buffer of the test, and the place for the result.
    unsafe {
        *((buffer + 0x24) as *mut u32) += 3;
        handle.write(1);
    }
}

/// Where a `TES` has the sky.
const SKY: usize = 0x98;

/// The type of a package for running away.
const FLEE: u8 = 0x16;

unsafe extern "win64" fn zero_place(_actor: usize, place: *mut [f32; 3], _part: u32) -> *mut [f32; 3] {
    // SAFETY: the caller gives the place for the result.
    unsafe { place.write([0.0; 3]) };
    place
}

/// `ShadowSceneNode::GetLuminanceAtPoint`.
unsafe extern "win64" fn luminance(
    _scene: usize,
    _place: usize,
    _count: usize,
    ambient: *mut f32,
    directional: *mut f32,
) -> f32 {
    let numbers = answers(|answers| answers.numbers.clone());
    // SAFETY: the caller gives the places for the results.
    unsafe {
        ambient.write(numbers[1]);
        directional.write(numbers[2]);
    }
    numbers[0]
}

/// The loop over the equipment, which adds to a number that its function has.
unsafe extern "win64" fn light_of_flashes(_process: usize, _kind: u8, sum: *const *const *mut f32) {
    // SAFETY: the third argument leads to the sum.
    unsafe { (**sum).write(answers(|answers| answers.numbers[3])) };
}

/// The loop over the equipment, which makes a list of torches. Only how many there are matters.
unsafe extern "win64" fn torch_in_hand(_process: usize, _kind: u8, list: *const usize) {
    const COUNT: usize = 0x18;
    if answers(|answers| answers.flags[0]) {
        // SAFETY: the third argument leads to the list.
        unsafe { ((*list + COUNT) as *mut u32).write(1) };
    }
}

extern "win64" fn set_torch_timer(_process: usize, seconds: f32) {
    answers(|answers| answers.numbers.push(seconds));
}

unsafe extern "win64" fn known_state(actor: usize) -> usize {
    // SAFETY: the test has put it there.
    unsafe { *((actor + 0xd00) as *const usize) }
}

unsafe extern "win64" fn most_noticed(_lists: usize, _target: usize, onlookers: *mut u32) -> i32 {
    answers(|answers| {
        // SAFETY: the caller gives the place for the result.
        unsafe { onlookers.write(answers.numbers[3] as u32) };
        answers.numbers[2] as i32
    })
}

extern "win64" fn show_meter(_text: usize, percent: f32, is_warning: bool) {
    answers(|answers| answers.done.push(Done::Meter(percent, is_warning)));
}

extern "win64" fn skill_for_level(level: i32) -> f32 {
    level as f32
}

extern "win64" fn use_skill(_player: usize, _skill: usize, amount: f32) {
    answers(|answers| answers.done.push(Done::Teach(amount)));
}

extern "win64" fn finished() {
    answers(|answers| answers.numbers.push(0.0));
}

extern "win64" fn yes() -> bool {
    true
}

/// A mind with made-up answers.
struct Made {
    questions: [bool; 9],
    fights: [bool; 3],
    others: [bool; 6],
    flight: Flight,
    can_react: bool,
    done: Vec<Done>,
}

impl Mind for Made {
    fn can_react(&mut self) -> bool {
        self.can_react
    }
    fn should_arrest(&mut self) -> bool {
        self.questions[0]
    }
    fn should_attack(&mut self) -> bool {
        self.questions[1]
    }
    fn should_help(&mut self) -> bool {
        self.questions[2]
    }
    fn is_too_near(&mut self) -> bool {
        self.questions[3]
    }
    fn should_watch_fight(&mut self) -> bool {
        self.questions[4]
    }
    fn should_warn_to_leave(&mut self) -> bool {
        self.questions[5]
    }
    fn should_report_trespass(&mut self) -> bool {
        self.questions[6]
    }
    fn should_avoid(&mut self) -> bool {
        self.questions[7]
    }
    fn should_react_to_body(&mut self) -> bool {
        self.questions[8]
    }
    fn is_fighting(&mut self) -> bool {
        self.others[0]
    }
    fn is_target_fighting(&mut self) -> bool {
        self.others[1]
    }
    fn has_killer(&mut self) -> bool {
        self.others[2]
    }
    fn is_fighting_killer(&mut self) -> bool {
        self.others[3]
    }
    fn is_near_enough_to_attack(&mut self) -> bool {
        self.others[4]
    }
    fn flight(&mut self) -> Flight {
        self.flight
    }
    fn fight(&mut self, whom: Opponent) -> bool {
        let does = self.fights[whom as usize];
        self.done.push(Done::Fight(whom, does));
        does
    }
    fn act(&mut self, action: Action) {
        self.done.push(Done::Act(action));
    }
}

macro_rules! acts {
    ($($name:ident = $action:ident;)*) => {$(
        extern "win64" fn $name(_first: usize, second: usize) -> usize {
            answers(|answers| answers.done.push(Done::Act(Action::$action)));
            second
        }
    )*};
}

acts! {
    arrest = Arrest;
    report_killer = ReportKiller;
    threaten = Threaten;
    watch = WatchFight;
    warn = WarnToLeave;
    report_trespass = ReportTrespass;
    flee = Flee;
    inspect = InspectBody;
}

/// `AIProcess::EnterCombat`, with the one to fight, or the one to help.
extern "win64" fn enter_combat(_process: usize, _observer: usize, opponent: usize, _ally: usize) -> bool {
    answers(|answers| {
        let whom = if opponent == 0 {
            Opponent::OpponentOfTarget
        } else if opponent == answers.addresses[1] {
            Opponent::Target
        } else {
            Opponent::KillerOfTarget
        };
        let does = answers.flags[13 + whom as usize];
        answers.done.push(Done::Fight(whom, does));
        does
    })
}

/// `FleePackage::AddAvoidedRef`. After the observer began to flee it is a part of that.
extern "win64" fn avoid() {
    answers(|answers| {
        if answers.done.last() != Some(&Done::Act(Action::Flee)) {
            answers.done.push(Done::Act(Action::AvoidWhileFleeing));
        }
    });
}

unsafe extern "win64" fn give_handle(_this: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the caller gives the place for the result.
    unsafe { handle.write(0) };
    handle
}

unsafe extern "win64" fn give_handle_first(handle: *mut u32, _this: usize) -> *mut u32 {
    // SAFETY: the caller gives the place for the result.
    unsafe { handle.write(0) };
    handle
}

unsafe extern "win64" fn empty_location(this: *mut [usize; 4]) -> *mut [usize; 4] {
    // SAFETY: the caller gives the place for the new object.
    unsafe { this.write([0; 4]) };
    this
}

/// Aggression and confidence.
extern "win64" fn temper() -> u32 {
    answers(|answers| answers.numbers[0] as u32)
}

/// Everything that `HandleDetection` asks and does.
const REACTIONS: [(usize, *const c_void); 36] = [
    (0x140db8920, nothing as *const c_void),
    (0x140e649b0, flag::<0> as *const c_void),
    (0x140e64360, flag::<1> as *const c_void),
    (0x140e64460, flag::<2> as *const c_void),
    (0x140e64810, flag::<3> as *const c_void),
    (0x140e64600, flag::<4> as *const c_void),
    (0x140e64c50, flag::<5> as *const c_void),
    (0x140e64940, flag::<6> as *const c_void),
    (0x140e646c0, flag::<7> as *const c_void),
    (0x140e64b40, flag::<8> as *const c_void),
    (0x140dff960, flag::<11> as *const c_void),
    (0x140dac410, flag::<12> as *const c_void),
    (0x140e3b430, enter_combat as *const c_void),
    (0x140e2cc70, nothing as *const c_void),
    (0x140d949c0, arrest as *const c_void),
    (0x141029300, report_killer as *const c_void),
    (0x140e72bb0, address::<0> as *const c_void),
    (0x140da37c0, temper as *const c_void),
    (0x140da3820, temper as *const c_void),
    (0x140411410, give_handle as *const c_void),
    (0x140f54d30, avoid as *const c_void),
    (0x140d80360, threaten as *const c_void),
    (0x1410850c0, watch as *const c_void),
    (0x1406ab230, empty_location as *const c_void),
    (0x1407268b0, nothing as *const c_void),
    (0x140d81840, warn as *const c_void),
    (0x141b41e60, nothing as *const c_void),
    (0x14008b730, nothing as *const c_void),
    (0x140d91210, report_trespass as *const c_void),
    (0x140d97220, nothing as *const c_void),
    (0x140e2a710, address::<3> as *const c_void),
    (0x14000aac0, give_handle_first as *const c_void),
    (0x140d81ce0, inspect as *const c_void),
    (0x140d89690, give_handle as *const c_void),
    (0x140e78e40, nothing as *const c_void),
    (0x140b14510, nothing as *const c_void),
];
