//! People who escort others.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{
    life::Movement,
    packages::{
        places::{Area, Nearness},
        rules::flags::Speed,
        tree::{
            Outcome,
            walk::{
                escort::{Escort, EscortSettings, Escorted, Escorter, Guide, Inputs, Lead, Scene, Targets},
                order::{Curves, OnWay, Order, WayKey, Where},
            },
        },
    },
};
use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_world::ReferenceKey;

use crate::{
    events::{self, asked, did},
    follow::IS_VALID,
    handle, handle_of, handles, key, made_up_world,
    memory::{Address, class, get, object, put},
    package::{self, People, Theirs},
    patrol,
    people::{self, PROCESS, Person, STATE},
    places, thing, walks_as_us,
    wander::{any_area, any_on_way, any_position},
    ways::{self, Us, Ways},
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40da_6f10, follows as _),
    (0x1_40d8_1ad0, lead as _),
    (0x1_40e2_17d0, release as _),
    (0x1_4043_5b30, tell_waits as _),
    (0x1_4043_5bf0, tell_goes_on as _),
    (0x1_4076_b7e0, rough_distance as _),
    (0x1_40e4_5440, nothing as _),
    (0x1_40e4_54a0, nothing as _),
    (0x1_40da_fed0, look_ahead as _),
    (0x1_40d7_1da0, has_to_end_idle as _),
    (0x1_40e3_58c0, end_idle as _),
    (0x1_40d8_1060, be_blocked as _),
    (0x1_40f9_2190, wave as _),
    (0x1_40e3_bae0, usual_movement as _),
    (0x1_4077_9cf0, new_locks as _),
    (0x1_4077_9db0, nothing as _),
    (0x1_40d7_1b70, passes as _),
    (0x1_4249_d2e0, length as _),
    (0x1_424a_4540, put_back as _),
];

/// Where a way has its length here.
const LENGTH: usize = 0xa8;
/// Where a request has these things.
const WIDTH: usize = 0xc0;
const PASSES: usize = 0xdc;
const RADIUS: usize = 0x8c;
/// Who needs much room, in what an actor has a pointer to.
const ROOM: usize = 0x418;
const ROOM_BITS: usize = 0x1d8;
/// Where the game has these things.
const SECONDS: usize = 0x1_45b5_b6d0;
const PLAYER_HANDLE: usize = 0x1_45aa_4390;
const WAVE: usize = 0x1_45a0_51e8;

/// Where the game has the distance from which people wait in rooms, and another one than outdoors.
const WAIT_INDOORS_SETTING: usize = 0x1_4371_b000;
const WAIT_INDOORS: f32 = 700.0;

const GUIDE: u32 = 1;
const COUNT: u32 = 5;

/// What was found out about both ways: none yet, only the own one, or both with their lengths. No length stands for no way.
type Measured = [Option<Option<f32>>; 2];

thread_local! {
    /// Whether searches for ways only measure them.
    pub static IS_MEASURING: Cell<bool> = const { Cell::new(false) };
    /// What is still to be taken by the game.
    static MEASURED: Cell<Option<Measured>> = const { Cell::new(None) };
    static THEIRS: RefCell<Vec<Traits>> = const { RefCell::new(Vec::new()) };
    /// How the one who leads moves as usual.
    pub static USUAL: Cell<Movement> = const { Cell::new(Movement::empty()) };
}

/// What is true of somebody, besides what all tests know.
#[derive(Clone, Copy, Debug, Default)]
pub struct Traits {
    /// Whether they have a package, whether the game made it, and whether it is for the one who leads.
    has_package: [bool; 3],
    needs_room: bool,
    has_to_end_idle: bool,
}

fn traits(actor: Address) -> Traits {
    THEIRS.with_borrow(|all| all[handle_of(actor) as usize - 1])
}

unsafe extern "win64" fn nothing(_: Address) {}

unsafe extern "win64" fn follows(actor: Address, leader: Address) -> bool {
    assert_eq!(handle_of(leader), GUIDE);
    traits(actor).has_package[2]
}

unsafe extern "win64" fn lead(
    actor: Address,
    leader: Address,
    _: Address,
    _: Address,
    least: f32,
    most: f32,
    rides: bool,
    _: bool,
) {
    assert_eq!(handle_of(leader), GUIDE);
    did("lead", [handle_of(actor) as f32, least, most, f32::from(rides)]);
}

unsafe extern "win64" fn release(_: Address, actor: Address) {
    did("release", [handle_of(actor) as f32]);
}

unsafe extern "win64" fn tell_waits(_: Address) {
    did("tell", [1.0]);
}

unsafe extern "win64" fn tell_goes_on(_: Address) {
    did("tell", [0.0]);
}

fn any_distance(start: Where, goal: Where) -> f32 {
    let mut random = asked("rough distance", [places::numbers(&start), places::numbers(&goal)].concat());
    if random.below(4) == 0 { 0.0 } else { random.between(0.0, 3000.0) }
}

/// Stands for `Pathing::ComputeLowPathDistance`.
unsafe extern "win64" fn rough_distance(_: Address, start: Address, goal: Address, distance: *mut f32) -> bool {
    let found = any_distance(places::where_of_game(start), places::where_of_game(goal));
    // SAFETY: the game passes room for a number.
    unsafe { distance.write(found) };
    found > 0.0
}

unsafe extern "win64" fn look_ahead(_: Address) {
    did("look ahead", []);
}

unsafe extern "win64" fn has_to_end_idle(actor: Address) -> bool {
    traits(actor).has_to_end_idle
}

unsafe extern "win64" fn end_idle(_: Address, _: Address, _: bool, _: bool) {
    did("end idle", []);
}

unsafe extern "win64" fn be_blocked(_: Address) {
    did("blocked", []);
}

/// Stands for `BGSAnimationSystemUtils::RunActionOnActor`.
unsafe extern "win64" fn wave(_: Address, action: Address, _: bool) {
    const TARGET: usize = 0x10;
    did("wave", [handle_of(get(action, TARGET)) as f32]);
}

unsafe extern "win64" fn usual_movement(
    _: Address,
    _: Address,
    distance: f32,
    short: f32,
    long: f32,
    _: bool,
    only_travels: bool,
) -> u32 {
    if crate::travel::IS_RUNNING.get() {
        if only_travels {
            did("movement to travel", []);
        } else {
            assert_eq!(short, long);
            did("movement within", [distance, short]);
        }
    }
    if patrol::IS_RUNNING.get() {
        did("movement for", [distance, short, long]);
    }
    USUAL.get().bits().into()
}

unsafe extern "win64" fn passes(_: Address) -> u8 {
    3
}

/// Stands for the constructor of what says which doors somebody can open. They never open any here.
unsafe extern "win64" fn new_locks(locks: Address, _: Address, _: bool) -> Address {
    put(locks, 0, ways::no_functions());
    put(locks, 8, 0x1000_u32);
    locks
}

unsafe extern "win64" fn length(way: Address) -> f32 {
    get(way, LENGTH)
}

unsafe extern "win64" fn put_back(_: Address, _: Address) -> bool {
    MEASURED.take();
    true
}

/// Notes a request to measure a way: where it begins and ends, how close, how wide, and for whom.
pub fn measure(request: Address) {
    let (start, goal) = (places::where_of_game(request + ways::START), places::where_of_game(request + ways::GOAL));
    let passes: u8 = get(request, PASSES);
    assert_eq!(passes & 3, 3);
    did_measure(start, goal, [get(request, RADIUS), get(request, WIDTH), f32::from(passes >> 4)]);
}

fn did_measure(start: Where, goal: Where, how: [f32; 3]) {
    did("measure", [&places::numbers(&start)[..], &places::numbers(&goal), &how].concat());
}

fn measured() -> Measured {
    let mut random = asked("measured", []);
    let [own, other] = [(); 2].map(|()| random.between(0.0, 3000.0));
    match random.below(10) {
        0 | 1 => [None, None],
        2 => [Some(Some(own)), None],
        3 => [Some(None), Some(Some(other))],
        4 => [Some(Some(own)), Some(None)],
        5 => [Some(None), Some(None)],
        _ => [Some(Some(own)), Some(Some(other))],
    }
}

/// Gives the game the answer to the first request, and then to the second.
pub fn take_measured(message: Address) -> bool {
    let (answer, rest) = match MEASURED.take() {
        Some([_, other]) => (other, None),
        None => {
            let measured = measured();
            (measured[0], measured[0].map(|_| measured))
        }
    };
    MEASURED.set(rest);
    let Some(length) = answer else { return false };
    let way = object(0xb0);
    put(way, 0, 0x1000_u32);
    put(way, IS_VALID, length.is_some());
    put(way, LENGTH, length.unwrap_or(-1.0));
    put(message, 8, [0, way]);
    true
}

/// Our side of somebody who escorts.
pub struct Ours<'a> {
    pub us: &'a mut Us,
    pub people: &'a [Person],
    pub traits: &'a [Traits],
    pub guide: Guide,
    pub player: Option<u32>,
    pub escorts_player: bool,
    pub is_complete: bool,
}

walks_as_us!(Ours<'_>);

fn place_of(person: &Person) -> Where {
    Where { position: person.position, space: places::space(person.space) }
}

impl Ours<'_> {
    fn index(person: ReferenceKey) -> usize {
        handle(Some(person)) as usize - 1
    }
}

impl Escorter for Ours<'_> {
    fn guide(&self) -> Guide {
        self.guide
    }

    fn escorted(&self, person: ReferenceKey) -> Option<Escorted> {
        let index = Self::index(person);
        let (person, traits) = (&self.people[index], &self.traits[index]);
        (!person.is_gone && !person.is_thing).then(|| Escorted {
            place: place_of(person),
            is_player: self.player == Some(index as u32 + 1),
            is_disabled: person.is_disabled,
            is_deleted: person.is_deleted,
            follows: traits.has_package == [true; 3],
            is_on_furniture: person.is_sitting,
        })
    }

    fn let_get_up(&mut self, person: ReferenceKey) {
        did("get up", [handle(Some(person)) as f32]);
    }

    fn lead(&mut self, person: ReferenceKey, lead: Lead) {
        did("lead", [handle(Some(person)) as f32, lead.range[0], lead.range[1], f32::from(lead.rides)]);
    }

    fn release(&mut self, person: ReferenceKey) {
        did("release", [handle(Some(person)) as f32]);
    }

    fn set_target(&mut self, target: ReferenceKey) {
        did("target", [handle(Some(target)) as f32]);
    }

    fn set_escorts_player(&mut self, escorts: bool) {
        self.escorts_player = escorts;
    }

    fn tell_waits(&mut self, waits: bool) {
        did("tell", [f32::from(waits)]);
    }

    fn complete(&mut self) {
        self.is_complete = true;
    }

    fn measure(&mut self, other: ReferenceKey, goal: Where, radius: Option<f32>) {
        let both = [0, Self::index(other)];
        let width = both.map(|index| self.people[index].path_radius).into_iter().fold(0.0, f32::max);
        let needs_room = both.iter().any(|&index| self.traits[index].needs_room);
        for index in both {
            let how = [radius.unwrap_or(f32::MAX), width, f32::from(needs_room)];
            did_measure(place_of(&self.people[index]), goal, how);
        }
    }

    fn measured(&mut self) -> Option<[Option<f32>; 2]> {
        let [own, other] = measured();
        Some([own?, other?])
    }

    fn go_soon(&mut self, order: &Order, seconds: f32) -> Option<WayKey> {
        self.us.go_soon(order, seconds)
    }

    fn take_way(&mut self) {
        self.us.take_way();
    }

    fn is_only_turning(&self, way: Option<WayKey>) -> bool {
        way.is_none_or(|way| self.us.stops.contains(&ways::number(Some(way))))
    }

    fn end_pace(&self, way: WayKey) -> f32 {
        self.us.orders[ways::number(Some(way)) as usize - 1].0.end_pace
    }

    fn stand(&mut self) {
        did("sits", [0.0]);
    }

    fn look_ahead(&mut self) {
        did("look ahead", []);
    }

    fn end_idle(&mut self) {
        if self.traits[0].has_to_end_idle {
            did("end idle", []);
        }
    }

    fn be_blocked(&mut self) {
        did("blocked", []);
    }

    fn wave(&mut self, person: ReferenceKey) {
        did("wave", [handle(Some(person)) as f32]);
    }

    fn rough_distance(&self, from: Option<ReferenceKey>, goal: Where) -> f32 {
        any_distance(place_of(&self.people[from.map_or(0, Self::index)]), goal)
    }
}

fn any_inputs(random: &mut Random) -> Inputs {
    let distance = |random: &mut Random, most: f32| (random.below(2) == 0).then(|| random.between(0.0, most));
    let curves = Curves {
        width: [(); 2].map(|()| random.between(1.0, 50.0)),
        length: [(); 2].map(|()| random.between(1.0, 50.0)),
    };
    Inputs {
        count: (random.below(4) != 0).then(|| random.below(COUNT + 1)),
        wait_distance: distance(random, 900.0),
        range: [distance(random, 300.0), distance(random, 600.0)],
        rides: random.below(2) == 0,
        prefers_roads: [None, Some(true), Some(false)][random.below(3) as usize],
        run_distance: distance(random, 900.0),
        walk_distance: if random.below(5) == 0 { Some(0.0) } else { distance(random, 900.0) },
        curves: (random.below(2) == 0).then_some(curves),
        waves: [distance(random, 2.0), distance(random, 4.0)],
    }
}

/// Gives the game the same. `goal` is there for those who follow, and the one of the state counts for who leads.
fn give_inputs(theirs: &Theirs, inputs: &Inputs, random: &mut Random) {
    theirs.set_input(1, inputs.count.map_or(0, count));
    for (place, number) in [
        (3, inputs.wait_distance),
        (4, inputs.range[0]),
        (5, inputs.range[1]),
        (8, inputs.run_distance),
        (14, inputs.walk_distance),
        (15, inputs.waves[0]),
        (16, inputs.waves[1]),
    ] {
        theirs.set_number(place, number);
    }
    theirs.set_flag(6, inputs.rides.then_some(true));
    theirs.set_flag(7, inputs.prefers_roads);
    // All four numbers have to be there, and the flag.
    let numbers = inputs.curves.map(|Curves { width, length }| [width[0], width[1], length[0], length[1]]);
    let missing = random.below(5) as usize;
    theirs.set_flag(9, if numbers.is_some() || missing < 4 { Some(true) } else { Some(false) });
    for index in 0..4 {
        let number = numbers.map(|numbers| numbers[index]);
        theirs.set_number(10 + index, number.or_else(|| (index != missing).then_some(1.0)));
    }
}

fn count(count: u32) -> Address {
    let input = object(0x20);
    put(input, 0x10, count);
    input
}

/// The input for those who are escorted: a list, or only one.
fn build_targets(targets: &Targets) -> Address {
    let input = object(0x40);
    let functions = class(&[(0x20, target as _), (0x58, list as _)]);
    put(input, 0, functions);
    match targets {
        Targets::One(one) => put(input, 0x10, handle(*one)),
        Targets::List(all) => {
            let list = object(0x40);
            let items = object((all.len() * 0x30).max(0x30));
            for (index, &one) in all.iter().enumerate() {
                put(items, index * 0x30, functions);
                put(items, index * 0x30 + 0x10, handle(one));
            }
            put(list, 0x20, items);
            put(list, 0x30, all.len() as u32);
            put(input, 0x20, list);
            put(input, 0x18, input + 0x20);
        }
    }
    input + 8
}

unsafe extern "win64" fn target(input: Address, handle: *mut u32, _: Address) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { handle.write(get(input, 0x10)) };
    handle
}

unsafe extern "win64" fn list(input: Address) -> Address {
    get(input, 0x18)
}

fn any_targets(random: &mut Random) -> Targets {
    let mut one = || (random.below(8) != 0).then(|| key(random.below(COUNT) + 1));
    let several = [(); 7].map(|()| one());
    match random.below(4) {
        0 => Targets::One(several[0].filter(|&one| one != key(GUIDE))),
        _ => Targets::List(several[..random.below(8) as usize].to_vec()),
    }
}

/// Changes what changes from frame to frame.
///
/// The player is never gone.
fn change(people: &mut [Person], traits: &mut [Traits], player: Option<u32>, random: &mut Random) {
    let guide = people[0].position;
    for (index, person) in people.iter_mut().enumerate() {
        person.position += any_position(random, 120.0);
        if random.below(8) == 0 {
            person.position = guide + any_position(random, 900.0);
        }
        person.angles.z = random.signed_angle();
        person.is_moving = random.below(2) == 0;
        person.is_sitting = random.below(25) == 0;
        person.sitting = if random.below(25) == 0 { 1 + random.below(7) } else { 0 };
        person.is_disabled = index > 0 && random.below(25) == 0;
        person.is_deleted = index > 0 && random.below(25) == 0;
        person.is_gone |= index > 0 && player != Some(index as u32 + 1) && random.below(80) == 0;
        if random.below(60) == 0 {
            person.space = [-3, 4, -3][random.below(3) as usize];
        }
    }
    for traits in traits {
        traits.has_to_end_idle = random.below(4) == 0;
        if random.below(4) == 0 {
            traits.has_package = [(); 3].map(|()| random.below(4) != 0);
        }
    }
}

/// Fills in what only this test reads from actors. Gives the package of who leads.
fn finish_actors(traits: &[Traits], package_speed: Option<u8>, must_run: bool) {
    for (number, traits) in (1..).zip(traits) {
        let actor = thing(number);
        if actor == 0 {
            continue;
        }
        let (process, package, room): (Address, _, _) = (get(actor, PROCESS), object(0x80), object(0x200));
        put(package, 0x20, u32::from(traits.has_package[1]) << 11);
        put(process, 0x20, if traits.has_package[0] { package } else { 0 });
        put(room, ROOM_BITS, u32::from(traits.needs_room) << 11);
        put(actor, ROOM, room);
    }
    let process: Address = get(thing(GUIDE), PROCESS);
    put(process, 0x3c, u32::from(package_speed.is_some()) << 13);
    put(process, 0x43, package_speed.unwrap_or(1));
    put(thing(GUIDE), STATE, get::<u32>(thing(GUIDE), STATE) | u32::from(must_run) << 29);
}

/// Compares what both remember.
pub fn compare(ours: &Escort, state: Address, context: &str) {
    let number = |offset: usize| get::<f32>(state, offset);
    let escorted: Vec<_> = ours.escorted.iter().map(|&person| handle(Some(person))).collect();
    assert_eq!(escorted, handles(state, 0x10), "{context}: those who are escorted");
    assert_eq!(ways::number(ours.way), ways::number_of_game(get(state, 0x28)), "{context}: the way");
    assert_eq!([ours.is_measuring; 2], [0x48, 0x50].map(|at| get::<Address>(state, at) != 0), "{context}: measuring");
    let next_wave = ours.next_wave.seconds_left(0.0);
    let numbers = [ours.delay, next_wave, ours.distances[0], ours.distances[1]];
    for (ours, offset) in numbers.into_iter().zip((0x68..).step_by(4)) {
        assert!(events::is_close(ours, number(offset)), "{context}: {ours} and {} at {offset:#x}", number(offset));
    }
    let flags = [ours.has_begun, ours.prefers_roads, ours.waits, ours.has_arrived, ours.is_done];
    assert_eq!(flags, get::<[bool; 5]>(state, 0x78), "{context}: the flags");
}

/// Somebody who escorts others, on both sides.
pub struct Pair {
    seed: u32,
    pub inputs: Inputs,
    pub goal: Option<Area>,
    pub targets: Targets,
    /// The one who leads, and then the others.
    pub people: Vec<Person>,
    traits: Vec<Traits>,
    player: Option<u32>,
    /// The state of the game.
    pub state: Address,
    pub ours: Escort,
    us: Us,
    pub now: f32,
}

impl Pair {
    pub fn new(game: &Game, seed: u32, random: &mut Random) -> Self {
        const NEW: usize = 0x1_406d_0110;
        let player = Some(random.below(COUNT) + 1).filter(|&player| player != GUIDE);
        let mut people: Vec<_> = (1..=COUNT)
            .map(|number| Person {
                space: -3,
                path_radius: random.between(10.0, 60.0),
                is_thing: random.below(20) == 0 && number != GUIDE && player != Some(number),
                ..Person::default()
            })
            .collect();
        people[0].position = any_position(random, 200.0);
        let any_traits = |_| Traits { needs_room: random.below(4) == 0, ..Traits::default() };
        let traits = (0..COUNT).map(any_traits).collect();
        let state = object(0x80);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(NEW)(state) };
        Self {
            seed,
            inputs: any_inputs(random),
            goal: (random.below(15) != 0).then(|| any_area(random, -3, 500.0)),
            targets: any_targets(random),
            people,
            traits,
            player,
            state,
            ours: Escort::default(),
            us: Us::default(),
            now: random.between(0.0, 100.0),
        }
    }

    /// Our escort, and who leads.
    pub fn ours(&mut self, guide: Guide) -> (&mut Escort, Ours<'_>) {
        let Self { us, people, traits, player, .. } = self;
        let escorter = Ours { us, people, traits, guide, player: *player, escorts_player: false, is_complete: false };
        (&mut self.ours, escorter)
    }

    /// Changes the world for a frame, and makes that of the game, with its procedure.
    pub fn theirs(&mut self, game: &Game, seconds: f32, random: &mut Random) -> (Theirs, Guide) {
        const BEGIN: usize = 0x1_406c_d410;
        change(&mut self.people, &mut self.traits, self.player, random);
        let package_speed = (random.below(3) == 0).then(|| random.below(4) as u8);
        let must_run = random.below(4) == 0;
        self.people[0].movement = [Movement::WALKS, Movement::RUNS][random.below(2) as usize].bits();
        people::build(&self.people);
        package::set_people(&self.people);
        finish_actors(&self.traits, package_speed, must_run);
        THEIRS.set(self.traits.clone());
        USUAL.set([Movement::WALKS, Movement::RUNS][random.below(2) as usize]);
        people::set_player(game, self.player.map_or_else(|| object(0x4c0), thing));
        package::set_clock(game, self.now);
        let wave_action = object(0x40);
        put(wave_action, 0x1a, 6_u8);
        // SAFETY: the game has these there.
        unsafe {
            *game.global(SECONDS) = seconds;
            *game.global(WAIT_INDOORS_SETTING) = WAIT_INDOORS;
            *game.global(PLAYER_HANDLE) = self.player.unwrap_or(0x1000);
            *game.global(WAVE) = wave_action;
        }

        let theirs = Theirs::new(thing(GUIDE), self.state, BEGIN);
        give_inputs(&theirs, &self.inputs, random);
        theirs.set_input(0, build_targets(&self.targets));
        theirs.set_area(2, self.goal.as_ref());
        put(self.state, 8, self.ours.goal.as_ref().map_or(0, package::build_area));
        let (package, of_actor) = (object(0x80), object(0x20));
        put(of_actor, 8, package);
        put(theirs.shared, 0x18, of_actor);
        put(theirs.shared, 8, package);

        let own = &self.people[0];
        let guide = Guide {
            place: place_of(own),
            heading: own.angles.z,
            is_on_furniture: own.is_sitting,
            is_busy_with_furniture: own.sitting != 0,
            is_moving: own.is_moving,
            usual_movement: USUAL.get(),
            movement: Movement::from_bits_retain(own.movement),
            package_speed: package_speed.and_then(Speed::from_number),
            must_run,
        };
        (theirs, guide)
    }

    /// Lets somebody else interfere, and decides how far the person is with their way. Both sides see the same.
    fn change_way(&mut self, random: &mut Random) -> OnWay {
        if random.below(12) == 0 {
            self.us.send_away(random.below(2) == 0);
        }
        let current = self.us.ways.current;
        if let Some((order, _)) = self.us.current()
            && random.below(6) == 0
        {
            order.end_pace = 1.0;
            put(ways::request(current), ways::END_PACE, 1.0_f32);
        }
        let on_way = any_on_way(random, &self.us.ways);
        self.us.ways.on_way = on_way;
        ways::theirs(|ways: &mut Ways| ways.on_way = on_way);
        on_way
    }

    /// Lets both go on for a frame, and compares them. Gives how it went, and what happened.
    fn go_on(&mut self, game: &Game, frame: u32, random: &mut Random) -> (Outcome, Guide, Vec<events::Event>) {
        const GO_ON: usize = 0x1_406c_d600;
        let (seconds, is_near_player) = (random.between(0.01, 1.2), random.below(8) != 0);
        self.now += seconds;
        people::IS_NEAR.set(is_near_player);
        let (theirs, guide) = self.theirs(game, seconds, random);
        let on_way = self.change_way(random);

        let seed = self.seed + frame;
        let context = format!("seed {}, frame {frame}, near {is_near_player}, {on_way:?}", self.seed);
        events::begin(seed);
        let (inputs, world) = (self.inputs.clone(), People(self.people.clone()));
        let (goal, targets) = (self.goal, self.targets.clone());
        let scene = Scene {
            person: key(GUIDE),
            inputs: &inputs,
            world: &world,
            seconds,
            is_near_player,
            now: self.now,
            nearness: &Nearness::default(),
            settings: &EscortSettings { wait_indoors: WAIT_INDOORS, ..EscortSettings::default() },
        };
        let (ours, mut escorter) = self.ours(guide);
        let outcome = ours.go_on(&scene, || goal, || targets, &mut escorter, &mut Random::new(seed));
        let notes = [escorter.escorts_player, escorter.is_complete];
        let our_events = events::take();

        events::begin(seed);
        ways::RANDOM.set(Random::new(seed));
        let (their_outcome, _) = theirs.go_on(game, GO_ON, seconds, is_near_player);
        events::compare(&our_events, &events::take(), &context);
        assert_eq!(outcome, their_outcome, "{context}");
        let process: Address = get(thing(GUIDE), PROCESS);
        assert_eq!(notes, [get(process, 0xe3), get::<u8>(process, 0xde) & 2 != 0], "{context}: the notes");
        compare(&self.ours, self.state, &context);
        (outcome, guide, our_events)
    }

    /// Ends it on both sides.
    fn stop(&mut self, game: &Game, guide: Guide) {
        const CLEAN_UP: usize = 0x1_406d_0960;
        let context = format!("seed {} at the end", self.seed);
        events::begin(self.seed);
        let (ours, mut escorter) = self.ours(guide);
        ours.stop(&mut escorter);
        let our_events = events::take();
        let who = object(0x10);
        put(who, 0, [thing(GUIDE), 0]);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(CLEAN_UP)(self.state, who) };
        events::compare(&our_events, &events::take(), &context);
        compare(&self.ours, self.state, &context);
    }
}

#[test]
#[ignore = "needs private/kit"]
fn people_escort_in_the_same_way() {
    let game = made_up_world();
    let mut seen = std::collections::BTreeMap::<String, u32>::new();
    IS_MEASURING.set(true);
    for seed in crate::seeds(3000) {
        crate::memory::forget();
        ways::forget();
        let mut random = Random::new(seed);
        let mut pair = Pair::new(&game, seed, &mut random);
        for frame in 0..40 {
            let (outcome, guide, events) = pair.go_on(&game, frame, &mut random);
            for event in events {
                *seen.entry(event.what).or_default() += 1;
            }
            if outcome != Outcome::Continues || random.below(50) == 0 {
                pair.stop(&game, guide);
                break;
            }
        }
    }
    IS_MEASURING.set(false);
    let rare =
        ["measured", "wave", "tell", "blocked", "go soon", "go", "lead", "release", "sits", "target", "end idle"];
    assert!(rare.iter().all(|&what| seen.get(what).is_some_and(|&count| count > 10)), "{seen:?}");
}
