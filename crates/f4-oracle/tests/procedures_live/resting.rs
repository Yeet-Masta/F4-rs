//! Sitting, sleeping, and idle markers, as procedures of a package of their own.

use f4_ai::packages::{
    choose::Closeness,
    places::Kind,
    tree::live::{idle_marker::AtMarker, rest::Rest},
};
use f4_oracle::game::Game;

use super::{
    original::{self, Object, put, room},
    sandbox::{INPUT, Stage_, habits, prepared, their_marker, their_rest},
    tries,
    world::{Chance, Event, World},
};

/// How closely the game can look at somebody. It mostly does so very closely here.
pub const LEVELS: [Closeness; 6] = [
    Closeness::High,
    Closeness::High,
    Closeness::High,
    Closeness::MiddleHigh,
    Closeness::MiddleLow,
    Closeness::Low,
];

/// A world on both sides, and how closely the game looks at the person.
fn begin(game: &Game, seed: u32, wanted: Kind) -> (World, Chance) {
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

fn pass_time(ours: &mut World) {
    ours.pass_time();
    original::with_world(World::pass_time);
}

#[test]
#[ignore = "needs private/kit"]
fn people_sit_and_sleep_alike() {
    const CONSTRUCT: Object = 0x1_406f_fda0;
    /// `BGSProcedureSit` and `BGSProcedureSleep`, each with `InitExecState` and `Process`.
    const PROCEDURES: [[Object; 2]; 2] =
        [[0x1_406f_f200, 0x1_406f_f460], [0x1_406f_fb30, 0x1_406f_fbe0]];

    let game = prepared();
    let habits = habits(&game);
    for seed in 1..=tries(4000) {
        let (mut world, _) = begin(&game, seed, Kind::Furniture);
        let sleeps = seed % 2 == 1;
        let state = room(0x28);
        // SAFETY: the constructor, and room for what it makes.
        unsafe { game.function::<unsafe extern "win64" fn(Object) -> Object>(CONSTRUCT)(state) };
        let [begin, process] = PROCEDURES[usize::from(sleeps)];
        let stage = Stage_::new(state, begin);
        // Inputs are found by their second part, which is 8 bytes behind the first one.
        put(stage.inputs, 0, original::target_input() + 8);
        let mut ours = Rest::new(INPUT, sleeps);
        for frame in 0..40 {
            pass_time(&mut world);
            let theirs = stage.go_on(&game, process);
            let their_events = original::take_events();
            let outcome = ours.go_on(&mut world, &habits);
            assert_eq!(original::comparable(&mut world), their_events, "{seed}, {frame}: {ours:#?} {:?} {:?}", original::with_world(|w| (w.posture, w.occupied, w.targets.clone(), w.things.iter().map(|t| t.is_gone).collect::<Vec<_>>())), (world.posture, world.occupied, world.targets.clone(), world.things.iter().map(|t| t.is_gone).collect::<Vec<_>>()));
            assert_eq!(outcome, theirs, "{seed}, {frame}");
            assert_eq!(ours, their_rest(state), "{seed}, {frame}");
        }
    }
}

#[test]
#[ignore = "needs private/kit"]
fn people_use_idle_markers_alike() {
    const CONSTRUCT: Object = 0x1_4070_9830;
    const BEGIN: Object = 0x1_4070_9500;
    const PROCESS: Object = 0x1_4070_9620;
    const STOP: Object = 0x1_4070_9a10;
    /// What the game does when somebody asks the person for a new idle.
    const ASKED: Object = 0x1_4070_9a70;

    let game = prepared();
    let habits = habits(&game);
    let mut idles = 0;
    let mut counts = std::collections::BTreeMap::<String, u32>::new();
    for seed in 1..=tries(4000) {
        let (mut world, mut chance) = begin(&game, seed, Kind::IdleMarker);
        let state = room(0x48);
        // SAFETY: the constructor, and room for what it makes.
        unsafe { game.function::<unsafe extern "win64" fn(Object) -> Object>(CONSTRUCT)(state) };
        let stage = Stage_::new(state, BEGIN);
        put(stage.inputs, 0, original::target_input() + 8);
        let mut ours = AtMarker::default();
        let is_there = chance.one_in(2);
        ours.is_there = is_there;
        put(state, 0x40, is_there);
        for frame in 0..40 {
            pass_time(&mut world);
            let theirs = stage.go_on(&game, PROCESS);
            let their_events = original::take_events();
            let outcome = ours.go_on(Some(0), &mut world, &habits);
            let events = original::comparable(&mut world);
            assert_eq!(events, their_events, "{seed}, {frame}: {ours:#?}");
            assert_eq!(outcome, theirs, "{seed}, {frame}");
            if chance.one_in(4) {
                // Others are asked as well, which does not matter.
                let who = original::thing(if chance.one_in(4) { 1 } else { 0 });
                // SAFETY: the signature is that of the original. The event begins with who it is about.
                unsafe {
                    game.function::<unsafe extern "win64" fn(Object, &Object, Object) -> u32>(ASKED)(state + 8, &who, 0);
                }
                if who == original::thing(0) {
                    ours.renew_idle(&world);
                }
            }
            events.iter().for_each(|e| *counts.entry(super::sandbox::name(e)).or_default() += 1);
            *counts.entry(format!("{outcome:?} {:?}", world.closeness)).or_default() += 1;
            idles += events.iter().filter(|event| matches!(event, Event::Play(Some(_)))).count();
            let mut theirs = their_marker(state);
            // The game forgets a marker that is gone at some time, but not always at the same one.
            let is_here = |key: &_| world.here(world.number(*key)).is_some();
            (ours.marker, theirs.marker) = (ours.marker.filter(is_here), theirs.marker.filter(is_here));
            assert_eq!(ours, theirs, "{seed}, {frame}");
        }
        let context = original::thing(0);
        // SAFETY: the signature is that of the original. What it gets begins with the actor.
        unsafe { game.function::<unsafe extern "win64" fn(Object, &Object)>(STOP)(state, &context) };
        ours.stop(&mut world);
        assert_eq!(original::comparable(&mut world), original::take_events());
    }
    assert!(idles > 200, "{idles} {counts:?}");
}
