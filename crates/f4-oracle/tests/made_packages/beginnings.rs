//! How people begin to watch a fight or to flee.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::{
    life::LifeState,
    packages::{
        choose::{Content, MadePackage},
        made::{Bystander, Caution, Door, Flight, Interest, Memory},
        rules::{
            flags::Flags,
            kind::{Action, Kind},
        },
    },
};
use f4_core::random::Random;
use f4_forms::{
    FormId, Link,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};

use super::{
    doings::{
        END_INTERRUPTION, END_SHORT_INTERRUPTION, Me, RUNNING_PACKAGE, STOP_WATCHING, USES_FURNITURE, all_stubs,
        as_made_up, own,
    },
    escape, spectacle,
    stage::{
        COUNT, ME, Object, PEOPLE, PLAYER, World, apply, call, chance, id, key, lock, one_of, position, read, room,
        seeds, stage, things, write,
    },
    stubs::{Call, answer, calls, fake, reset, stubs, with_stubs},
};

const FIRST_PACKAGE: usize = 0x1_40e7_2bb0;
const OWN_PACKAGE: usize = 0x1_405b_37d0;
const SET_PACKAGE: usize = 0x1_40e2_a5f0;
const CHANGE_TARGET: usize = 0x1_406a_7740;
pub const KEEP_PACKAGE: usize = 0x1_40e2_bb90;
const IS_INTERRUPTION: usize = 0x1_4071_c7d0;

/// Where packages have what they are.
mod package {
    pub const FLAGS: usize = 0x20;
    pub const KIND: usize = 0x24;
    pub const ACTION: usize = 0xc0;
}

static COMMANDER: Mutex<u32> = Mutex::new(0);
/// To which doors one can go, by their place among the references.
static OPEN_WAYS: Mutex<[bool; COUNT]> = Mutex::new([false; COUNT]);
static DOORS: Mutex<Vec<Object>> = Mutex::new(Vec::new());
static ASKED_DOOR: Mutex<Object> = Mutex::new(0);

mod instead {
    use super::*;

    pub extern "win64" fn commander(_: Object, handle: &mut u32) -> Object {
        *handle = *lock(&COMMANDER);
        std::ptr::from_mut(handle).expose_provenance()
    }
    /// Shows all doors to the function that looks for one, until it takes one.
    pub extern "win64" fn each_door(
        _: Object,
        _: Object,
        position: &[f32; 3],
        reach: f32,
        _: Object,
        _: f32,
        look: extern "win64" fn(Object, Object) -> bool,
        person: Object,
    ) {
        assert_eq!((reach, *position), (4000.0, read(person, 0xd0)));
        for &door in lock(&DOORS).iter() {
            if look(door, person) {
                break;
            }
        }
    }
    /// Rooms and worlds do not matter here.
    pub extern "win64" fn distance_squared(from: Object, to: Object) -> f32 {
        let [from, to] = [from, to].map(|it| glam::Vec3::from_array(read(it, 0xd0)));
        from.distance_squared(to)
    }
    pub extern "win64" fn door_location(_: Object, location: Object, _: Object, door: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        *lock(&ASKED_DOOR) = door;
        location
    }
    pub extern "win64" fn can_go(_: Object, _: Object, _: Object, _: Object) -> bool {
        lock(&OPEN_WAYS)[things().place_of(*lock(&ASKED_DOOR))]
    }
    /// A door leads somewhere if the test says so.
    pub extern "win64" fn leads_to(door: Object) -> Object {
        read::<u32>(door, LEADS_AWAY) as usize
    }
    pub extern "win64" fn lock_of(door: Object) -> Object {
        read::<Object>(door, LOCK)
    }
}

/// Places in a door that nothing here reads, for what stand-ins give.
const LEADS_AWAY: usize = 0x108;
const LOCK: usize = 0x80;

pub fn more_stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    let more = stubs! {
        0x1_40e7_2bb0 0x1_405b_37d0 0x1_40e2_a5f0 0x1_406a_7740 0x1_40e2_bb90 0x1_4071_c7d0 0x1_4071_dfa0 0x1_40e2_9120
        0x1_40da_eec0 0x1_40d9_7220 0x1_40e7_38e0
    };
    let special = [(0x1_40e7_7d60, it::commander as *const c_void)];
    all_stubs().into_iter().chain(more.iter().copied()).chain(special).collect()
}

/// Runs something for many worlds, in which the person has a made-up process.
pub fn with_worlds(
    stubs: &[(usize, *const c_void)],
    count: u32,
    mut action: impl FnMut(&f4_oracle::game::Game, &Me, &mut Random, &World),
) {
    let mut game = stage();
    with_stubs(&mut game, stubs, |game| {
        as_made_up(|me| {
            for seed in seeds(count) {
                let mut random = Random::new(seed);
                let mut world = World::new(&mut random);
                world.has_process = true;
                apply(&world);
                write(me.object, 0x300, me.process);
                reset();
                action(game, me, &mut random, &world);
            }
        });
    });
}

/// Checks that the game has somebody leave everything else, in this order, before they watch.
fn leaves_everything(calls: &[Call], uses_furniture: bool, interrupts: bool) {
    let order = [
        (END_SHORT_INTERRUPTION, true),
        (STOP_WATCHING, true),
        (own::GET_UP, uses_furniture),
        (END_INTERRUPTION, interrupts),
        (KEEP_PACKAGE, true),
        (own::PUT_PACKAGE, true),
    ];
    let expected: Vec<usize> = order.iter().filter(|(_, is_done)| *is_done).map(|(what, _)| *what).collect();
    let did = calls.iter().map(|call| call.function).filter(|what| order.iter().any(|(it, _)| it == what));
    assert_eq!(did.collect::<Vec<_>>(), expected);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_begin_to_watch_fights_the_same() {
    const INITIATE: usize = 0x1_40d9_5240;
    const OWN: usize = 0x20;
    const MAY_WATCH: usize = 0x40;
    const TARGET: usize = 0xbc;
    const RECORD: usize = 0xe0;
    const IS_COMMANDED: usize = 0x575;
    const DATA: usize = 0x1_458c_f080;
    const IS_ENDING: usize = 0x100d;
    const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
    let caution = Caution::default();
    let (mut watches, mut own_packages) = (0, 0);
    with_worlds(&more_stubs(), 20_000, |game, me, random, world| {
        let any_kind = |random: &mut Random| {
            one_of(
                random,
                &[Kind::Custom, Kind::Custom, Kind::Flee, Kind::InGameDialogue, Kind::Travel, Kind::Spectator],
            )
        };
        let any_action = |random: &mut Random| {
            let rare =
                one_of(random, &[Action::ObserveCombat, Action::Flee, Action::FleeWithoutCombat, Action::Wander]);
            (!chance(random, 3)).then(|| if chance(random, 6) { rare } else { Action::Travel })
        };
        let make = |kind: Kind, action: Action| {
            let made = fake(0x20, &[]);
            write(made, package::KIND, kind.number());
            write(made, package::ACTION, action.number());
            made
        };
        let kind = (!chance(random, 5)).then(|| any_kind(random));
        let (own, first) = (any_action(random), any_action(random).filter(|_| chance(random, 2)));
        let may_watch = own.is_none() || !chance(random, 6);
        let (target, posture) =
            (random.below(PEOPLE as u32) as usize, if chance(random, 3) { random.below(9) } else { 0 });
        let (is_in_fight, waits_for_command, has_own_package) =
            (chance(random, 8), chance(random, 8), chance(random, 6));
        let commander = if chance(random, 8) { ME } else { COUNT };

        answer(RUNNING_PACKAGE, kind.map_or(0, |kind| make(kind, Action::Travel)));
        write(me.process, OWN, own.map_or(0, |action| make(Kind::Custom, action)));
        write(me.process, MAY_WATCH, if may_watch { 4_u8 } else { 0xfb });
        answer(FIRST_PACKAGE, first.map_or(0, |action| make(Kind::Custom, action)));
        write(me.process, TARGET, things().handles[target]);
        write(PLAYER_REFERENCE, 0, things().objects[PLAYER]);
        write(me.high, IS_COMMANDED, waits_for_command);
        *lock(&COMMANDER) = things().handles.get(commander).copied().unwrap_or_default();
        answer(own::IS_IN_FIGHT, is_in_fight.into());
        answer(own::POSTURE, posture as usize);
        let record = read::<Object>(me.object, RECORD);
        write(me.object, RECORD, room(4));
        let their_own = make(one_of(random, &[Kind::Custom, Kind::Travel]), Action::Travel);
        answer(OWN_PACKAGE, if has_own_package { their_own } else { 0 });
        let data = room(4);
        write(me.process, 0x28, data);
        let (uses_furniture, interrupts) = (chance(random, 2), chance(random, 2));
        answer(USES_FURNITURE, uses_furniture.into());
        answer(IS_INTERRUPTION, interrupts.into());
        // Nothing is told about packages that go while the game ends, and there is nobody to tell it.
        let data = room(0x210);
        write(data, IS_ENDING, true);
        write(DATA, 0, data);
        call!(game, INITIATE, fn(Object, Object), me.object, things().objects[PLAYER]);
        write(DATA, 0, 0_usize);
        write(me.object, RECORD, record);

        let calls = calls();
        let find = |function: usize| calls.iter().find(|call| call.function == function);
        let theirs = match (find(own::PUT_PACKAGE), find(SET_PACKAGE)) {
            (Some(put), None) => {
                let Some(Memory::Spectacle(new)) = Memory::new(Kind::Spectator) else { unreachable!() };
                assert_eq!(spectacle::theirs(put.arguments[1]), new);
                leaves_everything(&calls, uses_furniture, interrupts && kind.is_some());
                Interest::Watches
            }
            (None, Some(set)) => {
                assert_eq!(set.arguments[1], their_own);
                let is_custom = read::<i8>(their_own, package::KIND) == Kind::Custom.number();
                assert_eq!(find(CHANGE_TARGET).is_some(), is_custom);
                Interest::OwnPackage
            }
            _ => Interest::None,
        };
        let state = &world.things[ME];
        let bystander = Bystander {
            position: state.position,
            kind,
            actions: [own, first],
            may_watch,
            is_in_fight,
            is_commanded: commander == ME || waits_for_command,
            is_restrained: state.life == LifeState::Restrained,
            is_with_player: target == PLAYER,
            is_changing_posture: !matches!(posture, 0 | 3 | 7),
            has_own_package,
        };
        assert_eq!(bystander.interest(&caution), theirs, "{bystander:?}");
        watches += usize::from(theirs == Interest::Watches);
        own_packages += usize::from(theirs == Interest::OwnPackage);
    });
    assert!(watches > 1000 && own_packages > 300, "{watches} {own_packages}");
}

/// The place or the target of the game's package, as plain numbers: its kind, its radius or value, and the form in it.
fn their_aim(aim: Object, is_place: bool) -> Option<(u8, u32, Option<FormId>)> {
    const ROOM: u8 = 1;
    if aim == 0 {
        return None;
    }
    if !is_place {
        return Some((read(aim, 0), read(aim, 0x10), form_of_handle(read(aim, 8))));
    }
    let kind: u8 = read(aim, 8);
    let form = if kind == ROOM { Some(FormId(read(read(aim, 0x18), 0x14))) } else { form_of_handle(read(aim, 0x18)) };
    Some((kind, if kind == ROOM { 0 } else { read(aim, 0xc) }, form))
}

fn form_of_handle(handle: u32) -> Option<FormId> {
    (handle != 0).then(|| id(things().handles.iter().position(|&known| known == handle).unwrap()))
}

fn our_place(place: PackagePlace) -> (u8, u32, Option<FormId>) {
    match place.at {
        PlaceChoice::Reference(link) => (0, place.radius, link.map(|link| link.id)),
        PlaceChoice::Cell(link) => (1, place.radius, link.map(|link| link.id)),
        other => panic!("{other:?}"),
    }
}

fn our_target(target: PackageTarget) -> (u8, u32, Option<FormId>) {
    let (kind, form) = match target.who {
        TargetChoice::Reference(link) => (0, link.map(|link| link.id)),
        TargetChoice::Kind(0) => (2, None),
        other => panic!("{other:?}"),
    };
    (kind, target.value.cast_unsigned(), form)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_begin_to_flee_the_same() {
    const INITIATE: usize = 0x1_40d9_56f0;
    const DOOR_TIMER: usize = 0x98;
    let mut began = [0; 2];
    with_worlds(&more_stubs(), 20_000, |game, me, random, world| {
        let any = |random: &mut Random| {
            let place = random.below(COUNT as u32) as usize;
            (!world.things[place].is_gone && !chance(random, 3)).then_some(place)
        };
        let flees_already = chance(random, 3);
        let there = any(random).unwrap_or(PLAYER);
        let (theirs, mut older, escape) = escape::begin(game, there, 300);
        older.flags = Flags::from_bits_retain(6 | random.below(4) << 25);
        write(theirs, package::FLAGS, older.flags.bits());
        write(theirs, escape::field::SAFE_SECONDS, 3.0_f32);
        write(theirs, escape::field::FLAGS + 2, true);
        let mut made = Flight::package(FormId(0xff00_0001)).unwrap();
        if flees_already {
            made = MadePackage::older(made.id, older, Action::Travel);
            let mut escape = escape;
            (escape.safe_seconds, escape.has_escaped) = (3.0, true);
            made.memory = Some(Memory::Escape(escape));
        }
        let (danger, refuge) = (any(random), any(random));
        let cell: Object = if chance(random, 3) { read(things().objects[PLAYER], 0xb8) } else { 0 };
        let distances = [0.0, 250.9, 4000.0, -1.0, -1.0];
        let (distance, refuge_distance) = (one_of(random, &distances), one_of(random, &distances));
        let (is_first, knows_danger, is_from_fight) = (chance(random, 2), chance(random, 2), chance(random, 2));
        let (is_dead, sits) = (chance(random, 8) || world.things[ME].life.is_dead(), chance(random, 3));
        let timer = one_of(random, &[-1.0, 0.0, 7.0]);
        write(me.process, DOOR_TIMER, timer);
        answer(RUNNING_PACKAGE, if flees_already { theirs } else { fake(0x20, &[]) });
        answer(own::IS_DEAD, is_dead.into());
        answer(own::POSTURE, if sits { 3 } else { 0 });
        let object = |place: Option<usize>| place.map_or(0, |place| things().objects[place]);
        call!(
            game,
            INITIATE,
            fn(Object, Object, bool, bool, bool, Object, Object, f32, f32),
            me.object,
            object(danger),
            is_first,
            knows_danger,
            is_from_fight,
            cell,
            object(refuge),
            distance,
            refuge_distance
        );
        let calls = calls();
        let put = calls.iter().find(|call| call.function == own::PUT_PACKAGE);
        let can_flee = !is_dead && f4_ai::packages::made::can_flee(world.things[ME].life);
        assert_eq!(put.is_some(), can_flee);
        let Some(put) = put else { return };
        let theirs = put.arguments[1];
        assert_eq!(put.arguments[2] as u8 != 0, is_first && !sits);
        assert_eq!(calls.iter().any(|call| call.function == KEEP_PACKAGE), !is_first || sits);

        let given = |distance: f32| (distance >= 0.0).then_some(distance);
        let flight = Flight {
            danger: danger.map(key),
            knows_danger,
            is_from_fight,
            distance: given(distance),
            refuge: refuge.map(key),
            room: (cell != 0).then(|| Link::new(FormId(read(cell, 0x14)))),
            refuge_distance: given(refuge_distance),
        };
        flight.begin(&mut made, world);
        let Content::Older(older) = &made.content else { unreachable!() };
        let Some(Memory::Escape(escape)) = &made.memory else { unreachable!() };
        let mut their_escape = escape::theirs(theirs);
        // The original also flees from nobody, which changes nothing.
        their_escape.avoided.retain(|&danger| danger != Default::default());
        assert_eq!(*escape, their_escape, "{flight:?}");
        assert_eq!(older.target.map(our_target), their_aim(read(theirs, escape::field::TARGET), false), "{flight:?}");
        assert_eq!(older.place.map(our_place), their_aim(read(theirs, escape::field::PLACE), true), "{flight:?}");
        assert_eq!(made.package.flags, older.flags.bits());
        const IS_CREATED: u32 = 1 << 11;
        assert_eq!(read::<u32>(theirs, package::FLAGS) & !IS_CREATED, older.flags.bits() & !IS_CREATED);
        assert_eq!(read::<i32>(theirs, package::ACTION), made.action.number());
        let waits = refuge.is_none() && cell == 0 && escape.refuge.is_none() && timer <= 0.0;
        let expected = if waits { f4_ai::packages::made::TIME_BETWEEN_DOORS } else { timer };
        assert_eq!(read::<f32>(me.process, DOOR_TIMER), expected);
        began[usize::from(flees_already)] += 1;
    });
    assert!(began.iter().all(|&count| count > 300), "{began:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_flee_through_the_same_doors() {
    use instead as it;
    const FIND: usize = 0x1_40f5_45f0;
    const IS_OWNER: usize = 0x1_4047_f770;
    const HAS_KEY: usize = 0x1_40d9_0410;
    let more = stubs! { 0x1_4047_f770 0x1_40d9_0410 };
    let special = [
        (0x1_4011_25e0, it::each_door as *const c_void),
        (0x1_4040_f6f0, it::distance_squared as *const c_void),
        (0x1_4047_fc20, it::leads_to as *const c_void),
        (0x1_4047_fee0, it::lock_of as *const c_void),
        (0x1_4047_fc40, it::leads_to as *const c_void),
        (0x1_4076_8700, it::door_location as *const c_void),
        (0x1_4248_ddb0, it::can_go as *const c_void),
    ];
    let stubs: Vec<_> = more_stubs().into_iter().chain(more.iter().copied()).chain(special).collect();
    /// What doors of prisons are.
    const PRISON: usize = 0x1_459d_6f48;
    let mut found = 0;
    with_worlds(&stubs, 20_000, |game, me, random, world| {
        write(PRISON, 0, things().objects[ME]);
        // Everything but the two may stand for a door.
        let mut world = world.clone();
        for thing in &mut world.things {
            (thing.position, thing.room) = (position(random) * 0.4, 0);
            (thing.is_deleted, thing.is_disabled) = (chance(random, 12), chance(random, 12));
        }
        (world.things[ME].is_deleted, world.things[PLAYER].is_deleted) = (false, false);
        apply(&world);
        write(me.object, 0x300, me.process);
        let (is_owner, has_key) = (chance(random, 4), chance(random, 4));
        answer(IS_OWNER, is_owner.into());
        answer(HAS_KEY, has_key.into());
        let mut doors = Vec::new();
        let mut before = Vec::new();
        for (place, thing) in world.things.iter().enumerate().skip(2) {
            let object = things().objects[place];
            before.push((object, read::<u32>(object, LEADS_AWAY), read::<Object>(object, LOCK)));
            let (leads_away, is_locked, needs_key) = (!chance(random, 4), chance(random, 2), chance(random, 2));
            let lock_object = room(4);
            write(lock_object, 0x10, u8::from(is_locked));
            write(lock_object, 8, if needs_key { room(1) } else { 0 });
            write(object, LEADS_AWAY, u32::from(leads_away));
            write(object, LOCK, if chance(random, 4) && !is_locked { 0 } else { lock_object });
            lock(&OPEN_WAYS)[place] = !chance(random, 3);
            doors.push(Door {
                reference: key(place),
                position: thing.position,
                leads_away: leads_away && !thing.is_deleted && !thing.is_disabled,
                is_barred: is_locked && !is_owner && !(needs_key && has_key),
            });
        }
        *lock(&DOORS) = things().objects[2..COUNT].to_vec();
        let (theirs, _, mut escape) = escape::begin(game, PLAYER, 300);
        escape.finds_own_goal = !chance(random, 8);
        write(theirs, escape::field::FLAGS, escape.finds_own_goal);
        let danger = (!chance(random, 8)).then_some(PLAYER);
        let cell: Object = read(things().objects[PLAYER], 0xb8);
        let cell_flags: u16 = read(cell, 0x40);
        let is_in_room = chance(random, 2);
        write(cell, 0x40, cell_flags & !1 | u16::from(is_in_room));
        let object = danger.map_or(0, |place| things().objects[place]);
        let has_found = call!(game, FIND, fn(Object, Object, Object) -> bool, theirs, me.object, object);
        write(cell, 0x40, cell_flags);
        for (object, leads_away, lock) in before {
            write(object, LEADS_AWAY, leads_away);
            write(object, LOCK, lock);
        }
        let danger = danger.map(|place| (world.things[place].position, is_in_room));
        let can_go = |door| {
            let place = things().keys.iter().position(|&known| known == door).unwrap();
            lock(&OPEN_WAYS)[place]
        };
        let ours = escape.find_door(world.things[ME].position, danger, doors.iter().copied(), can_go);
        assert_eq!(
            ours,
            has_found,
            "{danger:?} from {}, {:?} {doors:?}",
            world.things[ME].position,
            escape::theirs(theirs).door
        );
        assert_eq!(escape, escape::theirs(theirs), "{doors:?}");
        found += usize::from(ours);
    });
    assert!(found > 3000, "{found}");
}
