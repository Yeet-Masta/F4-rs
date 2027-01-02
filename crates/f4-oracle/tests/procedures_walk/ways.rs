//! What people ask for when they go somewhere, on both sides.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::{
    life::Movement,
    packages::tree::walk::order::{Aim, OnWay, Order, Walker, WayKey, Where},
};
use f4_core::random::Random;
use f4_navigation::Facing;
use glam::Vec3;
use slotmap::{Key, KeyData};

use crate::{
    events::{asked, did},
    memory::{Address, get, object, put},
    places::{self, where_of_game},
};

/// Where a `BSPathingRequest` has these things.
pub const START: usize = 0x10;
const START_BITS: usize = 0x3b;
const START_HEADING: usize = 0x40;
const TARGET: usize = 0x48;
pub const GOAL: usize = 0x58;
const GOAL_BITS: usize = 0x83;
const RADIUS: usize = 0x8c;
pub const END_PACE: usize = 0x90;
pub const GOES_ON: usize = 0x13a;
/// Whom somebody does not avoid, and how many these are.
const IGNORED: usize = 0xe8;
const IGNORED_COUNT: usize = 0xf0;
/// Where the speed of somebody on the way is.
const PARAMETERS: usize = 0x100;
const PACE: usize = 0x1c;
/// How many people have a request at once, so that it is never freed.
const USERS: u32 = 0x1000;

/// The way that somebody is on, for one of the two sides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ways {
    /// The number of their way, from 1, or 0.
    pub current: u32,
    /// How many there were.
    pub count: u32,
    pub on_way: OnWay,
    /// What a search has found.
    pub found: Option<Vec3>,
}

impl Ways {
    fn add(&mut self) -> u32 {
        self.count += 1;
        self.current = self.count;
        self.count
    }
}

thread_local! {
    pub static THEIRS: RefCell<Ways> = RefCell::default();
    /// The requests of the game with these numbers.
    static REQUESTS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
    /// The random numbers of the game.
    pub static RANDOM: RefCell<Random> = RefCell::new(Random::new(1));
}

pub fn theirs<R>(action: impl FnOnce(&mut Ways) -> R) -> R {
    THEIRS.with_borrow_mut(action)
}

pub fn forget() {
    THEIRS.take();
    REQUESTS.take();
}

pub fn key(number: u32) -> Option<WayKey> {
    (number != 0).then(|| KeyData::from_ffi(1 << 32 | u64::from(number)).into())
}

pub fn number(key: Option<WayKey>) -> u32 {
    key.map_or(0, |key| key.data().as_ffi() as u32)
}

/// The number of a request of the game, or 0 if it was refused.
pub fn number_of_game(request: Address) -> u32 {
    REQUESTS.with_borrow(|all| all.iter().position(|&one| one == request)).map_or(0, |index| index as u32 + 1)
}

/// The request with a number, or 0.
pub fn request(number: u32) -> Address {
    REQUESTS.with_borrow(|all| number.checked_sub(1).and_then(|index| all.get(index as usize).copied())).unwrap_or(0)
}

/// What somebody else asks for.
const ORDER: Order = Order {
    goal: Where { position: Vec3::ZERO, space: None },
    radius: 0.0,
    is_soft: false,
    aim: None,
    end_pace: 0.0,
    goes_on: false,
    start: None,
    start_heading: None,
    starts_moving: false,
    ignores: None,
};

/// The pace of a request of the game, if it has one.
pub fn pace(request: Address) -> Option<f32> {
    let parameters: Address = get(request, PARAMETERS);
    (parameters != 0).then(|| get(parameters, PACE))
}

/// An order as numbers.
pub fn numbers(order: &Order) -> Vec<f32> {
    let Order { goal, radius, is_soft, aim, end_pace, goes_on, start, start_heading, starts_moving, ignores } = order;
    let (kind, target) = match aim.map(|aim| aim.at) {
        None => (0.0, Vec3::ZERO),
        Some(Facing::Heading(heading)) => (1.0, Vec3::new(heading, 0.0, 0.0)),
        Some(Facing::Toward(point)) => (2.0, point),
    };
    let tolerance = aim.and_then(|aim| aim.tolerance).unwrap_or(f32::MAX);
    let mut numbers = vec![*radius, f32::from(*is_soft), *end_pace, f32::from(*goes_on)];
    numbers.extend(places::numbers(goal));
    numbers.extend([kind, target.x, target.y, target.z, tolerance, start_heading.unwrap_or(f32::MAX)]);
    numbers.extend([f32::from(*starts_moving), crate::handle(*ignores) as f32]);
    numbers.extend(start.iter().flat_map(places::numbers));
    numbers
}

/// The order that a request of the game stands for.
pub fn read(request: Address) -> Order {
    let bits: u8 = get(request, GOAL_BITS);
    let target: [f32; 3] = get(request, TARGET);
    let at = match bits & 0xc {
        0 => None,
        4 => Some(Facing::Heading(target[0])),
        _ => Some(Facing::Toward(target.into())),
    };
    let tolerance: f32 = get(request, TARGET + 0xc);
    let start = where_of_game(request + START);
    let start_heading: f32 = get(request, START_HEADING);
    Order {
        goal: where_of_game(request + GOAL),
        radius: get(request, RADIUS),
        is_soft: bits & 3 == 1,
        aim: at.map(|at| Aim { at, tolerance: (tolerance != f32::MAX).then_some(tolerance) }),
        end_pace: get(request, END_PACE),
        goes_on: get(request, GOES_ON),
        start: start.space.is_some().then_some(start),
        start_heading: (start_heading != f32::MAX).then_some(start_heading),
        starts_moving: get::<u8>(request, START_BITS) & 8 != 0,
        ignores: (get::<u32>(request, IGNORED_COUNT) > 0).then(|| crate::key(get(request, IGNORED))),
    }
}

/// What an order is answered with: whether somebody sets out.
fn is_accepted(order: &Order) -> bool {
    asked("go", numbers(order)).below(8) != 0
}

/// Our side of somebody who carries out orders.
#[derive(Debug, Default)]
pub struct Us {
    pub ways: Ways,
    /// What was asked for, for each way, and how fast they go there.
    pub orders: Vec<(Order, Option<f32>)>,
}

impl Walker for Us {
    fn way(&self) -> Option<WayKey> {
        key(self.ways.current)
    }

    fn on_way(&self) -> OnWay {
        self.ways.on_way
    }

    fn may_search(&mut self) -> bool {
        asked("may search", []).below(4) != 0
    }

    fn go(&mut self, order: &Order) -> Option<WayKey> {
        is_accepted(order).then(|| self.add(*order))
    }

    fn stop(&mut self) {
        did("stop", []);
    }

    fn get_up(&mut self) {
        did("get up", []);
    }

    fn mount(&mut self, rides: bool) -> bool {
        asked("mount", [f32::from(rides)]).below(10) == 0
    }

    fn set_movement(&mut self, movement: Movement, as_package_says: bool) {
        // The lowest bit says that they move at all.
        did("movement", [f32::from(movement.bits() | 1), f32::from(as_package_says)]);
    }
}

impl Us {
    pub fn search(&mut self, numbers: [f32; 7]) -> Option<WayKey> {
        did("search", numbers);
        Some(self.add(ORDER))
    }

    pub fn add(&mut self, order: Order) -> WayKey {
        self.orders.push((order, None));
        key(self.ways.add()).unwrap()
    }

    /// What was asked for the way that they are on now.
    pub fn current(&mut self) -> Option<&mut (Order, Option<f32>)> {
        self.orders.get_mut((self.ways.current as usize).wrapping_sub(1))
    }

    /// Lets somebody else send them away, on both sides.
    pub fn send_away(&mut self) {
        self.add(ORDER);
        theirs(Ways::add);
        let request = object(0x188);
        put(request, 0, object(0x40));
        put(request, 8, USERS);
        REQUESTS.with_borrow_mut(|all| all.push(request));
    }
}

/// What replaces functions of the game.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40da_f050, build as _),
    (0x1_40da_e310, go as _),
    (0x1_40da_e8e0, current as _),
    (0x1_40da_f800, walks as _),
    (0x1_40da_f7c0, is_done as _),
    (0x1_40da_f7e0, waits as _),
    (0x1_40da_f860, has_failed as _),
    (0x1_406a_2e00, may_search as _),
    (0x1_406c_0d00, mount as _),
    (0x1_40da_eda0, stop as _),
    (0x1_40e3_bc40, set_movement as _),
    (0x1_41b1_2e50, between as _),
    (0x1_41b1_2f30, signed_unit as _),
    (0x1_41b1_2ec0, unit as _),
    (0x1_4076_8700, at_position as _),
    (0x1_4076_8570, at_reference as _),
    (0x1_4076_8620, at_reference as _),
    (0x1_4076_8860, in_cell as _),
];

/// Stands for `Actor::BuildRequest`.
unsafe extern "win64" fn build(
    _: Address,
    request: *const Address,
    position: Address,
    cell: Address,
    world: Address,
    radius: f32,
    hazards: Address,
    _: bool,
) {
    assert_eq!(hazards, 0);
    // SAFETY: the game passes a request.
    let request = unsafe { *request };
    let bits: u8 = get(request, GOAL_BITS);
    places::write_where(request + GOAL, places::vector(position), places::space_of_game(cell, world));
    put(request, GOAL_BITS, bits);
    put(request, RADIUS, radius);
}

/// Stands for `Actor::SetPathfindingGoal`.
unsafe extern "win64" fn go(_: Address, request: *const Address) -> bool {
    const SEARCH: usize = 0x1_4078_e840;
    // SAFETY: the game passes a request, which has its type as the second function.
    let (request, is_search) = unsafe {
        let request = *request;
        let kind: unsafe extern "win64" fn(Address) -> u32 = std::mem::transmute(get::<Address>(get(request, 0), 8));
        let search: unsafe extern "win64" fn() -> u32 = std::mem::transmute(SEARCH);
        (request, kind(request) == search())
    };
    put(request, 8, get::<u32>(request, 8) + USERS);
    if is_search {
        let center = where_of_game(request + START).position;
        let on_road = match get::<[bool; 2]>(request, 0x180) {
            [false, false] => 0.0,
            [true, false] => 1.0,
            [false, true] => 2.0,
            _ => 3.0,
        };
        assert!(get::<bool>(request, 0x182), "the place has to be a random one");
        let person = where_of_game(request + 0x148).position;
        did("search", [center.x, center.y, center.z, get(request, 0x17c), get(request, 0x178), on_road, person.x]);
    }
    if is_search || is_accepted(&read(request)) {
        REQUESTS.with_borrow_mut(|all| all.push(request));
        theirs(Ways::add);
        true
    } else {
        false
    }
}

unsafe extern "win64" fn current(_: Address, found: *mut Address) {
    let request = request(theirs(|ways| ways.current));
    if request != 0 {
        put(request, 8, get::<u32>(request, 8) + 1);
    }
    // SAFETY: the game passes room for a pointer.
    unsafe { found.write(request) };
}

macro_rules! on_way {
    ($($name:ident)*) => {$(
        unsafe extern "win64" fn $name(_: Address) -> bool {
            theirs(|ways| ways.on_way.$name)
        }
    )*};
}
on_way!(walks is_done waits has_failed);

unsafe extern "win64" fn may_search(_: Address) -> bool {
    asked("may search", []).below(4) != 0
}

unsafe extern "win64" fn mount(_: Address, rides: bool) -> bool {
    asked("mount", [f32::from(rides)]).below(10) == 0
}

unsafe extern "win64" fn stop(_: Address, slows_by: f32) {
    assert_eq!(slows_by, 1.0);
    did("stop", []);
}

pub unsafe extern "win64" fn get_up(_: Address) {
    did("get up", []);
}

unsafe extern "win64" fn set_movement(_: Address, _: Address, movement: i32, as_package_says: bool) {
    did("movement", [(movement | 1) as f32, f32::from(as_package_says)]);
}

unsafe extern "win64" fn between(least: f32, most: f32) -> f32 {
    RANDOM.with_borrow_mut(|random| random.between(least, most))
}

unsafe extern "win64" fn signed_unit() -> f32 {
    RANDOM.with_borrow_mut(Random::signed_unit)
}

unsafe extern "win64" fn unit() -> f32 {
    RANDOM.with_borrow_mut(Random::unit)
}

/// Stands for `Pathing::MakePathingLocation` with a position near a reference.
unsafe extern "win64" fn at_position(_: Address, location: Address, position: Address, near: Address) -> Address {
    places::write_where(location, places::vector(position), crate::people::space(near));
    location
}

/// Notes that the game has a request now.
pub fn keep(request: Address) -> u32 {
    put(request, 8, get::<u32>(request, 8) + USERS);
    REQUESTS.with_borrow_mut(|all| all.push(request));
    theirs(Ways::add)
}

/// Stands for the function of a controller that takes a way with its request.
pub unsafe extern "win64" fn change_to(_: Address, way: *const Address, request: *const Address) {
    // SAFETY: the game passes both.
    let (way, request) = unsafe { (*way, *request) };
    did("change", numbers(&read(request)).into_iter().chain([get::<u32>(way, 0xa0) as f32]));
    keep(request);
}

/// Stands for the same with an actor or another reference.
unsafe extern "win64" fn at_reference(_: Address, location: Address, reference: Address) -> Address {
    let position = places::vector(reference + crate::people::POSITION);
    places::write_where(location, position, crate::people::space(reference));
    location
}

/// Stands for the same with a position in a cell and a world.
unsafe extern "win64" fn in_cell(
    _: Address,
    location: Address,
    position: Address,
    cell: Address,
    world: Address,
) -> Address {
    places::write_where(location, places::vector(position), places::space_of_game(cell, world));
    location
}
