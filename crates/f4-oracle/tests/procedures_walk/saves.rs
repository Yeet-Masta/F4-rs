//! What people remember, in saves: the game reads our bytes, has the same in memory, and writes the same bytes.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{
    life::Movement,
    packages::{
        places::{Area, Fixed},
        range::Moment,
        tree::walk::{
            escort::{Escort, Guide},
            follow::{Ends, Follow, FollowSettings, Inputs, Next},
            order::{Order, WayKey, Where},
            patrol::{Ahead, Patrol, Sought},
            route::Posts,
            saves::{SavedStays, SavedWays},
            wander::{Asked, Wander},
        },
    },
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_navigation::{Footing, Path, PathPoint};
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    escort, events, follow, handle_of, key, made_up_world,
    memory::{Address, class, get, object, put},
    package::{self, People},
    patrol,
    people::{self, PROCESS, Person},
    places, thing, wander,
    wander::any_position,
    ways::{self, Us},
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_4000_9f10, load_reference as _),
    (0x1_4001_de60, load_reference as _),
    (0x1_40d0_9aa0, save_form as _),
    (0x1_40cd_b160, no_number as _),
    (0x1_40cd_b310, no_number as _),
    (0x1_40d0_64c0, person as _),
    (0x1_40f3_fe10, new_output as _),
    (0x1_40f3_fa20, new_input as _),
    (0x1_406f_ff20, sit_down_again as _),
];

/// Where the game's buffers have their data and the position in it, when they are written and read.
const DATA: usize = 8;
const WRITTEN: usize = 0x14;
const READ: usize = 0x24;
/// The version of saves that the game writes.
pub const NEWEST: u8 = 68;

thread_local! {
    /// The version of the save that is read.
    pub static VERSION: Cell<u8> = const { Cell::new(NEWEST) };
    /// What is asked for ways that nobody goes yet, as requests of the game.
    static ORDERS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
}

fn write_bytes(buffer: Address, bytes: &[u8]) {
    let position: u32 = get(buffer, WRITTEN);
    for (index, &byte) in bytes.iter().enumerate() {
        put(get(buffer, DATA), position as usize + index, byte);
    }
    put(buffer, WRITTEN, position + bytes.len() as u32);
}

fn read_bytes<const N: usize>(buffer: Address) -> [u8; N] {
    let position: u32 = get(buffer, READ);
    put(buffer, READ, position + N as u32);
    get(get(buffer, DATA), position as usize)
}

/// Stands for `BGSSaveGameBuffer::SaveFormID`. The number of a form is its handle here, in the first plugin.
unsafe extern "win64" fn save_form(buffer: Address, form: Address, _: u32) {
    let code = if form == 0 { 0 } else { 0x40_0000 | handle_of(form) };
    write_bytes(buffer, &code.to_be_bytes()[1..]);
}

unsafe extern "win64" fn version(_: Address) -> u8 {
    VERSION.get()
}

unsafe extern "win64" fn load_reference(buffer: Address, handle: *mut u32) -> bool {
    let [_, middle, low] = read_bytes::<3>(buffer);
    let number = u32::from_be_bytes([0, 0, middle, low]);
    // SAFETY: the game passes room for a handle.
    unsafe { handle.write(if thing(number) == 0 { 0 } else { number }) };
    number != 0
}

/// Stands for the list of numbers in a save. No area here is in a cell, so it is only asked for 0.
unsafe extern "win64" fn no_number(_: Address, number: u32) -> u32 {
    assert_eq!(number, 0);
    0
}

/// Stands for `BGSLoadFormData::GetActor`. Here, the data has the actor itself.
unsafe extern "win64" fn person(data: Address) -> Address {
    get(data, 0)
}

unsafe extern "win64" fn new_output(stream: Address, buffer: Address) -> Address {
    put(stream, 0, class(&[(0x60, write_request as _), (0x68, write_path as _)]));
    put(stream, 8, buffer);
    stream
}

unsafe extern "win64" fn new_input(stream: Address, buffer: Address) -> Address {
    put(stream, 0, class(&[(0x68, read_request as _), (0x70, read_path as _)]));
    put(stream, 8, buffer);
    stream
}

/// From this number on, requests are those that nobody has gone yet.
const FIRST_ORDER: u32 = 100;

unsafe extern "win64" fn write_request(stream: Address, request: *const Address) {
    // SAFETY: the game passes a request, or none.
    let request = unsafe { *request };
    let order = ORDERS.with_borrow(|orders| orders.iter().position(|&order| order == request));
    let number = order.map_or_else(|| ways::number_of_game(request), |index| FIRST_ORDER + index as u32);
    write_bytes(get(stream, 8), &number.to_le_bytes());
}

fn request(number: u32) -> Address {
    match number.checked_sub(FIRST_ORDER) {
        Some(index) => ORDERS.with_borrow(|orders| orders[index as usize]),
        None => ways::request(number),
    }
}

unsafe extern "win64" fn read_request(stream: Address, found: *mut Address) {
    let request = request(u32::from_le_bytes(read_bytes(get(stream, 8))));
    if request != 0 {
        put(request, 8, 0x1000_u32);
    }
    // SAFETY: the game passes room for a pointer.
    unsafe { found.write(request) };
}

/// A path is as good as how many points it has.
unsafe extern "win64" fn write_path(stream: Address, path: *const Address) {
    // SAFETY: the game passes a path, or none.
    let path = unsafe { *path };
    let count = if path == 0 { 0 } else { get::<u32>(path, 0xa0) };
    write_bytes(get(stream, 8), &count.to_le_bytes());
}

unsafe extern "win64" fn read_path(stream: Address, found: *mut Address) {
    let count = u32::from_le_bytes(read_bytes(get(stream, 8)));
    let path = if count == 0 { 0 } else { places::way(&points(count), 0) };
    if path != 0 {
        put(path, 0, 0x1000_u32);
    }
    // SAFETY: as above.
    unsafe { found.write(path) };
}

fn points(count: u32) -> Vec<PathPoint> {
    let point = PathPoint {
        footing: Footing::Unknown,
        position: Vec3::ZERO,
        tangent: Vec3::ZERO,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    vec![point; count as usize]
}

/// What the parts of a patrol write. Procedures of their own have them.
const PART: u8 = 0x5a;

pub unsafe extern "win64" fn save_part(_: Address, buffer: Address, _: Address) {
    write_bytes(buffer, &[PART]);
}

pub unsafe extern "win64" fn load_part(_: Address, buffer: Address, _: Address) {
    assert_eq!(read_bytes(buffer), [PART]);
}

/// Stands for `BGSProcedureSitSleepExecState::SetExternalTarget`.
unsafe extern "win64" fn sit_down_again(_: Address, target: Address) {
    events::did("sit down again", [get::<u32>(get(target, 0x18), 8) as f32]);
}

/// Our side of the same.
pub struct Saves;

impl SavedWays for Saves {
    fn save_way(&mut self, way: Option<WayKey>, writer: &mut Writer<'_>) {
        writer.bytes(ways::number(way).to_le_bytes());
    }

    fn load_way(&mut self, reader: &mut Reader<'_>) -> Result<Option<WayKey>> {
        Ok(ways::key(reader.read()?))
    }

    fn is_search(&self, way: WayKey) -> bool {
        ways::number(Some(way)).is_multiple_of(2)
    }

    fn save_order(&mut self, order: Option<&Order>, writer: &mut Writer<'_>) {
        let number = order.map_or(0, |order| {
            let is = |&request: &Address| ways::read(request) == *order;
            FIRST_ORDER + ORDERS.with_borrow(|orders| orders.iter().position(is)).unwrap() as u32
        });
        writer.bytes(number.to_le_bytes());
    }

    fn load_order(&mut self, reader: &mut Reader<'_>) -> Result<Option<Order>> {
        let number: u32 = reader.read()?;
        Ok((number != 0).then(|| ways::read(request(number))))
    }

    fn save_path(&mut self, path: Option<&Path>, writer: &mut Writer<'_>) {
        writer.bytes(path.map_or(0, |path| path.points.len() as u32).to_le_bytes());
    }

    fn load_path(&mut self, reader: &mut Reader<'_>) -> Result<Option<Path>> {
        let count: u32 = reader.read()?;
        Ok((count != 0).then(|| Path { points: points(count), ..Path::default() }))
    }
}

impl SavedStays for Saves {
    fn save_marker(&mut self, writer: &mut Writer<'_>) {
        writer.bytes([PART]);
    }

    fn load_marker(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        assert_eq!(reader.read::<u8>()?, PART);
        Ok(())
    }

    fn save_sitting(&mut self, writer: &mut Writer<'_>) {
        self.save_marker(writer);
    }

    fn load_sitting(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        self.load_marker(reader)
    }
}

/// Makes some orders that nobody has gone yet.
fn make_orders(random: &mut Random) {
    let orders = (0..4).map(|_| {
        let request = object(0x188);
        put(request, 0, ways::no_functions());
        put(request, 0x3c, f32::MAX);
        put(request, 0x40, f32::MAX);
        put(request, 0x54, f32::MAX);
        put(request, 0x8c, random.between(1.0, 100.0));
        places::write_where(request + ways::GOAL, any_position(random, 500.0), -3);
        request
    });
    ORDERS.set(orders.collect());
}

fn any_order(random: &mut Random) -> Option<Order> {
    let index = random.below(8) as usize;
    ORDERS.with_borrow(|orders| orders.get(index).map(|&request| ways::read(request)))
}

fn any_path(random: &mut Random) -> Option<Path> {
    (random.below(2) == 0).then(|| Path { points: points(random.below(5) + 1), ..Path::default() })
}

/// An area in no space, as no number of a cell is known here.
pub fn any_area(random: &mut Random) -> Option<Area> {
    (random.below(2) == 0).then(|| {
        Area::Fixed(Fixed {
            position: any_position(random, 500.0),
            space: None,
            radius: random.between(20.0, 500.0),
            heading: (random.below(2) == 0).then(|| random.signed_angle()),
            prefers_soft_path: random.below(2) == 0,
        })
    })
}

fn any_flag(random: &mut Random) -> bool {
    random.below(2) == 0
}

type Function = unsafe extern "win64" fn(Address, Address, Address);

/// Lets the game read a state.
pub fn load(game: &Game, bytes: &[u8], state: Address, function: usize) {
    let input = object(0x60);
    put(input, 0, class(&[(8, version as _)]));
    put(input, DATA, bytes.as_ptr().expose_provenance());
    put(input, 0x20, bytes.len() as u32);
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<Function>(function)(state, input, 0) };
    assert_eq!(get::<u32>(input, READ) as usize, bytes.len(), "the game reads another number of bytes");
}

/// Lets the game read a state, and write it again.
pub fn load_and_save(game: &Game, bytes: &[u8], state: Address, functions: [usize; 2]) -> Vec<u8> {
    const ROOM: usize = 0x1000;
    load(game, bytes, state, functions[0]);
    let (output, data) = (object(0x60), object(ROOM));
    put(output, DATA, data);
    put(output, 0x10, ROOM as u32);
    // SAFETY: as above.
    unsafe { game.function::<Function>(functions[1])(state, output, 0) };
    (0..get::<u32>(output, WRITTEN) as usize).map(|index| get(data, index)).collect()
}

/// Lets the game do what it does once everything is loaded, for somebody.
fn after_loading(game: &Game, function: usize, state: Address, number: u32) {
    let input = object(0x60);
    put(input, 0x28, thing(number));
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(function)(state, input) };
}

pub fn written(write: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    write(&mut writer);
    writer.finish()
}

pub fn read<T>(bytes: &[u8], read: impl FnOnce(&mut Reader<'_>) -> Result<T>) -> T {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(bytes, &numbers, VERSION.get());
    let value = read(&mut reader).unwrap();
    reader.finish().unwrap();
    value
}

/// A state of the game that is new.
fn new_state(game: &Game, function: usize) -> Address {
    let state = object(0x80);
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<unsafe extern "win64" fn(Address)>(function)(state) };
    state
}

/// Lets the game make its list of classes, and some objects that it needs to save and load. This has to be before anything
/// in it is replaced.
pub fn prepare(game: &Game) {
    const REGISTER_CLASSES: usize = 0x1_406b_2eb0;
    /// Where the object is that is there while the game saves and loads.
    const SAVING: usize = 0x1_45a7_35c8;
    /// Where the object is that says whether the game quits. Points of patrols are only given back otherwise.
    const MAIN: usize = 0x1_458c_f080;
    let room = |size: usize| Box::leak(vec![0_u64; size / 8].into_boxed_slice()).as_mut_ptr().expose_provenance();
    // SAFETY: the signature is that of the original, which the game calls when it starts. The objects are there.
    unsafe {
        *game.global::<Address>(SAVING) = room(0x40);
        *game.global::<Address>(MAIN) = room(0x2000);
        game.function::<unsafe extern "win64" fn()>(REGISTER_CLASSES)();
    }
}

const COUNT: u32 = 5;

/// People of whom some are gone, with some ways.
pub fn any_people(random: &mut Random) -> (Vec<Person>, Us) {
    crate::memory::forget();
    ways::forget();
    make_orders(random);
    let people: Vec<_> = (0..COUNT)
        .map(|index| Person { space: -3, is_gone: index > 0 && random.below(6) == 0, ..Person::default() })
        .collect();
    people::build(&people);
    package::set_people(&people);
    let mut us = Us::default();
    for _ in 0..3 {
        us.send_away(false);
    }
    (people, us)
}

pub fn any_way(random: &mut Random) -> Option<WayKey> {
    ways::key(random.below(4))
}

/// Somebody who is there.
fn anybody(people: &[Person], random: &mut Random) -> Option<ReferenceKey> {
    let number = random.below(COUNT) + 1;
    (!people[number as usize - 1].is_gone).then(|| key(number))
}

fn any_follow(people: &[Person], random: &mut Random) -> Follow {
    let next = any_order(random).map(|order| Next {
        order,
        search: None,
        path: any_path(random),
        joins_at: any_flag(random).then(|| random.between(0.0, 9.0)),
    });
    let ends = Ends { follower_at: any_area(random), leader_at: any_area(random), leader_leaves: any_area(random) };
    Follow {
        leader: anybody(people, random),
        inputs: Inputs {
            needs_sight: any_flag(random),
            accompanies: any_flag(random),
            until_seen: any_flag(random),
            warns: any_flag(random),
            protects: any_flag(random),
            ends,
            ..Inputs::default()
        },
        range: [random.between(0.0, 400.0), random.between(0.0, 400.0)],
        way: any_way(random),
        next,
        is_leader_free: any_flag(random),
        seconds_unseen: random.between(0.0, 9.0),
        ..Follow::default()
    }
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_followers() {
    const NEW: usize = 0x1_406d_b130;
    const LOAD_AND_SAVE: [usize; 2] = [0x1_406d_b9b0, 0x1_406d_b5d0];
    const AFTER_LOADING: usize = 0x1_406d_bf10;
    let game = made_up_world();
    follow::IS_STOPPING.set(true);
    for seed in crate::seeds(1000) {
        let mut random = Random::new(seed);
        let (people, mut us) = any_people(&mut random);
        let world = People(people.clone());
        let ours = any_follow(&people, &mut random);
        let bytes = written(|writer| ours.save(&world, &mut Saves, writer));
        let mut loaded = read(&bytes, |reader| Follow::load(&world, &mut Saves, reader));
        // The distances are sorted after loading.
        let [one, other] = ours.range;
        let ours = Follow { range: [one.min(other), one.max(other)], ..ours };
        assert_eq!(loaded, ours, "seed {seed}");
        let sorted_bytes = written(|writer| ours.save(&world, &mut Saves, writer));

        events::begin(seed);
        let gait = Movement::default();
        let mut companion = follow::Ours { us: &mut us, people: &people, points: &[], next: &[], gait };
        loaded.after_loading(&FollowSettings::default(), &mut companion);
        let mut our_events = events::take();
        // The game notes the leader after it has begun to search.
        our_events.rotate_left(1);

        events::begin(seed);
        let state = new_state(&game, NEW);
        assert_eq!(load_and_save(&game, &bytes, state, LOAD_AND_SAVE), sorted_bytes, "seed {seed}");
        after_loading(&game, AFTER_LOADING, state, 1);
        events::compare(&our_events, &events::take(), &format!("seed {seed}"));
        follow::compare(&loaded, &us, state, &format!("seed {seed}"));
    }
    follow::IS_STOPPING.set(false);
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_wanderers() {
    const NEW: usize = 0x1_4071_5090;
    const LOAD_AND_SAVE: [usize; 2] = [0x1_4071_5460, 0x1_4071_5310];
    let game = made_up_world();
    for seed in crate::seeds(1000) {
        let mut random = Random::new(seed);
        let (people, _) = any_people(&mut random);
        let now = random.between(0.0, 100.0);
        package::set_clock(&game, now);
        let world = People(people);
        let asked = any_way(&mut random);
        let ours = Wander {
            area: any_area(&mut random),
            pause: if random.below(3) == 0 { Moment::LONG_AGO } else { Moment::after(now, random.between(-9.0, 9.0)) },
            least_distance: random.between(0.0, 500.0),
            prefers_roads: any_flag(&mut random),
            asked: asked.map(|way| if Saves.is_search(way) { Asked::Search(way) } else { Asked::Way(way) }),
            frames_waited: 0,
        };
        let bytes = written(|writer| ours.save(now, &world, &mut Saves, writer));
        let loaded = read(&bytes, |reader| Wander::load(now, &world, &mut Saves, reader));
        let state = new_state(&game, NEW);
        let their_bytes = load_and_save(&game, &bytes, state, LOAD_AND_SAVE);
        assert_eq!(their_bytes, bytes, "seed {seed}");
        assert_eq!(get::<Address>(state, 8) != 0, ours.area.is_some(), "seed {seed}");
        assert_eq!(wander::read(state, &loaded), loaded, "seed {seed}");
        assert_eq!(Wander { pause: ours.pause, ..loaded }, ours, "seed {seed}");
    }
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_escorts() {
    const NEW: usize = 0x1_406d_0110;
    const LOAD_AND_SAVE: [usize; 2] = [0x1_406d_0620, 0x1_406d_0320];
    const AFTER_LOADING: usize = 0x1_406d_08c0;
    const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    let game = made_up_world();
    for seed in crate::seeds(1000) {
        let mut random = Random::new(seed);
        let random = &mut random;
        let (people, mut us) = any_people(random);
        let world = People(people.clone());
        let now = random.between(0.0, 100.0);
        package::set_clock(&game, now);
        let player = anybody(&people, random);
        // SAFETY: the game has it there.
        unsafe { *game.global(PLAYER_HANDLE) = player.map_or(0x1000, |player| crate::handle(Some(player))) };
        let ours = Escort {
            goal: any_area(random),
            escorted: (0..random.below(4)).filter_map(|_| anybody(&people, random)).collect(),
            way: any_way(random),
            is_measuring: false,
            delay: random.between(0.0, 1.0),
            next_wave: Moment::after(0.0, if any_flag(random) { f32::MAX } else { now + 2.0 }),
            distances: [(); 2].map(|()| random.between(0.0, 900.0)),
            has_begun: any_flag(random),
            prefers_roads: any_flag(random),
            waits: any_flag(random),
            has_arrived: any_flag(random),
            is_done: any_flag(random),
        };
        let bytes = written(|writer| ours.save(now, &world, &mut Saves, writer));
        let loaded = read(&bytes, |reader| Escort::load(now, &world, &mut Saves, reader));
        let state = new_state(&game, NEW);
        assert_eq!(load_and_save(&game, &bytes, state, LOAD_AND_SAVE), bytes, "seed {seed}");
        escort::compare(&loaded, state, &format!("seed {seed}"));
        escort::compare(&ours, state, &format!("seed {seed}"));

        // Older saves do not say whether somebody has arrived, and those who were done begin again after much older ones.
        let mut old_bytes = bytes.clone();
        old_bytes.remove(bytes.len() - 10);
        for version in [0x16, 0x17, 0x24] {
            VERSION.set(version);
            let old = read(&old_bytes, |reader| Escort::load(now, &world, &mut Saves, reader));
            let state = new_state(&game, NEW);
            load(&game, &old_bytes, state, LOAD_AND_SAVE[0]);
            escort::compare(&old, state, &format!("seed {seed}, version {version}"));
        }
        VERSION.set(NEWEST);

        let process: Address = get(thing(1), PROCESS);
        after_loading(&game, AFTER_LOADING, state, 1);
        let own = Where { position: Vec3::ZERO, space: None };
        let guide = Guide {
            place: own,
            heading: 0.0,
            is_on_furniture: false,
            is_busy_with_furniture: false,
            is_moving: false,
            usual_movement: Movement::WALKS,
            movement: Movement::WALKS,
            package_speed: None,
            must_run: false,
        };
        let mut escorter = escort::Ours {
            us: &mut us,
            people: &people,
            traits: &[escort::Traits::default(); COUNT as usize],
            guide,
            player: player.map(|player| crate::handle(Some(player))),
            escorts_player: false,
            is_complete: false,
        };
        loaded.after_loading(&mut escorter);
        assert_eq!(escorter.escorts_player, get::<bool>(process, 0xe3), "seed {seed}");
    }
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_patrols() {
    const LOAD_AND_SAVE: [usize; 2] = [0x1_406f_0750, 0x1_406f_04d0];
    const AFTER_LOADING: usize = 0x1_406f_0e00;
    let game = made_up_world();
    patrol::IS_RUNNING.set(true);
    for seed in crate::seeds(1500) {
        let mut random = Random::new(seed);
        let random = &mut random;
        // The points are those of a made-up patrol.
        crate::memory::forget();
        ways::forget();
        make_orders(random);
        let mut pair = patrol::Pair::new(&game, seed, random);
        pair.theirs(&game, None, random);
        let first = Some(key(1)).filter(|&first| pair.made.is_there(first));
        let (repeats, near) = (any_flag(random), any_flag(random).then_some(places::space(-3)));
        let (ours, mut patroller) = pair.ours();
        if let Some(first) = first {
            ours.route.begin(first, repeats, near, &mut patroller);
            for _ in 0..random.below(5) {
                ours.route.advance(repeats, false, &mut patroller);
            }
        }
        let sought = |random: &mut Random| any_order(random).map(|order| Sought { order, search: None });
        let (next, arrival, departure) = (sought(random), sought(random), sought(random));
        let ahead = Ahead { is_searching: false, arrival, departure, next, path: any_path(random) };
        *ours = Patrol {
            radius: random.between(0.0, 100.0),
            route: std::mem::take(&mut ours.route),
            way: None,
            ahead,
            passes: any_flag(random),
            is_done: any_flag(random),
            takes_off: any_flag(random),
            uses_marker: any_flag(random),
            sits_down: any_flag(random),
        };
        ours.route.seconds_there = random.between(0.0, 9.0);
        let world = People(pair.people.clone());
        let bytes = written(|writer| pair.ours.save(&world, &mut Saves, writer));
        let loaded = read(&bytes, |reader| Patrol::load(&world, &mut Saves, reader));
        assert_eq!(loaded, pair.ours, "seed {seed}");

        events::begin(seed);
        pair.ours = loaded;
        crate::route::MADE.set(pair.made.clone());
        let (ours, mut patroller) = pair.ours();
        ours.after_loading(&mut patroller);
        let our_events = events::take();

        events::begin(seed);
        assert_eq!(load_and_save(&game, &bytes, pair.state, LOAD_AND_SAVE), bytes, "seed {seed}");
        after_loading(&game, AFTER_LOADING, pair.state, pair.number());
        events::compare(&our_events, &events::take(), &format!("seed {seed}"));
        pair.compare(&format!("seed {seed}"));
    }
    patrol::IS_RUNNING.set(false);
}
