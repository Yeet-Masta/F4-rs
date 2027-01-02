//! Sitting, sleeping, and idle markers, as procedures of a package of their own.

use f4_ai::packages::{
    choose::Closeness,
    places::Kind,
    tree::Outcome,
    tree::live::{idle_marker::AtMarker, rest::Rest},
};
use f4_oracle::game::Game;

use super::{
    original::{self, Object, get, put, room, usage},
    sandbox::{Frame, INPUT, habits, prepared, their_marker, their_rest},
    saving, tries,
    world::{Chance, Event, World},
};

/// How closely the game can look at somebody. It mostly does so very closely here.
pub const LEVELS: [Closeness; 6] =
    [Closeness::High, Closeness::High, Closeness::High, Closeness::MiddleHigh, Closeness::MiddleLow, Closeness::Low];

/// A world on both sides, and how closely the game looks at the person.
pub fn begin(game: &Game, seed: u32, wanted: Kind) -> (World, Chance) {
    let mut chance = Chance::new(u64::from(seed) ^ 0x7777_0000);
    let mut world = World::new(seed, game.random(seed));
    world.closeness = chance.one_of(&LEVELS);
    // Something that can be used is meant most of the time.
    for number in 0..world.things.len() {
        if world.things[number].presence.kind == wanted && chance.one_in(2) {
            world.targets.push_back(number);
        }
    }
    if world.targets.is_empty() {
        world.targets.push_back(2);
    }
    original::enter(world.clone());
    (world, chance)
}

pub fn construct(game: &Game, constructor: Object, size: usize) -> Object {
    let state = room(size);
    // SAFETY: the constructor, and room for what it makes.
    unsafe { game.function::<unsafe extern "win64" fn(Object) -> Object>(constructor)(state) };
    state
}

fn pass_time(ours: &mut World) {
    ours.pass_time();
    original::with_world(World::pass_time);
}

#[test]
#[ignore = "needs private/kit"]
fn people_sit_and_sleep_alike() {
    const CONSTRUCT: Object = 0x1_406f_fda0;
    const SAVE: Object = 0x1_4070_0150;
    const LOAD: Object = 0x1_4070_0260;
    const FINISH: Object = 0x1_4070_03c0;
    /// `BGSProcedureSit` and `BGSProcedureSleep`, each with `InitExecState` and `Process`.
    const PROCEDURES: [[Object; 2]; 2] = [[0x1_406f_f200, 0x1_406f_f460], [0x1_406f_fb30, 0x1_406f_fbe0]];

    let mut game = prepared();
    let habits = habits(&game);
    let mut loads = 0;
    for seed in 1..=tries(4000) {
        let (mut world, mut chance) = begin(&game, seed, Kind::Furniture);
        let sleeps = seed % 2 == 1;
        let mut state = construct(&game, CONSTRUCT, 0x28);
        let [begin, process] = PROCEDURES[usize::from(sleeps)];
        let stage = Frame::new(state, begin);
        // Inputs are found by their second part, which is 8 bytes behind the first one.
        put(stage.inputs, 0, original::target_input() + 8);
        saving::set_input(get(stage.inputs, 0));
        let mut ours = Rest::new(INPUT, sleeps);
        for frame in 0..40 {
            pass_time(&mut world);
            let theirs = stage.go_on(&game, process);
            let their_events = original::take_events();
            let outcome = ours.go_on(&mut world, &habits);
            assert_eq!(original::comparable(&mut world), their_events, "{seed}, {frame}");
            assert_eq!(outcome, theirs, "{seed}, {frame}");
            assert_eq!(ours, their_rest(state), "{seed}, {frame}");

            if !chance.one_in(20) {
                continue;
            }
            // Older saves do not say whether people take reserved places.
            let bytes = saving::our_bytes(|writer| ours.save(&world, writer));
            assert_eq!(bytes, saving::their_bytes(&game, SAVE, state));
            let (version, bytes) = if chance.one_in(4) {
                (saving::OLD_VERSION, [&bytes[..2], &bytes[3..]].concat())
            } else {
                (saving::VERSION, bytes)
            };
            world.has_input = !chance.one_in(4);
            original::with_world(|theirs| theirs.has_input = world.has_input);
            state = construct(&game, CONSTRUCT, 0x28);
            let buffer = saving::their_load(&mut game, LOAD, state, &bytes, version, false);
            ours = saving::our_load(&bytes, version, |reader| Rest::load(&world, reader));
            assert_eq!(ours, their_rest(state), "{seed}, {frame}");
            put(stage.context, 8, state);
            saving::finish(&game, FINISH, state, buffer);
            world.aimed = None;
            ours.finish_loading(0, &mut world);
            // Without its input, the game begins again with the first one in the next frame, and we do at once.
            if world.has_input {
                assert_eq!(ours, their_rest(state), "{seed}, {frame}");
                let usage: Object = get(state, 0x10);
                let aimed = (usage != 0).then(|| original::target_of(get(usage, usage::TARGET)));
                assert_eq!(world.aimed, aimed);
            }
            loads += 1;
        }
    }
    assert!(loads > 1000, "only {loads} were loaded");
}

#[test]
#[ignore = "needs private/kit"]
fn people_use_idle_markers_alike() {
    const CONSTRUCT: Object = 0x1_4070_9830;
    const SAVE: Object = 0x1_4070_9b90;
    const LOAD: Object = 0x1_4070_9d00;
    const BEGIN: Object = 0x1_4070_9500;
    const PROCESS: Object = 0x1_4070_9620;
    const STOP: Object = 0x1_4070_9a10;
    /// What the game does when somebody asks the person for a new idle.
    const ASKED: Object = 0x1_4070_9a70;

    let mut game = prepared();
    let habits = habits(&game);
    let mut idles = 0;
    for seed in 1..=tries(4000) {
        let (mut world, mut chance) = begin(&game, seed, Kind::IdleMarker);
        let mut state = construct(&game, CONSTRUCT, 0x48);
        let stage = Frame::new(state, BEGIN);
        put(stage.inputs, 0, original::target_input() + 8);
        let mut ours = AtMarker::default();
        let is_there = chance.one_in(2);
        ours.is_there = is_there;
        let mut is_known = true;
        put(state, 0x40, is_there);
        for frame in 0..40 {
            pass_time(&mut world);
            let theirs = stage.go_on(&game, PROCESS);
            let their_events = original::take_events();
            let outcome = ours.go_on(Some(0), &mut world, &habits);
            let events = original::comparable(&mut world);
            assert_eq!(events, their_events, "{seed}, {frame}");
            assert_eq!(outcome, theirs, "{seed}, {frame}");
            // After loading, the game only knows whose marker it is once they have gone on with it.
            is_known |= outcome != Outcome::Failed;
            if is_known && chance.one_in(4) {
                // Others are asked as well, which does not matter.
                let who = original::thing(if chance.one_in(4) { 1 } else { 0 });
                // SAFETY: the signature is that of the original. The event begins with who it is about.
                unsafe {
                    game.function::<unsafe extern "win64" fn(Object, &Object, Object) -> u32>(ASKED)(
                        state + 8,
                        &who,
                        0,
                    );
                }
                if who == original::thing(0) {
                    ours.renew_idle(&world);
                }
            }
            idles += events.iter().filter(|event| matches!(event, Event::Play(Some(_)))).count();
            let mut theirs = their_marker(state);
            // The game forgets a marker that is gone at some time, but not always at the same one.
            let is_here = |key: &_| world.here(world.number(*key)).is_some();
            (ours.marker, theirs.marker) = (ours.marker.filter(is_here), theirs.marker.filter(is_here));
            assert_eq!(ours, theirs, "{seed}, {frame}");

            if chance.one_in(20) {
                let bytes = saving::our_bytes(|writer| ours.save(&world, writer));
                assert_eq!(bytes, saving::their_bytes(&game, SAVE, state), "{seed}, {frame}");
                state = construct(&game, CONSTRUCT, 0x48);
                saving::their_load(&mut game, LOAD, state, &bytes, saving::VERSION, false);
                ours = saving::our_load(&bytes, saving::VERSION, |reader| AtMarker::load(&world, reader));
                assert_eq!(ours, their_marker(state), "{seed}, {frame}");
                is_known = false;
                put(stage.context, 8, state);
            }
        }
        let context = original::thing(0);
        // SAFETY: the signature is that of the original. What it gets begins with the actor.
        unsafe { game.function::<unsafe extern "win64" fn(Object, &Object)>(STOP)(state, &context) };
        ours.stop(&mut world);
        assert_eq!(original::comparable(&mut world), original::take_events());
    }
    assert!(idles > 200, "people played only {idles} idles");
}
