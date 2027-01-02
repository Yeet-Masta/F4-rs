//! The lists of followers go through the same changes, and everybody who comes along is the same.

use std::{
    ffi::c_void,
    sync::{Mutex, OnceLock},
};

use f4_ai::packages::{
    old::lists::{FollowerLists, Joining, ListedFollower},
    rules::kind::Kind,
};
use f4_core::random::Random;
use f4_world::ReferenceKey;

use super::{
    stage::{
        Object, PEOPLE, PLAYER, World, apply, call, chance, key, lock, one_of, read, room, seeds, stage, things, write,
    },
    stubs::with_stubs,
};

const EXTRA_DATA: usize = 0x100;
const PROCESS: usize = 0x300;
const FOLLOWER_DATA: usize = 0x1_4008_91b0;
const FORGET_FOLLOWERS: usize = 0x1_4008_91c0;

/// What somebody does, as far as the lists ask for it.
#[derive(Clone, Copy, Debug)]
struct Doing {
    kind: Option<Kind>,
    target: Option<usize>,
    /// Whom they follow, by their places.
    follows: [bool; PEOPLE],
    radius: f32,
}

impl Doing {
    fn new(random: &mut Random) -> Self {
        let kinds = [Kind::Follow, Kind::Escort, Kind::Accompany, Kind::Travel];
        Self {
            kind: (!chance(random, 5)).then(|| one_of(random, &kinds)),
            target: (!chance(random, 6)).then(|| random.below(PEOPLE as u32) as usize),
            follows: std::array::from_fn(|_| chance(random, 2)),
            radius: one_of(random, &[64.0, 128.0, 300.0]),
        }
    }
}

static DOINGS: Mutex<Vec<Doing>> = Mutex::new(Vec::new());
/// Packages that only say of which kind they are, one for each person.
static PACKAGES: OnceLock<Vec<Object>> = OnceLock::new();
/// Who follows an escort now, in the order in which the game said so: the escort and whom they escort.
static ESCORTS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

mod instead {
    use super::*;

    fn doing(place: usize) -> Doing {
        lock(&DOINGS)[place]
    }
    fn package(place: usize) -> Object {
        if doing(place).kind.is_some() { PACKAGES.get().unwrap()[place] } else { 0 }
    }
    pub extern "win64" fn follows(person: Object, leader: Object) -> bool {
        doing(things().place_of(person)).follows[things().place_of(leader)]
    }
    pub extern "win64" fn target(person: Object, handle: &mut u32) -> Object {
        *handle = doing(things().place_of(person)).target.map_or(0, |target| things().handles[target]);
        std::ptr::from_mut(handle).expose_provenance()
    }
    pub extern "win64" fn current_package(person: Object) -> Object {
        package(things().place_of(person))
    }
    pub extern "win64" fn running_package(process: Object) -> Object {
        package(read::<usize>(process, 0))
    }
    pub extern "win64" fn radius(package: Object, _: Object, _: bool) -> f32 {
        doing(PACKAGES.get().unwrap().iter().position(|&known| known == package).unwrap()).radius
    }
    pub extern "win64" fn follow_escort(_: Object, escort: Object, package: Object) {
        let place = things().place_of(escort);
        assert_eq!(package, PACKAGES.get().unwrap()[place]);
        lock(&ESCORTS).push((place, doing(place).target.unwrap()));
    }
    pub extern "win64" fn no_change(_: Object, changes: u32) {
        assert_eq!(changes, 0x800);
    }
    pub extern "win64" fn no() -> usize {
        0
    }
}

/// The list that the game has for somebody, or nothing if it has none.
fn list_there(game: &f4_oracle::game::Game, place: usize) -> Option<Vec<(u32, f32)>> {
    let extra: Object = read(things().objects[place], EXTRA_DATA);
    let data = call!(game, FOLLOWER_DATA, fn(Object) -> Object, extra);
    (data != 0).then(|| {
        let (first, count): (Object, u32) = (read(data, 0x18), read(data, 0x28));
        (0..count as usize).map(|at| (read(first, at * 8), read(first, at * 8 + 4))).collect()
    })
}

fn place_of(person: ReferenceKey) -> usize {
    things().keys.iter().position(|&known| known == person).unwrap()
}

/// An array of handles, as the game has it.
fn write_array(at: Object, offset: usize, handles: &[u32]) {
    let data = room(handles.len() / 2 + 1);
    handles.iter().enumerate().for_each(|(place, &handle)| write(data, place * 4, handle));
    write(at, offset, data);
    write(at, offset + 8, handles.len() as u32);
    write(at, offset + 0x10, handles.len() as u32);
}

#[test]
#[ignore = "needs the game's executable"]
#[expect(clippy::too_many_lines, reason = "one case for each thing that can happen to the lists")]
fn the_same_people_are_in_the_lists() {
    const ADD: usize = 0x1_40da_6e40;
    const HAS: usize = 0x1_40da_6eb0;
    const REMOVE: usize = 0x1_4008_91d0;
    const COPY: usize = 0x1_4008_8fe0;
    const KEEP_ONLY: usize = 0x1_400b_7ce0;
    const COUNT: usize = 0x1_40eb_1840;
    const IS_WITH_PLAYER: usize = 0x1_40eb_18d0;
    const REMOVE_EVERYWHERE: usize = 0x1_40f0_b820;
    const IN_LISTS: u32 = 1 << 1;

    let mut game = stage();
    PACKAGES.get_or_init(|| (0..PEOPLE).map(|_| room(0x20)).collect());
    let add_change: usize = read(read(things().objects[0], 0), ADD_CHANGE);
    let stubs = [
        (add_change, instead::no_change as *const c_void),
        (0x1_40da_6f10, instead::follows as *const c_void),
        (0x1_40d7_f750, instead::target as *const c_void),
        (0x1_40da_8e60, instead::current_package as *const c_void),
        (0x1_40e2_a710, instead::running_package as *const c_void),
        (0x1_4071_e7e0, instead::radius as *const c_void),
        (0x1_40e2_9f90, instead::follow_escort as *const c_void),
        (0x1_40d9_7220, instead::no as *const c_void),
    ];
    let mut counts = [0_usize; 11];
    with_stubs(&mut game, &stubs, |game| {
        for seed in seeds(400) {
            let mut random = Random::new(seed);
            let mut world = World::new(&mut random);
            world.things.iter_mut().for_each(|thing| thing.is_gone = false);
            apply(&world);
            let mut lists = FollowerLists::default();
            let objects = &things().objects;
            let extra = |place: usize| read::<Object>(objects[place], EXTRA_DATA);
            for place in 0..PEOPLE {
                call!(game, FORGET_FOLLOWERS, fn(Object) -> bool, extra(place));
                write(objects[place], PROCESS, {
                    let process = room(0x40);
                    write(process, 0, place);
                    process
                });
                write(objects[place], 0x328, 0_usize);
                write(objects[place], 0x2d0, IN_LISTS);
            }
            let player = key(PLAYER);
            for step in 0..120 {
                *lock(&DOINGS) = (0..PEOPLE).map(|_| Doing::new(&mut random)).collect();
                let doings = lock(&DOINGS).clone();
                for (doing, &package) in doings.iter().zip(PACKAGES.get().unwrap()) {
                    write(package, 0x24, doing.kind.map_or(0, Kind::number));
                }
                let there = |person: ReferenceKey| !world.things[place_of(person)].is_gone;
                let follows = |leader: usize| {
                    let (doings, world) = (&doings, &world);
                    move |person: ReferenceKey| {
                        !world.things[place_of(person)].is_gone && doings[place_of(person)].follows[leader]
                    }
                };
                let any = |random: &mut Random| {
                    if chance(random, 3) { PLAYER } else { random.below(PEOPLE as u32) as usize }
                };
                let (leader, person) = (any(&mut random), any(&mut random));
                let (leader_there, person_there) = (objects[leader], objects[person]);
                let deed = one_of(&mut random, &[0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
                match deed {
                    0 if there(key(person)) => {
                        let distance = one_of(&mut random, &[0.0, 96.5, 256.0]);
                        call!(game, ADD, fn(Object, Object, f32), leader_there, person_there, distance);
                        lists.add(key(leader), ListedFollower { person: key(person), distance }, player);
                    }
                    1 if there(key(person)) => {
                        let theirs = call!(game, HAS, fn(Object, Object) -> bool, leader_there, person_there);
                        assert_eq!(lists.has(key(leader), key(person)), theirs, "seed {seed}, {step}");
                    }
                    2 => {
                        // The game hands this one over by its address.
                        let handle = things().handles[person];
                        call!(game, REMOVE, fn(Object, &u32), extra(leader), &handle);
                        lists.remove(key(leader), key(person));
                    }
                    3 if leader != person => {
                        let from = call!(game, FOLLOWER_DATA, fn(Object) -> Object, extra(person));
                        if from != 0 {
                            call!(game, COPY, fn(Object, Object), extra(leader), from);
                        }
                        lists.copy(key(person), key(leader));
                    }
                    4 => {
                        // As in `ProcessLists::UpdateProcessLists`, which does it for the player.
                        let data = call!(game, FOLLOWER_DATA, fn(Object) -> Object, extra(leader));
                        if data != 0 {
                            call!(game, KEEP_ONLY, fn(Object, Object), data, leader_there);
                            if read::<u32>(data, 0x28) == 0 {
                                call!(game, FORGET_FOLLOWERS, fn(Object) -> bool, extra(leader));
                            }
                        }
                        lists.keep_only(key(leader), follows(leader));
                    }
                    5 => {
                        let theirs = call!(game, COUNT, fn(Object) -> u32, objects[PLAYER]);
                        assert_eq!(lists.count(player, follows(PLAYER)), theirs as usize, "seed {seed}, {step}");
                    }
                    6 if there(key(person)) => {
                        let theirs = call!(game, IS_WITH_PLAYER, fn(Object, Object) -> bool, 0, person_there);
                        assert_eq!(lists.has(player, key(person)), theirs, "seed {seed}, {step}");
                    }
                    7 => {
                        let close: Vec<usize> = (0..PEOPLE).filter(|_| !chance(&mut random, 4)).collect();
                        compare_company(game, &lists, leader, &close, &doings, &world);
                    }
                    8 if there(key(person)) => {
                        let all = room(0x40);
                        for (at, part) in (0..PEOPLE).collect::<Vec<_>>().chunks(2).enumerate() {
                            let array = room(4);
                            write_array(array, 0, &part.iter().map(|&it| things().handles[it]).collect::<Vec<_>>());
                            write(all, 0xa0 + at * 8, array);
                        }
                        // Who is gone is in no list of people who think, but still has their followers.
                        if world.things.iter().take(PEOPLE).any(|thing| thing.is_gone) {
                            continue;
                        }
                        call!(game, REMOVE_EVERYWHERE, fn(Object, Object), all, person_there);
                        lists.remove_everywhere(key(person), player);
                    }
                    9 if there(key(leader)) => {
                        before_change(game, &mut lists, leader, &doings, &world);
                    }
                    10 if chance(&mut random, 4) && ![0, PLAYER].contains(&person) => {
                        world.things[person].is_gone = true;
                        apply(&world);
                        (0..PEOPLE).for_each(|place| write(objects[place], 0x2d0, IN_LISTS));
                        for place in 0..PEOPLE {
                            let process = room(0x40);
                            write(process, 0, place);
                            write(objects[place], PROCESS, process);
                        }
                    }
                    _ => continue,
                }
                counts[deed] += 1;
                for place in 0..PEOPLE {
                    let theirs = list_there(game, place);
                    let marked = lists.saved(key(place)).is_some();
                    assert_eq!(marked, theirs.is_some(), "seed {seed}, {step}: {deed} {place}");
                    let ours = lists.of(key(place)).iter();
                    let ours: Vec<_> = ours.map(|it| (things().handles[place_of(it.person)], it.distance)).collect();
                    assert_eq!(ours, theirs.unwrap_or_default(), "seed {seed}, {step}: {deed} {place}");
                }
            }
            for place in 0..PEOPLE {
                call!(game, FORGET_FOLLOWERS, fn(Object) -> bool, extra(place));
                write(objects[place], PROCESS, 0_usize);
            }
        }
    });
    assert!(counts.iter().all(|&count| count > 300), "{counts:?}");
}

/// Where the class of a reference has the function that notes for saves that it changed.
pub const ADD_CHANGE: usize = 0x68;

/// Compares everybody who comes along with somebody.
fn compare_company(
    game: &f4_oracle::game::Game,
    lists: &FollowerLists,
    leader: usize,
    close: &[usize],
    doings: &[Doing],
    world: &World,
) {
    const COMPANY: usize = 0x1_40f0_b9b0;
    let is_gone = |place: usize| world.things[place].is_gone;
    // Who escorts nobody at all comes along with everybody who is gone. Ours does not.
    let has_lost = close.iter().any(|&place| doings[place].target.is_none_or(is_gone));
    if is_gone(leader) || has_lost && (0..PEOPLE).any(is_gone) {
        return;
    }
    let all = room(0x40);
    write_array(all, 0x40, &close.iter().map(|&place| things().handles[place]).collect::<Vec<_>>());
    let (found, data) = (room(3), room(0x20));
    write(found, 0, data);
    write(found, 8, 0x40_u32);
    call!(game, COMPANY, fn(Object, Object, Object), all, things().objects[leader], found);
    let theirs = (0..read::<u32>(found, 0x10) as usize).map(|at| read::<u32>(data, at * 4));
    let theirs: Vec<_> = theirs.map(|handle| things().key_of_handle(handle).unwrap()).collect();
    let brings = |person: ReferenceKey| {
        let brings = close.iter().filter(|&&place| {
            let doing = doings[place];
            let is_with = matches!(doing.kind, Some(Kind::Escort | Kind::Accompany));
            !is_gone(place) && is_with && doing.target.map(key) == Some(person)
        });
        brings.map(|&place| key(place)).collect()
    };
    let ours = lists.company(key(leader), brings, |person| !is_gone(place_of(person)));
    let theirs: Vec<_> = theirs.into_iter().filter(|&person| !is_gone(place_of(person))).collect();
    assert_eq!(ours, theirs);
}

/// Lets somebody join others before the game looks at them in another way.
fn before_change(
    game: &f4_oracle::game::Game,
    lists: &mut FollowerLists,
    person: usize,
    doings: &[Doing],
    world: &World,
) {
    const BEFORE_CHANGE: usize = 0x1_40f0_4000;
    let all = room(0x40);
    write_array(all, 0x168, &[things().handles[person]]);
    call!(game, BEFORE_CHANGE, fn(Object), all);
    let doing = doings[person];
    let target = doing.target.filter(|&target| !world.things[target].is_gone).map(key);
    let joining = doing.kind.and_then(|kind| Joining::before_change(kind, target, key(PLAYER)));
    let escorts = std::mem::take(&mut *lock(&ESCORTS));
    match joining {
        Some(Joining::Leads(target)) => {
            let follower = ListedFollower { person: target, distance: doing.radius };
            lists.add(key(person), follower, key(PLAYER));
        }
        Some(Joining::Escorts(target)) => assert_eq!(escorts, [(person, place_of(target))]),
        None => assert!(escorts.is_empty()),
    }
}
