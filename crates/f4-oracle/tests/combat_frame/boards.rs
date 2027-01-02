//! What is kept in mind: values by key, boards that merge, and boards in saves.

use std::ptr;

use f4_ai::combat::{
    board::{Board, Flags, FleeDoor, Key, keys, load_timers, save_timers},
    controller::{Loaded, Saved},
};
use f4_core::random::Random;
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::time::{Clock, TimeStamp, Timer};
use proptest::prelude::*;

use f4_ai::combat::controller::Things as _;

use super::{
    saves::{FIRST, Forms, Loading, NEWEST, Names, Saving, cases, finders, prepare},
    stage::{Object, replaced, set_time},
};

const TIMERS: [(usize, Key<Timer>); 3] =
    [(0x1_45ad_8b18, keys::ACQUIRE_OBJECT), (0x1_45a5_d130, keys::TUNNEL_PATH), (0x1_45ad_7b20, keys::MAGIC_DISARM)];
const TIMES: [(usize, Key<TimeStamp>); 3] =
    [(0x1_45ad_8560, keys::DISARMED), (0x1_45a5_c920, keys::GRENADE_THROWN), (0x1_45ad_9cb0, keys::OFF_NAVMESH)];
const DOOR: usize = 0x1_45ad_94e0;
const LOST_AREAS: usize = 0x1_45ad_7328;
const SUPPRESSION: usize = 0x1_45a5_d0b0;

type Plain = unsafe extern "win64" fn(usize);
type Two = unsafe extern "win64" fn(usize, usize);
/// Puts a value under a key, or reads it.
type Value<T> = unsafe extern "win64" fn(usize, usize, &T);
type Read<T> = unsafe extern "win64" fn(usize, &mut T, usize) -> *const T;

fn new_board(game: &Game) -> Object {
    let board = Object::new(0x50);
    // SAFETY: the constructor of `CombatBlackboard`.
    unsafe { game.function::<Plain>(0x1_4100_1430)(board.address()) };
    board
}

fn bytes(board: &Board, clock: Clock) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    board.save(&Names, &mut Saved::default(), clock, &mut writer);
    writer.finish()
}

fn read(data: &[u8], clock: Clock) -> Board {
    let forms = FormNumbers::default();
    let mut reader = Reader::new(data, &forms, NEWEST);
    let board = Board::load(&mut Names, &mut Loaded::default(), clock, &mut reader).unwrap();
    reader.finish().unwrap();
    board
}

/// Everything on a board, in an order that does not depend on when it came.
fn contents(board: &Board) -> String {
    let timers = TIMERS.map(|(_, key)| board.get(key).copied());
    let times = TIMES.map(|(_, key)| board.get(key).copied());
    let mut areas = board.get(keys::LOST_AREAS).cloned();
    let mut killed = board.get(keys::KILLED_MEMBERS).cloned();
    areas.iter_mut().for_each(|areas| areas.sort());
    killed.iter_mut().for_each(|killed| killed.sort());
    let others = (board.get(keys::FLEE_DOOR), board.get(keys::SUPPRESSION), board.get(keys::COVER), board.flags);
    format!("{timers:?} {times:?} {areas:?} {killed:?} {others:?}")
}

fn random_board(random: &mut Random, clock: Clock) -> Board {
    let mut board = Board::default();
    for (_, key) in TIMERS {
        if random.below(2) == 0 {
            board.set(key, Timer::start(random.between(-3.0, 3.0), clock));
        }
    }
    for (_, key) in TIMES {
        if random.below(2) == 0 {
            board.set(key, TimeStamp::from_now(random.between(-9.0, 0.0), clock));
        }
    }
    for _ in 0..random.below(4) {
        board.add(keys::LOST_AREAS, Names.reference(FormId(FIRST + random.below(3))).unwrap());
    }
    for _ in 0..random.below(4) {
        board.add(keys::KILLED_MEMBERS, Names.actor(FormId(FIRST + random.below(3))).unwrap());
    }
    if random.below(2) == 0 {
        let door = Names.reference(FormId(FIRST + random.below(3))).filter(|_| random.below(3) > 0);
        board.set(keys::FLEE_DOOR, FleeDoor { door, used_at: TimeStamp::from_now(-random.unit(), clock) });
    }
    if random.below(2) == 0 {
        board.set(keys::SUPPRESSION, None);
    }
    board.flags = Flags::from_bits_truncate(random.below(16));
    board
}

proptest! {
    #![proptest_config(cases(1_000))]

    /// The game reads two boards of ours, merges them, and writes the result.
    #[test]
    #[ignore = "needs the game's executable"]
    fn boards_merge_and_are_saved(seed: u32) {
        let mut game = game();
        prepare(&mut game);
        let _forms = Forms::new(&game);
        let clock = set_time(&game, 20.0);
        let mut random = Random::new(seed);
        let mut ours = random_board(&mut random, clock);
        let other = random_board(&mut random, clock);
        let data = [&ours, &other].map(|board| bytes(board, clock));
        let theirs = [(); 2].map(|()| new_board(&game));
        let pointer = ptr::from_ref(&*game);
        let mut single = Saving::new();
        let mut merged = Saving::new();
        // SAFETY: `LoadGame`, `SaveGame` and `Merge` of a board, and stand-ins that find forms.
        unsafe {
            replaced(&mut game, &finders(), || {
                let game = &*pointer;
                for (board, data) in theirs.iter().zip(&data) {
                    let mut buffer = Loading::new(data, NEWEST);
                    game.function::<Two>(0x1_4100_17d0)(board.address(), ptr::from_mut(&mut buffer) as usize);
                    assert_eq!(buffer.position as usize, data.len());
                }
                game.function::<Two>(0x1_4100_1670)(theirs[0].address(), ptr::from_mut(&mut single) as usize);
                game.function::<Two>(0x1_4100_15c0)(theirs[0].address(), theirs[1].address());
                game.function::<Two>(0x1_4100_1670)(theirs[0].address(), ptr::from_mut(&mut merged) as usize);
            });
        }
        prop_assert_eq!(contents(&read(single.written(), clock)), contents(&ours));
        ours.merge(&other);
        prop_assert_eq!(contents(&read(merged.written(), clock)), contents(&ours));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn values_by_key(seed: u32, steps in 1_usize..30) {
        let mut game = game();
        prepare(&mut game);
        let forms = Forms::new(&game);
        let clock = set_time(&game, 20.0);
        let mut random = Random::new(seed);
        let (theirs, mut ours) = (new_board(&game), Board::default());
        let it = theirs.address();
        for _ in 0..steps {
            let seconds = random.between(-5.0, 5.0);
            let index = random.below(3) as usize;
            // SAFETY: `Set` for a timer, a time and a door, and `Set` and `Remove` for covering fire.
            unsafe {
                match random.below(5) {
                    0 => {
                        game.function::<Value<[f32; 2]>>(0x1_409b_b070)(it, TIMERS[index].0, &[20.0, seconds]);
                        ours.set(TIMERS[index].1, Timer::start(seconds, clock));
                    }
                    1 => {
                        game.function::<Value<f32>>(0x1_4088_a670)(it, TIMES[index].0, &(20.0 + seconds));
                        ours.set(TIMES[index].1, TimeStamp::from_now(seconds, clock));
                    }
                    2 => {
                        let door = (forms.people[index].address(), 20.0 + seconds);
                        game.function::<Value<(usize, f32)>>(0x1_4109_08f0)(it, DOOR, &door);
                        let door = Names.reference(FormId(FIRST + index as u32));
                        ours.set(keys::FLEE_DOOR, FleeDoor { door, used_at: TimeStamp::from_now(seconds, clock) });
                    }
                    3 => {
                        game.function::<Value<usize>>(0x1_409b_82e0)(it, SUPPRESSION, &0);
                        ours.set(keys::SUPPRESSION, None);
                    }
                    _ => {
                        game.function::<Two>(0x1_409b_8160)(it, SUPPRESSION);
                        ours.remove(keys::SUPPRESSION);
                    }
                }
                let mut timer = [0.0; 2];
                let (address, key) = TIMERS[random.below(3) as usize];
                let timer = *game.function::<Read<[f32; 2]>>(0x1_409b_af30)(it, &mut timer, address);
                prop_assert_eq!(ours.value(key).saved(Clock::default()), timer);
                let mut time = 0.0;
                let (address, key) = TIMES[random.below(3) as usize];
                let time = *game.function::<Read<f32>>(0x1_4088_a390)(it, &mut time, address);
                prop_assert_eq!(ours.value(key).saved(Clock::default()), time);
                let mut door = (0, 0.0);
                let (door, used_at) = *game.function::<Read<(usize, f32)>>(0x1_4114_2560)(it, &mut door, DOOR);
                let place = forms.people.iter().position(|person| person.address() == door);
                let door = place.and_then(|index| Names.reference(FormId(FIRST + index as u32)));
                let known = ours.value(keys::FLEE_DOOR);
                prop_assert_eq!(known.door, door);
                // For none the game gives the time 0, and nobody asks for that.
                if ours.get(keys::FLEE_DOOR).is_some() {
                    prop_assert_eq!(known.used_at.saved(Clock::default()), used_at);
                }
                let mut value = 1_usize;
                let has = game.function::<unsafe extern "win64" fn(usize, usize, &mut usize) -> bool>(0x1_409b_7820)(it, SUPPRESSION, &mut value);
                prop_assert_eq!(ours.get(keys::SUPPRESSION).is_some(), has);
            }
        }
        // What was removed still stands in the game's saves, without a name.
        let mut buffer = Saving::new();
        // SAFETY: `SaveGame` of a board.
        unsafe { game.function::<Two>(0x1_4100_1670)(it, ptr::from_mut(&mut buffer) as usize) };
        prop_assert_eq!(contents(&read(buffer.written(), clock)), contents(&ours));
    }

    /// Whether an area is among those that are lost.
    #[test]
    #[ignore = "needs the game's executable"]
    fn things_in_lists(seed: u32) {
        let mut game = game();
        prepare(&mut game);
        let forms = Forms::new(&game);
        let clock = set_time(&game, 20.0);
        let ours = random_board(&mut Random::new(seed), clock);
        let theirs = new_board(&game);
        let data = bytes(&ours, clock);
        let pointer = ptr::from_ref(&*game);
        // SAFETY: as above, and `HasData`.
        let found = unsafe {
            replaced(&mut game, &finders(), || {
                let game = &*pointer;
                let mut buffer = Loading::new(&data, NEWEST);
                game.function::<Two>(0x1_4100_17d0)(theirs.address(), ptr::from_mut(&mut buffer) as usize);
                let has = game.function::<unsafe extern "win64" fn(usize, usize, &u32) -> bool>(0x1_40ff_ed10);
                forms.people.each_ref().map(|person| has(theirs.address(), LOST_AREAS, &person.handle()))
            })
        };
        let has = [0, 1, 2].map(|index| {
            ours.has(keys::LOST_AREAS, &Names.reference(FormId(FIRST + index)).unwrap())
        });
        prop_assert_eq!(has, found);
    }

    /// The small boards of contexts: here that of fighters who keep a distance, which has three timers.
    #[test]
    #[ignore = "needs the game's executable"]
    fn timers_of_contexts(seed: u32) {
        /// What `BSTSingletonImplicit::QInstance` gives: a list of members. Each has its place in the context.
        #[repr(C)]
        struct Members {
            list: *const *const Member,
            room: u64,
            count: u32,
        }
        #[repr(C)]
        struct Member {
            functions: usize,
            name: usize,
            offset: u32,
        }
        const NAMES: [&str; 3] =
            ["StrafeRestrictionTimer", "CrouchRestrictionTimer", "MaintainOptimalRangeRestrictionTimer"];

        let mut game = game();
        prepare(&mut game);
        let clock = set_time(&game, 20.0);
        let mut random = Random::new(seed);
        // SAFETY: the list that the game made when it started. Its members are in the order of the names.
        let places: Vec<_> = unsafe {
            let members = &*game.function::<unsafe extern "win64" fn() -> *const Members>(0x1_4119_5790)();
            assert_eq!(members.count, 3);
            (0..3).map(|index| (**members.list.add(index)).offset as usize).collect()
        };
        let mut context = Object::new(0x100);
        let lengths = [(); 3].map(|()| random.between(0.0, 9.0));
        for (&place, length) in places.iter().zip(lengths) {
            context.set(place, [20.0_f32, length]);
        }
        let mut buffer = Saving::new();
        // SAFETY: `CombatStaticBlackboard::SaveGame` for that context.
        unsafe { game.function::<Two>(0x1_4119_5ae0)(context.address(), ptr::from_mut(&mut buffer) as usize) };

        let timers = [0, 1, 2].map(|index| (NAMES[index], Timer::start(lengths[index], clock)));
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        save_timers(&timers, clock, &mut writer);
        let ours = writer.finish();
        prop_assert_eq!(&ours[..], buffer.written());

        // One of another name is skipped.
        let [mut strafe, mut range] = [Timer::STOPPED; 2];
        let mut reader = Reader::new(buffer.written(), &forms, NEWEST);
        load_timers(&mut [(NAMES[0], &mut strafe), (NAMES[2], &mut range)], clock, &mut reader).unwrap();
        reader.finish().unwrap();
        prop_assert_eq!([strafe, range], [timers[0].1, timers[2].1]);
        let again = Object::new(0x100);
        let mut buffer = Loading::new(&ours, NEWEST);
        // SAFETY: `CombatStaticBlackboard::LoadGame`.
        unsafe { game.function::<Two>(0x1_4119_5650)(again.address(), ptr::from_mut(&mut buffer) as usize) };
        for (&place, length) in places.iter().zip(lengths) {
            prop_assert_eq!(again.get::<[f32; 2]>(place), [20.0, length]);
        }
    }
}

/// Every name that we have is one of the game's, and the other way around, but for the four of contexts.
#[test]
#[ignore = "needs the game's executable"]
fn all_keys_are_there() {
    /// The list of all keys by name.
    const MEMBERS: usize = 0x1_4088_d9d0;
    let game = game();
    // SAFETY: the game's object with all keys: a table that says how much room it has, and how much of it is free.
    let count = unsafe {
        let all = game.function::<unsafe extern "win64" fn() -> usize>(MEMBERS)();
        let [room, free] = *((all + 0xc) as *const [u32; 2]);
        room - free
    };
    assert_eq!(count as usize, keys::names().count());
}
