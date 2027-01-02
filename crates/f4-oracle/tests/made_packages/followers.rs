//! Who follows whom, and where followers appear behind somebody.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::packages::{
    old::{
        followers::{Companion, Following, Readiness, company, is_waiting, line_length, line_up},
        steps::Step,
    },
    rules::{
        flags::Flags,
        kind::{Action, Kind},
    },
};
use f4_core::random::Random;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    beginnings::{more_stubs, with_worlds},
    doings::{FOLLOWS, RUNNING_PACKAGE, own},
    stage::{
        COUNT, ME, Object, PEOPLE, PLAYER, apply, call, chance, key, lock, one_of, read, room, seeds, stage, things,
        write,
    },
    stubs::{answer, fake, reset, stubs, with_stubs},
};

const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
pub const PLAYER_PERSON: usize = 0x1_45aa_4388;
const PROCESS: usize = 0x300;
const VALUES: usize = 0x1_4006_b1f0;

/// What the stand-ins say about each person.
#[derive(Clone, Copy, Debug, Default)]
struct About {
    waits: bool,
    is_lost: bool,
    radius: f32,
    /// The first and the last of their followers in [`LISTS`].
    followers: Object,
}

static ABOUT: Mutex<[About; PEOPLE]> =
    Mutex::new([About { waits: false, is_lost: false, radius: 0.0, followers: 0 }; PEOPLE]);
/// Where the game lets followers appear.
static APPEARED: Mutex<Vec<(usize, [f32; 3])>> = Mutex::new(Vec::new());
static LINE: Mutex<Vec<Object>> = Mutex::new(Vec::new());
/// An object of a room that says whether a place is in the same one.
static ROOM: Mutex<Object> = Mutex::new(0);

/// How far the way goes on behind the door, in game units. Beyond there is another room, and nothing after that.
const WAY_ENDS: f32 = 500.0;
const OTHER_ROOM: f32 = 400.0;

/// The place on the way that is so far from the door.
fn point(distance: f32) -> Vec3 {
    Vec3::new(distance, 7.0, distance * 0.5)
}

mod instead {
    use super::*;

    fn about(person: Object) -> About {
        lock(&ABOUT)[things().place_of(person)]
    }
    pub extern "win64" fn value(owner: Object, _: Object) -> f32 {
        if about(owner - 0x58).waits { 1.0 } else { 0.0 }
    }
    pub extern "win64" fn followers(list: Object) -> Object {
        let place = things().objects.iter().position(|&object| read::<Object>(object, 0x100) == list).unwrap();
        lock(&ABOUT)[place].followers
    }
    pub extern "win64" fn mover(person: Object) -> Object {
        person
    }
    pub extern "win64" fn is_lost(person: Object) -> bool {
        about(person).is_lost
    }
    pub extern "win64" fn movement_radius(state: Object) -> f32 {
        about(state - 0x128).radius
    }
    pub extern "win64" fn radius(person: Object) -> f32 {
        about(person).radius
    }
    pub extern "win64" fn waits(person: Object) -> bool {
        about(person).waits
    }
    pub extern "win64" fn collect(_: Object, list: Object) {
        let line = lock(&LINE);
        let data = room(COUNT);
        line.iter().enumerate().for_each(|(place, &person)| write(data, place * 8, person));
        write(list, 8, data);
        write(list, 0x18, line.len() as u32);
    }
    pub extern "win64" fn location(_: Object, location: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        location
    }
    pub extern "win64" fn closest(_: Object, _: Object, _: Object, start: &mut f32) -> bool {
        *start = 3.0;
        true
    }
    pub extern "win64" fn find_point(
        _: Object,
        start: f32,
        distance: f32,
        is_forward: bool,
        _: Object,
        location: Object,
    ) -> bool {
        assert!(!is_forward && start == 3.0);
        let is_other_room = distance > OTHER_ROOM;
        write(location, 0, point(distance).to_array());
        write(*lock(&ROOM), 8, !is_other_room);
        distance <= WAY_ENDS
    }
    pub extern "win64" fn cell(_: Object) -> Object {
        ROOM_PLACE.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub static ROOM_PLACE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    pub extern "win64" fn is_same_room(room: Object, _: Object) -> bool {
        read(room, 8)
    }
    pub extern "win64" fn interface(_: Object, _: Object) -> Object {
        WAYS.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub static WAYS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    pub extern "win64" fn current_way(ways: Object, way: &mut Object) -> bool {
        *way = read(ways, 8);
        *way != 0
    }
    pub extern "win64" fn appear(person: Object, position: &[f32; 3], _: f32, _: f32) {
        lock(&APPEARED).push((things().place_of(person), *position));
    }
}

/// The stand-ins of others, but not for what is tested here.
fn without(address: usize) -> Vec<(usize, *const c_void)> {
    let player = stubs! { 0x1_40e2_cc60 0x1_40d7_f840 0x1_40e2_8f80 0x1_4072_9530 0x1_40e7_2b90 };
    let others = more_stubs().into_iter().filter(|(at, _)| *at != address && *at != FOLLOWS);
    others.chain(player.iter().copied()).collect()
}

fn write_player() {
    write(PLAYER_REFERENCE, 0, things().objects[PLAYER]);
    write(PLAYER_PERSON, 0, things().objects[PLAYER]);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_follow_the_same_people() {
    const FOLLOWS_ANYBODY: usize = 0x1_40d9_7480;
    const IS_ESCORTING: usize = 0x1_40da_7080;
    const IS_WAITING: usize = 0x1_40d7_2820;
    const COMES_ALONG: usize = 0x1_40ea_2040;
    const FOLLOWS_CLOSELY: usize = 0x1_40ea_2270;
    const NEWEST_PACKAGE: usize = 0x1_40d7_f840;
    const TARGET_OBJECT: usize = 0x1_4072_9530;
    const RECORD: usize = 0xe0;
    let mut counts = [0_usize; 6];
    with_worlds(&without(0), 20_000, |game, me, random, world| {
        write_player();
        let any = |random: &mut Random| {
            let place = if chance(random, 3) { PLAYER } else { random.below(PEOPLE as u32) as usize };
            (!world.things[place].is_gone && !chance(random, 4)).then_some(place)
        };
        let handle = |place: Option<usize>| place.map_or(0, |place| things().handles[place]);
        let kinds = [Kind::Follow, Kind::Follow, Kind::Accompany, Kind::Escort, Kind::Custom];
        let actions = [Action::Follow, Action::FollowWithEscort, Action::EscortPerson, Action::Travel];
        let kind = (!chance(random, 6)).then(|| one_of(random, &kinds));
        let action = one_of(random, &actions);
        let flags = Flags::from_bits_retain(if chance(random, 3) { 1 << 16 } else { 0 } | random.below(4) << 10);
        let (target, leader) = (any(random), any(random));
        let (counts_for_player, escorts_player, has_target) =
            (chance(random, 5), chance(random, 6), !chance(random, 5));
        let step = random.below(4);
        let (is_dead, is_for_player) = (chance(random, 8), chance(random, 2));

        let package = fake(0x20, &[]);
        if let Some(kind) = kind {
            write(package, 0x24, kind.number());
        }
        write(package, 0x20, flags.bits());
        write(package, 0x24, kind.map_or(0, Kind::number));
        write(package, 0xc0, action.number());
        write(package, 0x40, if has_target { room(4) } else { 0 });
        let given = if kind.is_some() { package } else { 0 };
        write(me.process, 0x20, given);
        write(me.process, 0x30, handle(target));
        write(me.process, 0x34, step);
        write(me.process, 0x3c, if counts_for_player && kind.is_some() { 1_u32 << 4 } else { 0 });
        write(me.process, 0xbc, handle(target));
        write(me.process, 0xb8, handle(leader));
        write(me.process, 0xe3, escorts_player);
        answer(RUNNING_PACKAGE, given);
        answer(NEWEST_PACKAGE, given);
        answer(own::IS_DEAD, is_dead.into());
        let player = things().objects[PLAYER];
        let record: Object = read(player, RECORD);
        write(player, RECORD, 0x77_usize);
        write(player, PROCESS, me.process);
        answer(TARGET_OBJECT, if is_for_player { 0x77 } else { 0 });

        let following = Following {
            kind,
            action: kind.map(|_| action),
            counts_for_player: counts_for_player && kind.is_some(),
            target: target.map(key),
            leader: leader.map(key),
            escorts_player,
        };
        let player_key = key(PLAYER);
        let asked = random.below(PEOPLE as u32) as usize;
        let person = things().objects[asked];
        let theirs = call!(game, FOLLOWS, fn(Object, Object) -> bool, me.object, person);
        assert_eq!(following.follows(key(asked), player_key), theirs, "{following:?} {asked}");

        let running = kind.map(|kind| (kind, flags.contains(Flags::IS_CREATED)));
        let anybody = call!(game, FOLLOWS_ANYBODY, fn(Object) -> bool, me.object);
        assert_eq!(following.follows_anybody(running), anybody, "{following:?} {flags:?}");

        let escorts = call!(game, IS_ESCORTING, fn(Object) -> bool, me.object);
        assert_eq!(following.is_escorting(kind, player_key), escorts, "{following:?}");

        let waiting = call!(game, IS_WAITING, fn(Object) -> bool, me.object);
        let our_step: Option<Step> = kind.map(|_| action.step_at(step));
        let our_waiting = is_waiting(kind.map(|_| action), our_step, flags);
        assert_eq!(our_waiting, waiting, "{following:?} {step}");

        let state = &world.things[ME];
        let is_restrained = state.life == f4_ai::life::LifeState::Restrained;
        let is_able = !is_dead && !state.is_disabled && !state.is_paralyzed && !is_restrained;
        let readiness = Readiness { is_able, is_waiting: waiting };
        let closely = call!(game, FOLLOWS_CLOSELY, fn(Object, Object) -> bool, player, me.object);
        assert_eq!(following.follows_closely(readiness, player_key), closely, "{following:?} {readiness:?}");

        let comes = call!(game, COMES_ALONG, fn(Object, Object) -> bool, player, me.object);
        let ours = following.comes_along(readiness, flags, has_target, is_for_player, player_key);
        assert_eq!(ours, comes, "{following:?} {readiness:?} {flags:?} {has_target} {is_for_player}");
        write(player, RECORD, record);
        write(player, PROCESS, 0_usize);
        for (count, is_so) in counts.iter_mut().zip([theirs, anybody, escorts, waiting, closely, comes]) {
            *count += usize::from(is_so);
        }
    });
    assert!(counts.iter().all(|&count| count > 300), "{counts:?}");
}

/// The functions of a class that a person has at some place, which all persons here share.
fn of_class(at: usize, place: usize) -> usize {
    let people = &things().objects[..PEOPLE];
    let function = |person: Object| read::<usize>(read(person, at), place);
    assert!(people.iter().all(|&person| function(person) == function(people[0])));
    function(people[0])
}

/// What ours finds about somebody.
fn about(person: ReferenceKey) -> About {
    let place = things().keys.iter().position(|&known| known == person).unwrap();
    lock(&ABOUT)[place]
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_people_come_along() {
    const COLLECT: usize = 0x1_40d8_5b20;
    const LINE_LENGTH: usize = 0x1_40d8_5e50;
    let mut game = stage();
    let (mut largest, mut total) = (0, 0);
    let special = [
        (0x1_4008_91b0, instead::followers as *const c_void),
        (of_class(0x58, 8), instead::value as *const c_void),
        (0x1_40da_dfb0, instead::mover as *const c_void),
        (0x1_40f2_0970, instead::is_lost as *const c_void),
        (of_class(0x128, 0x58), instead::movement_radius as *const c_void),
    ];
    let more = stubs! { 0x1_4006_b1f0 };
    let stubs: Vec<_> = more.iter().copied().chain(special).collect();
    with_stubs(&mut game, &stubs, |game| {
        for seed in seeds(5000) {
            let mut random = Random::new(seed);
            let world = super::stage::World::new(&mut random);
            apply(&world);
            reset();
            answer(VALUES, room(0x60));
            let mut lists = Vec::new();
            let has_mind: Vec<bool> = (0..PEOPLE).map(|_| !chance(&mut random, 5)).collect();
            for (place, &has_mind) in has_mind.iter().enumerate() {
                let people: Vec<usize> = (0..random.below(4)).map(|_| random.below(PEOPLE as u32) as usize).collect();
                let (list, data) = (room(8), room(4));
                people.iter().enumerate().for_each(|(at, &it)| write(data, at * 8, things().handles[it]));
                write(list, 0x18, data);
                write(list, 0x28, people.len() as u32);
                let about = About {
                    waits: chance(&mut random, 4),
                    is_lost: chance(&mut random, 4),
                    radius: random.between(1.0, 90.0),
                    followers: if people.is_empty() { 0 } else { list },
                };
                lock(&ABOUT)[place] = about;
                write(things().objects[place], PROCESS, if has_mind { room(1) } else { 0 });
                lists.push(people);
            }
            // A list with room for everybody, so that the game does not ask for more.
            let (list, data) = (room(8), room(0x20));
            write(list, 8, data);
            write(list, 0x10, 0x20_u32);
            let has_any = call!(game, COLLECT, fn(Object, Object) -> bool, things().objects[ME], list);
            let count: u32 = read(list, 0x18);
            let theirs: Vec<Object> = (0..count as usize).map(|place| read(data, place * 8)).collect();
            let followers = |person: ReferenceKey| {
                let place = things().keys.iter().position(|&known| known == person).unwrap();
                let there = lists[place].iter().filter(|&&it| !world.things[it].is_gone && has_mind[it]);
                there.map(|&it| key(it)).collect()
            };
            let ours = company(key(ME), followers, |person| about(person).waits);
            let theirs: Vec<_> = theirs.into_iter().map(|person| key(things().place_of(person))).collect();
            assert_eq!(ours, theirs, "seed {seed}: {lists:?}");
            assert_eq!(has_any, !ours.is_empty());
            (largest, total) = (largest.max(ours.len()), total + ours.len());

            let spacing = one_of(&mut random, &[0.0, 30.0, 200.0]);
            let length = call!(game, LINE_LENGTH, fn(Object, Object, f32) -> f32, things().objects[ME], list, spacing);
            let companions: Vec<_> = ours.iter().map(|&it| (about(it).radius, !about(it).is_lost)).collect();
            assert_eq!(line_length(about(key(ME)).radius, &companions, spacing), length, "seed {seed}");
        }
        things().objects[..PEOPLE].iter().for_each(|&person| write(person, PROCESS, 0_usize));
    });
    assert!(largest >= PEOPLE - 1 && total > 3000, "{largest} {total}");
}

#[test]
#[ignore = "needs the game's executable"]
fn followers_appear_at_the_same_places() {
    const WARP: usize = 0x1_40d8_52d0;
    const CONTROLLER: usize = 0x318;
    const IS_TRAVELING: usize = 0xdfc;
    let mut game = stage();
    let special = [
        (0x1_40d8_5b20, instead::collect as *const c_void),
        (0x1_40db_0a90, instead::radius as *const c_void),
        (0x1_40d7_2820, instead::waits as *const c_void),
        (0x1_4076_8860, instead::location as *const c_void),
        (0x1_4249_e3b0, instead::closest as *const c_void),
        (0x1_4249_eed0, instead::find_point as *const c_void),
        (0x1_4248_9a50, instead::cell as *const c_void),
        (0x1_40d7_7c50, instead::appear as *const c_void),
    ];
    let more = stubs! {
        0x1_41b1_0d50 0x1_41b1_14b0 0x1_40e9_9520 0x1_4249_c410 0x1_4249_c4f0 0x1_4248_8da0 0x1_4248_91c0
    };
    let stubs: Vec<_> = more.iter().copied().chain(special).collect();
    let mut appeared = 0;
    with_stubs(&mut game, &stubs, |game| {
        use std::sync::atomic::Ordering::Relaxed;
        write_player();
        let room_object = fake(2, &[(0x58, instead::is_same_room as *const c_void)]);
        *lock(&ROOM) = room_object;
        let holder = room(1);
        write(holder, 0, room_object);
        instead::ROOM_PLACE.store(holder, Relaxed);
        let ways = fake(2, &[(0x10, instead::current_way as *const c_void)]);
        instead::WAYS.store(ways, Relaxed);
        let me = things().objects[ME];
        let controller: Object = read(me, CONTROLLER);
        for seed in seeds(5000) {
            let mut random = Random::new(seed);
            let world = super::stage::World::new(&mut random);
            apply(&world);
            reset();
            let way = room(0x20);
            write(way, 0, 9_u32);
            write(ways, 8, way);
            let own = fake(4, &[(0x18, instead::interface as *const c_void)]);
            write(own, 8, 9_u32);
            write(me, CONTROLLER, own);
            for place in 0..PEOPLE {
                lock(&ABOUT)[place] =
                    About { waits: chance(&mut random, 5), radius: random.between(5.0, 60.0), ..About::default() };
                write(things().objects[place], PROCESS, room(0x20));
            }
            let line: Vec<usize> = (1..PEOPLE).filter(|_| !chance(&mut random, 3)).collect();
            *lock(&LINE) = line.iter().map(|&place| things().objects[place]).collect();
            let has_spacing = chance(&mut random, 2);
            write(things().objects[PLAYER], IS_TRAVELING, 0_u8);
            let place = [900.0_f32, -20.0, 3.0];
            call!(
                game,
                WARP,
                fn(Object, &[f32; 3], f32, f32, Object, Object, bool, bool),
                me,
                &place,
                0.5,
                0.0,
                0,
                0,
                has_spacing,
                true
            );
            let theirs = std::mem::take(&mut *lock(&APPEARED));
            let companions: Vec<_> = line
                .iter()
                .map(|&place| {
                    let (thing, about) = (&world.things[place], lock(&ABOUT)[place]);
                    let is_there = !thing.is_disabled && !thing.is_deleted && !thing.life.is_dead();
                    Companion { person: key(place), radius: about.radius, comes: is_there && !about.waits }
                })
                .collect();
            let spacing = if has_spacing { f4_ai::packages::old::followers::Spacing::default().at_doors } else { 0.0 };
            let radius = lock(&ABOUT)[ME].radius;
            let on_way = |distance: f32| (distance <= OTHER_ROOM).then(|| point(distance));
            let ours = line_up(Vec3::from_array(place), radius, &companions, spacing, on_way);
            let theirs: Vec<_> = theirs.into_iter().map(|(it, at)| (key(it), Vec3::from_array(at))).collect();
            assert_eq!(ours, theirs, "seed {seed}: {companions:?}");
            appeared += ours.len();
        }
        write(me, CONTROLLER, controller);
        things().objects[..PEOPLE].iter().for_each(|&person| write(person, PROCESS, 0_usize));
    });
    assert!(appeared > 3000, "{appeared}");
}
