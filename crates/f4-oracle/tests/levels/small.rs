//! Rules on plain numbers, and who is near.

use std::cell::{Cell, RefCell};

use f4_ai::{
    levels::{FrameTimes, Levels, Now, SkyRange},
    lists::{Nearby, closest, within},
};
use f4_core::random::Random;
use f4_oracle::game::game;
use f4_world::{ActorKey, calendar::Calendar};
use glam::{Vec2, Vec3};
use slotmap::SlotMap;

use super::{
    original::{Replaced, add_handle, forget_handles, read, write, zeros},
    stage::chance,
};

const LISTS: usize = 0x1_458c_ee98;
const CELLS: usize = 0x1_45aa_4288;
const PLAYER: usize = 0x1_45aa_4388;
const CALENDAR: usize = 0x1_458d_0ac0;
/// Where the array of those at whom the game looks most closely begins.
const CLOSE: usize = 0x40;
/// The place of an actor in the world.
const POSITION: usize = 0xd0;

extern "win64" fn nothing() -> usize {
    0
}

/// The cell of the sky, and whom somebody rides.
extern "win64" fn sky(_: usize) -> usize {
    0x77
}

thread_local! {
    static MOUNT: Cell<usize> = const { Cell::new(0) };
    static DISTANCES: RefCell<Vec<(usize, f32)>> = const { RefCell::new(Vec::new()) };
}

extern "win64" fn mount(_: usize, to: &mut usize) -> bool {
    *to = MOUNT.get();
    *to != 0
}

extern "win64" fn distance(actor: usize) -> f32 {
    DISTANCES.with_borrow(|all| all.iter().find(|(other, _)| *other == actor).expect("somebody from here").1)
}

#[test]
#[ignore = "needs the game's executable"]
fn the_sky_ends_at_the_same_place() {
    let mut game = game();
    let (actor, other, cells) = (zeros(0x200), zeros(0x200), zeros(0x200));
    let _replaced =
        Replaced::new(&mut game, &[(0x1_400f_5350, sky as _), (0x1_40e0_f2c0, mount as _)], &[(CELLS, cells)]);
    write(actor + 0xb8, 0x77usize);
    let mut random = Random::new(3);
    let mut outside = 0;
    for case in 0..40_000 {
        let range: SkyRange = game.settings(if case % 2 == 0 { 0 } else { case });
        let middle: [i32; 2] = std::array::from_fn(|_| random.integer_between(-60, 60));
        let is_inside = chance(&mut random, 2);
        let reach = 3.0 * 4096.0 * range.cells.abs().min(100.0);
        let position = Vec3::from_array(std::array::from_fn(|axis| {
            middle.get(axis).map_or(0.0, |square| *square as f32 * 4096.0) + random.between(-reach, reach)
        }));
        let rides = chance(&mut random, 3);
        // The game counts down once for each time that it finds out whom they ride.
        write(other + 0x28, 100u32);
        MOUNT.set(if rides { other } else { 0 });
        write((if rides { other } else { actor }) + POSITION, position.to_array());
        // In a room, the game remembers where the grid was.
        write(cells + 0x58, usize::from(is_inside));
        write(cells + if is_inside { 0x78 } else { 0x48 }, middle);
        write(cells + if is_inside { 0x48 } else { 0x78 }, [999i32; 2]);
        // SAFETY: the function gets an actor.
        let theirs = unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_40d7_4700)(actor) };
        assert_eq!(range.is_outside(Vec2::new(position.x, position.y), middle), theirs, "{position}, {middle:?}");
        outside += usize::from(theirs);
    }
    assert!((8_000..36_000).contains(&outside), "{outside}");
}

#[test]
#[ignore = "needs the game's executable"]
fn there_is_as_much_time_in_a_frame() {
    const SECONDS: usize = 0x1_45b5_b6d0;
    const UNITS_IN_MILLISECOND: usize = 0x1_4384_5850;
    let mut game = game();
    let (lists, player, calendar) = (zeros(0x400), zeros(0x600), zeros(0x100));
    write(player + 0x100, zeros(0x100));
    write(lists + 0x214, 1u8);
    let globals: [usize; 4] = std::array::from_fn(|_| zeros(0x40));
    for (index, global) in globals.iter().enumerate() {
        write(calendar + 0x8 + 0x8 * index, *global);
    }
    let _replaced = Replaced::new(
        &mut game,
        &[
            (0x1_40eb_3390, no_handle as _),
            (0x1_40eb_3370, nothing as _),
            (0x1_40f1_1a30, nothing as _),
            (0x1_40e9_0d70, nothing as _),
            (0x1_4008_91b0, nothing as _),
            (0x1_40f0_b2a0, nothing as _),
        ],
        &[(LISTS, lists), (PLAYER, player), (CALENDAR, calendar)],
    );
    let units = 10_000.0f32;
    let before: (u32, u32) = (read(SECONDS), read(UNITS_IN_MILLISECOND));
    write(UNITS_IN_MILLISECOND, units);
    let mut random = Random::new(5);
    for case in 0..20_000u32 {
        let times: FrameTimes = game.settings(if case % 2 == 0 { 0 } else { case });
        let seconds = match random.below(20) {
            0 => 0.0,
            1 => 1.0 / 20.0,
            2 => 1.0 / 30.0,
            _ => random.between(0.001, 0.2),
        };
        write(SECONDS, seconds);
        let mut now = Calendar::default();
        now.year = random.between(77.0, 99.0);
        now.month = random.between(1.0, 12.9);
        now.day = random.between(1.0, 31.9);
        now.hour = random.between(0.0, 24.0);
        if chance(&mut random, 10) {
            now.year = random.between(-300.0, 70_000.0);
            now.month = random.between(-70_000.0, 70_000.0);
            now.day = random.between(-300.0, 300.0);
        }
        for (global, value) in globals.iter().zip([now.year, now.month, now.day, now.hour]) {
            write(global + 0x30, value);
        }
        // SAFETY: the function gets the lists.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_40f0_41e0)(lists) };
        // SAFETY: a number of the game.
        let theirs: i64 = read(0x1_45ac_92f8);
        assert_eq!((times.milliseconds(seconds) * units) as i64, theirs, "case {case}: {seconds}, {times:?}");

        // SAFETY: the functions get nothing, or the calendar.
        let days = unsafe {
            [
                game.function::<unsafe extern "win64" fn() -> u32>(0x1_40e2_cd40)(),
                game.function::<unsafe extern "win64" fn(usize) -> u32>(0x1_40de_b6b0)(calendar),
            ]
        };
        let ours = Now::new(&now);
        assert_eq!([ours.day; 2], days, "case {case}: {now:?}");
        assert_eq!(ours.hour.to_bits(), read::<u32>(0x1_45ac_73e4), "case {case}");
    }
    write(SECONDS, before.0);
    write(UNITS_IN_MILLISECOND, before.1);
}

extern "win64" fn no_handle(_: usize, to: &mut u32) -> *const u32 {
    *to = 0;
    to
}

extern "win64" fn is_to_the_right(_filter: usize, actor: usize) -> bool {
    read::<f32>(actor + POSITION) > 0.0
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_people_are_near() {
    const MOST: usize = 90;
    /// Which of two lists the game reads, how many each has, and where they are.
    const FRONT: usize = 0x1_45ac_8e80;
    const COUNTS: usize = 0x1_45ac_8e88;
    const NEAR: usize = 0x1_45ac_8ef0;

    let mut game = game();
    let (lists, player) = (zeros(0x400), zeros(0x600));
    let _replaced = Replaced::new(&mut game, &[(0x1_4040_f6f0, distance as _)], &[(LISTS, lists), (PLAYER, player)]);
    let people: Vec<usize> = (0..=MOST).map(|_| zeros(0x600)).collect();
    let mut made = SlotMap::<ActorKey, ()>::with_key();
    let keys: Vec<ActorKey> = people.iter().map(|_| made.insert(())).collect();
    let handles = zeros(4 * MOST);
    for (index, actor) in people.iter().take(MOST).enumerate() {
        add_handle(index as u32 + 1, *actor);
        write(handles + 4 * index, index as u32 + 1);
    }
    write(lists + CLOSE, handles);
    let found = zeros(0x40);
    write(found + 0x8, zeros(8 * (MOST + 8)));
    write(found + 0x10, MOST as u32 + 8);

    let filter = zeros(0x20);
    write(filter + 0x8, is_to_the_right as *const std::ffi::c_void);

    let mut random = Random::new(11);
    let (mut most, mut counts) = (0, 0);
    for case in 0..3_000 {
        let count = random.below(MOST as u32 + 1) as usize;
        write(player + 0x28, 100u32);
        for (index, actor) in people.iter().take(MOST).enumerate() {
            // So that making a handle finds the one that is there, and nobody is freed.
            write(actor + 0x28, (index as u32 + 1) << 11 | 1 << 10 | 100);
        }
        write(lists + CLOSE + 0x10, count as u32);
        // Many are as far away as others.
        let distances: Vec<f32> = (0..count).map(|_| random.below(40) as f32 * 1.5).collect();
        DISTANCES.set(people.iter().copied().zip(distances.iter().copied()).collect());
        // SAFETY: the function gets the lists.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_40f0_6120)(lists) };
        let front = read::<u32>(FRONT) as usize;
        let near = NEAR + front * 8 * Nearby::MOST;
        let theirs: Vec<(ActorKey, f32)> = (0..read::<u32>(COUNTS + 4 * front) as usize)
            .map(|index| (keys[read::<u32>(near + 8 * index) as usize - 1], read(near + 8 * index + 4)))
            .collect();
        let ours = Nearby::new(keys.iter().copied().zip(distances));
        assert_eq!(ours.actors(), theirs, "case {case}");
        most = most.max(theirs.len());

        let mut place = || Vec3::from_array(std::array::from_fn(|_| random.below(9) as f32 - 4.0));
        let center = place();
        let places: Vec<Vec3> = (0..=count).map(|_| place()).collect();
        for (actor, place) in people.iter().take(count).chain([&player]).zip(&places) {
            write(actor + POSITION, place.to_array());
        }
        let radius = random.below(6) as f32;
        let who = || keys.iter().take(count).chain([&keys[MOST]]).copied().zip(places.iter().copied());
        let key_of = |address: usize| {
            if address == player {
                keys[MOST]
            } else {
                keys[people.iter().position(|other| *other == address).expect("somebody from here")]
            }
        };
        let (data, size): (usize, usize) = (read(found + 0x8), found + 0x18);
        write(size, 0u32);
        let mut nearest = 0usize;
        // SAFETY: the signatures were compared with what the original's callers pass.
        unsafe {
            type Within = unsafe extern "win64" fn(usize, &[f32; 3], f32, usize);
            game.function::<Within>(0x1_40f1_0a50)(lists, &center.to_array(), radius, found);
            game.function::<unsafe extern "win64" fn(usize, &[f32; 3], f32, &mut usize)>(0x1_40f1_0a20)(
                lists,
                &center.to_array(),
                radius,
                &mut nearest,
            );
        }
        let found_now = || -> Vec<ActorKey> {
            (0..read::<u32>(size) as usize).map(|index| key_of(read(data + 8 * index))).collect()
        };
        let ours: Vec<ActorKey> = within(who(), center, radius).map(|(actor, _)| actor).collect();
        assert_eq!(ours, found_now(), "case {case}");

        // Around somebody, and only those whom a filter lets through: those to the right.
        let to_the_right: Vec<ActorKey> =
            within(who().filter(|(_, place)| place.x > 0.0), center, radius).map(|(actor, _)| actor).collect();
        // SAFETY: as above. A filter begins with its table.
        unsafe {
            type Filtered = unsafe extern "win64" fn(usize, &[f32; 3], f32, usize, &usize);
            for filtered in [0x1_40f1_08a0, 0x1_40f1_0960] {
                game.function::<Filtered>(filtered)(lists, &center.to_array(), radius, found, &filter);
                assert_eq!(to_the_right, found_now(), "case {case}");
            }
            type Around = unsafe extern "win64" fn(usize, usize, f32, usize);
            game.function::<Around>(0x1_40f1_07f0)(lists, player, radius, found);
        }
        let ours: Vec<ActorKey> = within(who(), places[count], radius).map(|(actor, _)| actor).collect();
        assert_eq!(ours, found_now(), "case {case}");
        counts += ours.len();
        assert_eq!(closest(who(), center, radius), (nearest != 0).then(|| key_of(nearest)), "case {case}");
    }
    forget_handles(1..=MOST as u32);
    assert!(most == Nearby::MOST && counts > 10_000, "{most}, {counts}");
}

/// The form of the game that says how much faster the calendar goes than play.
static TIME_SCALE: [std::sync::atomic::AtomicU32; 16] = [const { std::sync::atomic::AtomicU32::new(0) }; 16];

extern "win64" fn time_scale(number: u32) -> usize {
    assert_eq!(number, 0x3a);
    TIME_SCALE.as_ptr().expose_provenance()
}

thread_local!(static HOUR: Cell<f32> = const { Cell::new(0.0) });

extern "win64" fn hour(_: usize) -> f32 {
    HOUR.get()
}

#[test]
#[ignore = "needs the game's executable"]
fn the_last_thought_was_as_long_ago() {
    let mut game = game();
    let process = zeros(0x100);
    let _replaced =
        Replaced::new(&mut game, &[(0x1_4015_2c90, time_scale as _), (0x1_40d1_dae0, hour as _)], &[(CALENDAR, 0)]);
    let mut random = Random::new(17);
    let mut actors = SlotMap::<ActorKey, ()>::with_key();
    let actor = actors.insert(());
    let mut levels = Levels::default();
    levels.begin(actor);
    for case in 0..20_000 {
        let scale = random.between(0.5, 100.0);
        TIME_SCALE[0x30 / 4].store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
        let before = Now { hour: random.between(0.0, 24.0), day: random.number() >> 5, ..Now::default() };
        levels.note_thought(actor, &before);
        let mind = levels.mind(actor).expect("somebody who thinks");
        let now = Now { hour: random.between(0.0, 24.0), time_scale: scale, ..Now::default() };
        HOUR.set(now.hour);
        write(process + 0x48, mind.last.hour);
        write(process + 0x50, mind.last.day);
        // SAFETY: the functions get what is kept of somebody's thinking.
        unsafe {
            let seconds = game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_40e2_90b0)(process);
            assert_eq!(mind.seconds_since_thought(&now).to_bits(), seconds.to_bits(), "case {case}: {now:?}, {mind:?}");
            let date = [0x1_40e2_9200, 0x1_40e2_9210, 0x1_40e2_9220]
                .map(|part| game.function::<unsafe extern "win64" fn(usize) -> u32>(part)(process));
            assert_eq!(mind.last_date(), date, "case {case}");
        }
    }
}
