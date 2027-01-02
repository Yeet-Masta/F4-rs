//! People who keep away from something without a fight, for each level of attention.

use std::ffi::c_void;

use f4_ai::packages::{
    made::Flight,
    old::{
        deeds::Deed,
        keep_away::{Distant, Shy, flee_far},
        steps::use_unseen,
    },
};
use f4_core::random::Random;
use f4_world::ReferenceKey;

use super::{
    doings::{
        END_INTERRUPTION, GO_ON, IS_WAY_DONE, Me, PLAY_ACTION, RUNNING_PACKAGE, TAKE_TARGET, all_stubs, as_made_up,
        deed, instead as general, own,
    },
    stage::{
        COUNT, ME, Object, PEOPLE, World, apply, call, chance, key, lock, one_of, position, read, room, seeds, stage,
        things, write,
    },
    stubs::{Call, answer, calls, fake, reset, stub, stubs, with_stubs},
};

const AVOID: usize = 0x1_40f5_4d30;
const IS_OVERLOADED: usize = 0x1_40d8_7240;
const PLACE_RADIUS: usize = 0x1_4071_a940;
const TARGET_RADIUS: usize = 0x1_4072_95d0;
const COMPLETE: usize = 0x1_40e2_a1f0;
const CHOOSE: usize = 0x1_40e2_8f80;
const AS_FLIGHT: usize = 0x1_4293_6c62;
const FIND_PLACE_FAR: usize = 0x1_40e2_ce60;
const IS_AT_PLACE: usize = 0x1_5000_0001;

/// Gives the handle of the target that the package names, which is in the target itself here.
extern "win64" fn named_target(target: Object, handle: &mut u32) -> Object {
    *handle = read(target, 8);
    std::ptr::from_mut(handle).expose_provenance()
}

fn shy_stubs() -> Vec<(usize, *const c_void)> {
    let more = stubs! {
        0x1_40f5_4d30 0x1_40d8_7240 0x1_4071_a940 0x1_4072_95d0 0x1_40e2_8f80 0x1_4293_6c62 0x1_40e7_2bb0 0x1_40e2_9280
        0x1_40e2_d190 0x1_40e3_bc40 0x1_4071_a3c0 0x1_4071_a5e0 0x1_40e2_ce60
    };
    let special = [(0x1_4072_a210, named_target as *const c_void)];
    all_stubs().into_iter().chain(more.iter().copied()).chain(special).collect()
}

/// Gives the game somebody who keeps away from something, and says the same for ours.
fn set(me: &Me, random: &mut Random, world: &World) -> Shy {
    const TARGET: usize = 0xbc;
    const PLACE: usize = 0xc0;
    const PACKAGE_TARGET: usize = 0x40;
    const FLAGS: usize = 0x20;
    const KIND: usize = 0x24;
    const FLEES: u8 = 22;
    let any = |random: &mut Random| {
        let place = random.below(COUNT as u32) as usize;
        (!world.things[place].is_gone && !chance(random, 3)).then_some(place)
    };
    let distant = |place: usize| {
        let distance_squared = world.things[place].position.distance_squared(world.things[ME].position);
        Distant { reference: key(place), is_person: place < PEOPLE, distance_squared }
    };
    let handle = |place: Option<usize>| place.map_or(0, |place| things().handles[place]);
    let (target, refuge, named) = (any(random), any(random), any(random));
    let [distance, refuge_distance] = [0; 2].map(|_| one_of(random, &[1, 200, 900, 2500]));
    let has_package_target = !chance(random, 4);
    let flags = random.below(8) & !1;
    let (is_overloaded, is_at_place, has_arrived) = (chance(random, 8), chance(random, 2), chance(random, 2));

    write(me.process, TARGET, handle(target));
    write(me.process, PLACE, handle(refuge));
    let package = fake(0x20, &[(0x250, stub::<IS_AT_PLACE> as *const c_void)]);
    let package_target = room(4);
    write(package_target, 8, handle(named));
    write(package, PACKAGE_TARGET, if has_package_target { package_target } else { 0 });
    write(package, FLAGS, flags);
    write(package, KIND, FLEES);
    write(me.process, 0x20, package);
    write(me.high, 0x571, true);
    reset();
    *lock(&general::FLIGHT) = None;
    answer(RUNNING_PACKAGE, package);
    answer(AS_FLIGHT, package);
    answer(IS_OVERLOADED, is_overloaded.into());
    answer(PLACE_RADIUS, refuge_distance as usize);
    answer(TARGET_RADIUS, distance as usize);
    answer(IS_WAY_DONE, has_arrived.into());
    answer(IS_AT_PLACE, is_at_place.into());
    answer(0x1_4006_b2a0, room(0x400));
    Shy {
        person: key(ME),
        had_target: target.is_some(),
        target: target.map(distant),
        named_target: named.filter(|_| has_package_target).map(key),
        refuge: refuge.map(distant),
        distance: has_package_target.then_some(distance as f32),
        refuge_distance: refuge_distance as f32,
        is_at_place,
        has_arrived,
        is_overloaded,
        ends: flags & 0b110 != 0,
    }
}

/// What the game did, in our words.
fn what_they_did(calls: &[Call]) -> Vec<Deed> {
    let person = |object: Object| (object != 0).then(|| key(things().place_of(object)));
    let given = |distance: f32| (distance >= 0.0).then_some(distance);
    let mut did = Vec::new();
    let mut completes = false;
    for call in calls {
        did.push(match call.function {
            own::FLEE => {
                let (danger, [is_first, knows_danger, is_from_fight], [cell, refuge], [distance, refuge_distance]) =
                    lock(&general::FLIGHT).take().unwrap();
                assert!(is_first && cell == 0);
                Deed::Flee(Flight {
                    danger: person(danger),
                    knows_danger,
                    is_from_fight,
                    distance: given(distance),
                    refuge: person(refuge),
                    room: None,
                    refuge_distance: given(refuge_distance),
                })
            }
            AVOID => {
                // The game passes a place in its own memory, in which the handle is gone by now.
                continue;
            }
            PLAY_ACTION => Deed::PlayIdle,
            COMPLETE => {
                completes = true;
                continue;
            }
            GO_ON if completes => continue,
            CHOOSE => Deed::Finish,
            FIND_PLACE_FAR => Deed::FindPlace,
            TAKE_TARGET if call.pointed == 0 => continue,
            _ => match deed(call) {
                Some(deed) => deed,
                None => continue,
            },
        });
    }
    did
}

/// Compares a function of the game with ours for many people.
fn compare(function: usize, ours: impl Fn(&Shy) -> Vec<Deed>, least: usize) {
    let mut game = stage();
    let mut fled = 0;
    with_stubs(&mut game, &shy_stubs(), |game| {
        as_made_up(|me| {
            for seed in seeds(8000) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                world.has_process = true;
                (world.things[ME].is_paralyzed, world.things[ME].life) = (false, f4_ai::life::LifeState::Alive);
                world.things[ME].knocked_down = f4_ai::life::KnockedDown::No;
                for thing in &mut world.things {
                    (thing.is_deleted, thing.is_disabled, thing.room) = (false, false, 0);
                    thing.position = position(&mut random);
                }
                apply(&world);
                write(me.object, 0x300, me.process);
                let shy = set(me, &mut random, &world);
                call!(game, function, fn(Object, Object), me.process, me.object);
                let calls = calls();
                let avoids = calls.iter().any(|call| call.function == AVOID);
                let theirs = what_they_did(&calls);
                let mut ours = ours(&shy);
                let count = ours.len();
                ours.retain(|deed| !matches!(deed, Deed::Avoid(_)));
                let flees = ours.iter().any(|deed| matches!(deed, Deed::Flee(_)));
                let adds: Option<ReferenceKey> = ours.iter().find_map(|deed| match deed {
                    Deed::Flee(flight) => flight.danger.filter(|&danger| danger != key(ME) || count == ours.len()),
                    _ => None,
                });
                assert_eq!(ours, theirs, "seed {seed}: {shy:?}");
                // Who is the danger of a flight is avoided already.
                assert!(!avoids || flees && (adds.is_some() || count > ours.len()), "seed {seed}: {shy:?}");
                fled += usize::from(flees);
            }
        });
    });
    assert!(fled >= least, "{fled}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_keep_away_the_same_in_sight() {
    compare(0x1_40e5_4a30, Shy::keep_away, 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_keep_away_the_same_nearby() {
    compare(0x1_40e8_0940, Shy::keep_away_near, 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_keep_away_the_same_far_away() {
    compare(0x1_40e2_fa20, Shy::keep_away_far, 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_stop_to_flee_the_same_far_away() {
    const FLEE: usize = 0x1_40e2_aa30;
    let mut game = stage();
    with_stubs(&mut game, &shy_stubs(), |game| {
        for is_at_place in [false, true] {
            let process = room(0x40);
            write(process, 0x20, fake(0x20, &[(0x250, stub::<IS_AT_PLACE> as *const c_void)]));
            reset();
            answer(IS_AT_PLACE, is_at_place.into());
            call!(game, FLEE, fn(Object, Object), process, things().objects[ME]);
            let ends = calls().iter().any(|call| call.function == END_INTERRUPTION);
            assert_eq!(flee_far(is_at_place), if ends { vec![Deed::EndInterruption] } else { Vec::new() });
            assert_eq!(ends, is_at_place);
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn people_use_things_the_same_far_away() {
    const USE: usize = 0x1_40e3_0010;
    let mut game = stage();
    with_stubs(&mut game, &shy_stubs(), |game| {
        for (is_at_place, ends) in [(false, false), (false, true), (true, false), (true, true)] {
            let (process, package) = (room(0x40), fake(0x20, &[(0x250, stub::<IS_AT_PLACE> as *const c_void)]));
            write(package, 0x20, if ends { 1_u32 << 2 } else { 3 });
            write(process, 0x20, package);
            reset();
            answer(IS_AT_PLACE, is_at_place.into());
            call!(game, USE, fn(Object, Object) -> bool, process, things().objects[ME]);
            let theirs: Vec<Deed> = calls().iter().filter_map(deed).collect();
            assert_eq!(use_unseen(is_at_place, ends).into_iter().collect::<Vec<_>>(), theirs);
        }
    });
}
