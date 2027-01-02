//! People who travel.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{
    life::{Flight, Movement},
    packages::{
        choose::Closeness,
        places::{Area, Nearness},
        rules::flags::Flags,
        tree::walk::{
            order::{Order, WayKey, Where},
            travel::{Guest, Haste, Inputs, Scene, Spread, Travel, TravelSettings, Traveler},
        },
    },
};
use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    escort::USUAL,
    events::{self, did},
    handle, key, made_up_world,
    memory::{Address, class, get, object, put},
    package::{self, People, Theirs},
    people::{self, PROCESS, Person, STATE},
    places, saves, thing, walks_as_us,
    wander::{any_area, any_on_way, any_position},
    ways::{self, Us, Ways},
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40da_75a0, is_immobile as _),
    (0x1_40d8_9e60, is_animated as _),
    (0x1_40e0_fe20, is_passenger as _),
    (0x1_40db_0f00, allow_warp as _),
    (0x1_40d8_1530, land_in as _),
    (0x1_406a_2df0, count_search as _),
    (0x1_40e3_60b0, noted_goal as _),
    (0x1_40e2_adf0, no as _),
    (0x1_40e7_38c0, rest_idles as _),
    (0x1_40e4_5ec0, is_turning as _),
    (0x1_40da_ea10, turn as _),
    (0x1_40e3_bf50, reconsider as _),
    (0x1_4070_5010, nothing as _),
    (0x1_40e1_c650, disarm as _),
    (0x1_40d8_5160, warp as _),
    (0x1_403f_73d0, no as _),
    (0x1_40e3_b0b0, command as _),
    (0x1_40d7_20c0, face as _),
];

/// What a reference is one of, and the flags of its record. One of them makes a marker one in the sky.
const BASE: usize = 0xe0;
const BITS: usize = 0x10;
/// Where somebody has a flag that they can move.
const SWITCHES: usize = 0x2d0;
const CAN_MOVE: u32 = 1 << 22;
/// Where a process has the record of its package, the flags of that as they are now, and its speed.
const PACKAGE: usize = 0x20;
const FLAGS: usize = 0x3c;
const SPEED: usize = 0x43;
/// Where the record has its own flags.
const RECORD_FLAGS: usize = 0x20;
/// The number of the input with the area.
const INPUT: u8 = 7;

thread_local! {
    /// Whether somebody of this test travels now.
    pub static IS_RUNNING: Cell<bool> = const { Cell::new(false) };
    static WORLD: RefCell<State> = RefCell::default();
}

/// What is true besides what all tests know.
#[derive(Clone, Debug)]
struct State {
    guest: Guest,
    /// Whether they have a command, and whether the package has a speed.
    haste: [bool; 2],
    speed: u8,
    sky_marker: u32,
    noted_goal: Option<Vec3>,
    has_time: bool,
    can_move: bool,
    is_turning: bool,
    looks_at_something: bool,
}

impl Default for State {
    fn default() -> Self {
        let guest = Guest {
            closeness: Closeness::High,
            is_player: false,
            is_immobile: false,
            is_animated: false,
            is_passenger: false,
            is_on_furniture: false,
            flight: Flight::None,
            floats: false,
            may_turn: false,
            haste: Haste::Nothing,
        };
        Self {
            guest,
            haste: [false; 2],
            speed: 0,
            sky_marker: 0,
            noted_goal: None,
            has_time: false,
            can_move: false,
            is_turning: false,
            looks_at_something: false,
        }
    }
}

fn world<R>(answer: impl FnOnce(&mut State) -> R) -> R {
    WORLD.with_borrow_mut(answer)
}

/// Whether somebody of this test looks at something, and whether there is time for a search. Others ask that as well.
pub fn looks_at_something() -> bool {
    world(|world| world.looks_at_something)
}

pub fn has_time() -> bool {
    world(|world| world.has_time)
}

pub fn is_way_valid() -> bool {
    !world(|world| world.is_turning)
}

unsafe extern "win64" fn is_immobile(_: Address) -> u32 {
    world(|world| world.guest.is_immobile.into())
}

unsafe extern "win64" fn is_animated(_: Address) -> bool {
    world(|world| world.guest.is_animated)
}

unsafe extern "win64" fn is_passenger(_: Address) -> bool {
    world(|world| world.guest.is_passenger)
}

unsafe extern "win64" fn is_turning(_: Address) -> bool {
    world(|world| world.is_turning)
}

unsafe extern "win64" fn allow_warp(_: Address, may_warp: bool) {
    did("may warp", [f32::from(may_warp)]);
}

unsafe extern "win64" fn land_in(_: Address, _: Address, _: bool, searches: bool, _: bool) {
    did("land in", [f32::from(searches)]);
}

/// What [`crate::patrol`] does not ask: whether they look for a good place to land.
pub fn note_landing(searches: bool) {
    if IS_RUNNING.get() {
        did("search for landing", [f32::from(searches)]);
    }
}

/// Stands for `BGSAIOperationsMeter::LogPathing`. Patrols compare its counter.
unsafe extern "win64" fn count_search(meter: Address) {
    const COUNTER: usize = 4;
    if IS_RUNNING.get() {
        did("count search", []);
    } else {
        put(meter, COUNTER, get::<u32>(meter, COUNTER) + 1);
    }
}

unsafe extern "win64" fn noted_goal(_: Address) -> Address {
    world(|world| world.noted_goal).map_or(0, |goal| {
        let place = object(0x10);
        put(place, 0, goal.to_array());
        place
    })
}

unsafe extern "win64" fn yes(_: Address) -> bool {
    true
}

unsafe extern "win64" fn no(_: Address) -> bool {
    false
}

unsafe extern "win64" fn nothing(_: Address, _: u32, _: Address) {}

unsafe extern "win64" fn rest_idles(_: Address) {
    did("rest idles", []);
}

unsafe extern "win64" fn turn(_: Address, heading: f32, tolerance: f32) {
    did("turn", [heading, tolerance]);
}

unsafe extern "win64" fn reconsider(_: Address, seconds: f32) {
    did("reconsider", [seconds]);
}

unsafe extern "win64" fn disarm(_: Address, _: Address, _: Address, _: bool) {
    did("disarm", []);
}

unsafe extern "win64" fn face(_: Address, heading: f32) {
    did("face", [heading]);
}

unsafe extern "win64" fn command(_: Address) -> u32 {
    world(|world| world.haste[0].into())
}

unsafe extern "win64" fn warp(
    _: Address,
    position: Address,
    heading: f32,
    _: f32,
    cell: Address,
    space: Address,
    _: bool,
    _: bool,
    _: bool,
) {
    let place = Where { position: places::vector(position), space: places::space(places::space_of_game(cell, space)) };
    did("warp to", places::numbers(&place).into_iter().chain([heading]));
}

/// How somebody flies who is to land, in a request of the game for that, if it is one.
pub fn perch_of_game(request: Address) -> Option<u32> {
    const LANDS: usize = 0x160;
    thread_local!(static CLASS: Address = {
        let request = Box::leak(vec![0_u64; 0x200 / 8].into_boxed_slice()).as_mut_ptr().expose_provenance();
        // SAFETY: the constructor of requests to land, and room for what it makes.
        unsafe { std::mem::transmute::<usize, extern "win64" fn(Address) -> Address>(0x1_4079_4f40)(request) };
        get(request, 0)
    });
    (CLASS.with(|&class| class) == get::<Address>(request, 0)).then(|| get(request, LANDS))
}

struct Ours<'a> {
    us: &'a mut Us,
}
walks_as_us!(Ours<'_>);

impl Traveler for Ours<'_> {
    fn guest(&self) -> Guest {
        world(|world| world.guest)
    }
    fn goal_of(&self, way: WayKey) -> Option<Vec3> {
        let (order, _) = self.us.orders.get(ways::number(Some(way)) as usize - 1)?;
        Some(order.goal.position)
    }
    fn is_way_valid(&self) -> bool {
        is_way_valid()
    }
    fn is_sky_marker(&self, reference: ReferenceKey) -> bool {
        world(|world| world.sky_marker == handle(Some(reference)))
    }
    fn has_time_to_search(&mut self) -> bool {
        has_time()
    }
    fn count_search(&mut self) {
        did("count search", []);
    }
    fn noted_goal(&self) -> Option<Vec3> {
        world(|world| world.noted_goal)
    }
    fn note_goal(&mut self, position: Vec3) {
        did("remember", position.to_array());
    }
    fn movement_of_package(&self) -> Movement {
        let speed = world(|world| world.speed);
        Movement::default().with_speed(f4_ai::packages::rules::flags::Speed::from_number(speed).unwrap())
    }
    fn movement_to_travel(&self) -> Movement {
        did("movement to travel", []);
        USUAL.get()
    }
    fn movement_within(&self, distance_squared: f32, limit: f32) -> Movement {
        did("movement within", [distance_squared, limit]);
        USUAL.get()
    }
    fn be_blocked(&mut self, may_warp: Option<bool>) {
        if let Some(may_warp) = may_warp {
            did("may warp", [f32::from(may_warp)]);
        }
        did("blocked", []);
    }
    fn land_at(&mut self, reference: ReferenceKey, searches: bool) {
        did("search for landing", [f32::from(searches)]);
        did("land", [handle(Some(reference)) as f32]);
    }
    fn land_in(&mut self, input: u8, searches: bool) {
        assert_eq!(input, INPUT);
        did("land in", [f32::from(searches)]);
    }
    fn fly(&mut self, order: &Order, perch: Option<ReferenceKey>) -> Option<WayKey> {
        did("perch", [handle(perch) as f32]);
        f4_ai::packages::tree::walk::order::Walker::go(self.us, order)
    }
    fn take_off(&mut self) {
        did("take off", []);
    }
    fn stop_flying(&mut self) {
        did("stop flying", []);
    }
    fn warp(&mut self, to: Where, heading: f32) {
        did("warp to", places::numbers(&to).into_iter().chain([heading]));
    }
    fn face(&mut self, heading: f32) {
        did("face", [heading]);
    }
    fn turn(&mut self, heading: f32, tolerance: f32) {
        did("turn", [heading, tolerance]);
    }
    fn rest_idles(&mut self) {
        did("rest idles", []);
    }
    fn reconsider_package(&mut self) {
        did("reconsider", [0.0]);
    }
    fn disarm(&mut self) {
        did("disarm", []);
    }
}

/// What both remember has to be the same.
fn compare(ours: &Travel, us: &Us, state: Address, context: &str) {
    let flags = [ours.is_new, ours.has_disarmed, ours.prefers_roads, ours.is_there];
    assert_eq!(flags, get::<[bool; 4]>(state, 0x20), "{context}");
    assert_eq!(ours.is_landing, get::<bool>(state, 0x29), "{context}: landing");
    assert_eq!(ours.goal.is_some(), get::<Address>(state, 8) != 0, "{context}: the goal");
    let way = ways::number_of_game(get(state, 0x18));
    assert_eq!(ways::number(ours.way), way, "{context}: the way, of {}", us.ways.count);
}

fn any_flag(random: &mut Random) -> bool {
    random.below(2) == 0
}

fn any_inputs(random: &mut Random) -> Inputs {
    Inputs {
        rides: random.below(3) == 0,
        prefers_roads: any_flag(random),
        goes_inside: any_flag(random),
        ignores_heading: random.below(3) == 0,
        searches_landing: any_flag(random),
        stops_at_edge: random.below(3) == 0,
        warps_in_dialogue: any_flag(random),
    }
}

/// An area around a person or in a space.
fn any_goal(random: &mut Random, people: &People, space: i32) -> Area {
    if random.below(3) != 0 {
        return any_area(random, space, 500.0);
    }
    let number = if random.below(4) == 0 { 1 } else { 2 };
    let kind = people.presence_kind(number);
    Area::Around(f4_ai::packages::places::Around::new(
        key(number),
        kind,
        random.between(20.0, 400.0),
        &Nearness::default(),
    ))
}

/// Changes what changes from frame to frame.
fn change(person: &mut Person, world: &mut State, goal: Option<Vec3>, random: &mut Random) {
    person.position = match goal {
        Some(goal) if random.below(3) == 0 => goal + any_position(random, 60.0),
        _ => person.position + any_position(random, 200.0),
    };
    person.sitting = if random.below(6) == 0 { random.below(8) } else { 0 };
    person.is_sitting = random.below(10) == 0;
    let guest = &mut world.guest;
    guest.is_on_furniture = person.is_sitting;
    guest.is_immobile = random.below(25) == 0;
    guest.is_animated = random.below(6) == 0;
    guest.is_passenger = random.below(6) == 0;
    if random.below(5) == 0 {
        guest.flight = if any_flag(random) { Flight::None } else { Flight::from_number(random.below(7) as u8) };
    }
    guest.floats = person.floats;
    world.has_time = random.below(4) != 0;
    world.can_move = random.below(4) != 0;
    world.is_turning = random.below(5) == 0;
    world.looks_at_something = random.below(5) == 0;
    guest.may_turn = world.can_move && !world.is_turning && !world.looks_at_something && person.sitting == 0;
    world.noted_goal = match goal {
        Some(goal) if random.below(4) != 0 => Some(goal + any_position(random, 400.0)),
        _ => None,
    };
    world.haste = [random.below(4) == 0, random.below(3) == 0];
    world.speed = random.below(4) as u8;
    guest.haste = match world.haste {
        [true, _] => Haste::Command,
        [false, true] => Haste::Package,
        _ => Haste::Nothing,
    };
}

/// Fills in what only this test reads from the person.
fn finish(state: &State, record_flags: Flags, flags: Flags) {
    let person = thing(1);
    put(person, STATE, (state.guest.flight as u32) << 14);
    let marker = object(0x200);
    put(marker, 0, class(&[(0x280, yes as _)]));
    for number in 1..=2 {
        let thing = thing(number);
        if thing != 0 {
            put(thing, BASE, marker);
            put(thing, BITS, get::<u32>(thing, BITS) | u32::from(state.sky_marker == number) << 13);
        }
    }
    put(person, SWITCHES, if state.can_move { CAN_MOVE } else { 0 });
    let (process, record): (Address, _) = (get(person, PROCESS), object(0x80));
    put(process, PACKAGE, record);
    let speed = if state.haste[1] { Flags::HAS_SPEED } else { Flags::empty() };
    put(process, FLAGS, (flags | speed).bits());
    put(process, SPEED, state.speed);
    put(record, RECORD_FLAGS, record_flags.bits());
}

fn set_inputs(theirs: &Theirs, inputs: &Inputs, random: &mut Random) {
    let Inputs { rides, prefers_roads, goes_inside, ignores_heading, .. } = *inputs;
    let Inputs { searches_landing, stops_at_edge, warps_in_dialogue, .. } = *inputs;
    // What is off can also be missing. Only for roads is it the other way round.
    let leaves_out = any_flag(random);
    theirs.set_flag(2, (!prefers_roads || !leaves_out).then_some(prefers_roads));
    let flags = [
        (1, rides),
        (3, goes_inside),
        (4, ignores_heading),
        (5, searches_landing),
        (6, stops_at_edge),
        (7, warps_in_dialogue),
    ];
    for (place, flag) in flags {
        theirs.set_flag(place, (flag || !leaves_out).then_some(flag));
    }
}

const NEW: usize = 0x1_4070_2640;

/// A state of the game that is new.
fn new_state(game: &Game) -> Address {
    let state = object(0x30);
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<unsafe extern "win64" fn(Address)>(NEW)(state) };
    state
}

#[test]
#[ignore = "needs private/kit"]
fn people_travel_in_the_same_way() {
    const BEGIN: usize = 0x1_4070_22f0;
    const GO_ON: usize = 0x1_4070_2160;
    const START_AT: usize = 0x1_4070_2380;
    let game = made_up_world();
    IS_RUNNING.set(true);
    let settings = TravelSettings::default();
    let mut seen = std::collections::BTreeMap::<String, u32>::new();
    for seed in crate::seeds(4000) {
        crate::memory::forget();
        ways::forget();
        let mut random = Random::new(seed);
        let random = &mut random;
        let space = [-3, 5][random.below(2) as usize];
        let inputs = any_inputs(random);
        let person = |random: &mut Random| Person {
            position: any_position(random, 400.0),
            space,
            radius: random.between(10.0, 60.0),
            floats: random.below(4) == 0,
            ..Person::default()
        };
        let mut people = vec![person(random), Person { is_thing: any_flag(random), ..person(random) }];
        let mut state = State { sky_marker: if random.below(4) == 0 { 2 } else { 0 }, ..State::default() };
        state.guest.is_player = random.below(5) == 0;
        state.guest.closeness =
            [Closeness::High, Closeness::High, Closeness::MiddleHigh, Closeness::Low][random.below(4) as usize];
        let their_state = new_state(&game);
        let (mut us, mut ours) = (Us::default(), Travel::default());
        // Other procedures let somebody travel without an input.
        let is_for_others = random.below(5) == 0;
        let other_player = object(0x400);
        if is_for_others {
            let area = any_goal(random, &People(people.clone()), space);
            ours = Travel::to(area);
        }
        let record_flags = [Flags::empty(), Flags::MUST_REACH_PLACE, Flags::MUST_REACH_PLACE | Flags::ONCE_PER_DAY]
            [random.below(3) as usize];
        let flags = if random.below(3) == 0 { Flags::WEAPON_UNEQUIPPED } else { Flags::empty() };
        for frame in 0..40 {
            let goal = ours.goal.and_then(|goal| goal.spot(&People(people.clone()))).map(|spot| spot.position);
            change(&mut people[0], &mut state, goal, random);
            if any_flag(random) {
                people[1].position += any_position(random, 60.0);
            }
            if random.below(60) == 0 {
                people[1].is_gone ^= true;
            }
            people::build(&people);
            package::set_people(&people);
            finish(&state, record_flags, flags);
            WORLD.set(state.clone());
            USUAL.set([Movement::WALKS, Movement::RUNS][random.below(2) as usize]);
            people::set_player(&game, if state.guest.is_player { thing(1) } else { other_player });

            let theirs = Theirs::new(thing(1), their_state, BEGIN);
            let around = People(people.clone());
            let given = (random.below(6) != 0).then(|| any_goal(random, &around, space));
            if let Some(area) = &ours.goal {
                put(their_state, 8, package::build_area(area));
            }
            theirs.set_area(0, given.as_ref());
            set_inputs(&theirs, &inputs, random);
            if random.below(20) == 0 {
                us.send_away(false);
            }
            let mut on_way = any_on_way(random, &us.ways);
            on_way.has_failed &= any_flag(random);
            us.ways.on_way = on_way;
            ways::theirs(|ways: &mut Ways| ways.on_way = on_way);

            let context = format!("seed {seed}, frame {frame}, {:?}, {on_way:?}", state.guest);
            let scene = Scene {
                person: key(1),
                inputs,
                world: &around,
                reconsiders: record_flags == Flags::MUST_REACH_PLACE,
                disarms: !flags.is_empty(),
                nearness: &Nearness::default(),
                settings: &settings,
            };
            let level = match state.guest.closeness {
                Closeness::High => 0_u32,
                Closeness::MiddleHigh => 1,
                Closeness::MiddleLow => 2,
                Closeness::Low => 3,
            };
            people::LEVEL.set(Some(level));
            if random.below(10) == 0 {
                // They are only loaded there.
                let start = ours.start(&scene, || Some((INPUT, given?)));
                let visitor = object(0x30);
                put(their_state, 0x25, inputs.stops_at_edge);
                put(their_state, 0x24, inputs.goes_inside && !inputs.stops_at_edge);
                theirs.call(&game, START_AT, visitor);
                let spread = match get::<[bool; 2]>(visitor, 0x1c) {
                    [false, false] => Spread::Middle,
                    [true, false] => Spread::Inside,
                    _ => Spread::Edge,
                };
                let their_start = package::area_of(get(visitor, 8)).map(|area| (area, spread));
                assert_eq!(start, their_start, "{context}");
                compare(&ours, &us, their_state, &context);
                continue;
            }
            events::begin(seed + frame);
            let mut traveler = Ours { us: &mut us };
            let outcome = ours.go_on(&scene, || Some((INPUT, given?)), &mut traveler);
            let our_events = events::take();
            for event in &our_events {
                *seen.entry(event.what.clone()).or_default() += 1;
            }

            events::begin(seed + frame);
            let (their_outcome, _) = theirs.go_on(&game, GO_ON, 0.1, true);
            events::compare(&our_events, &events::take(), &context);
            assert_eq!(outcome, their_outcome, "{context}");
            compare(&ours, &us, their_state, &context);
        }
    }
    people::LEVEL.set(None);
    IS_RUNNING.set(false);
    let expected = [
        "blocked",
        "count search",
        "disarm",
        "face",
        "get up",
        "go",
        "land",
        "land in",
        "may search",
        "may warp",
        "mount",
        "movement",
        "movement to travel",
        "movement within",
        "perch",
        "reconsider",
        "remember",
        "rest idles",
        "stop",
        "stop flying",
        "take off",
        "turn",
        "warp to",
    ];
    for what in expected {
        assert!(seen.get(what).is_some_and(|&count| count > 100), "{what}: {seen:?}");
    }
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_travelers() {
    const LOAD_AND_SAVE: [usize; 2] = [0x1_4070_2a00, 0x1_4070_2830];
    let game = made_up_world();
    for seed in crate::seeds(1000) {
        let mut random = Random::new(seed);
        let random = &mut random;
        let (people, us) = saves::any_people(random);
        let world = People(people);
        let ours = Travel {
            goal: saves::any_area(random),
            // The game only writes the number of an input if it has the list of them.
            input: None,
            way: saves::any_way(random),
            is_new: any_flag(random),
            has_disarmed: any_flag(random),
            prefers_roads: false,
            is_there: any_flag(random),
            is_landing: any_flag(random),
        };
        let bytes = saves::written(|writer| ours.save(&world, &mut saves::Saves, writer));
        let loaded = saves::read(&bytes, |reader| Travel::load(&world, &mut saves::Saves, reader));
        assert_eq!(loaded, ours, "seed {seed}");
        let state = new_state(&game);
        assert_eq!(saves::load_and_save(&game, &bytes, state, LOAD_AND_SAVE), bytes, "seed {seed}");
        compare(&ours, &us, state, &format!("seed {seed}"));

        // Before, saves did not say whether somebody lands.
        saves::VERSION.set(0x2c);
        let old = saves::read(&bytes[..bytes.len() - 1], |reader| Travel::load(&world, &mut saves::Saves, reader));
        let state = new_state(&game);
        saves::load(&game, &bytes[..bytes.len() - 1], state, LOAD_AND_SAVE[0]);
        compare(&old, &us, state, &format!("seed {seed}, older"));
        saves::VERSION.set(saves::NEWEST);
    }
}
