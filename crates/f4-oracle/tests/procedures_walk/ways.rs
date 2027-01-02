//! What people ask for when they go somewhere, on both sides.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::{
    life::Movement,
    packages::tree::walk::order::{Aim, Curves, OnWay, Order, Walker, WayKey, Where},
};
use f4_core::random::Random;
use f4_navigation::Facing;
use glam::Vec3;
use slotmap::{Key, KeyData};

use crate::{
    events::{asked, did},
    memory::{Address, class, get, object, put},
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
/// Bits for the search, and for what happens on the way.
const SEARCH_BITS: usize = 0xba;
const MORE_BITS: usize = 0xd8;
const CURVES: usize = 0x108;
/// The virtual functions of requests of those who fly.
const FLYING_REQUEST: usize = 0x1_42d0_0958;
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
    /// The number of the way that they look for while they go another one.
    pub pending: u32,
    /// What a search has found.
    pub found: Option<Vec3>,
}

impl Ways {
    fn add(&mut self) -> u32 {
        self.count += 1;
        self.current = self.count;
        self.count
    }

    /// Takes the way that was looked for, if there is one.
    fn take_pending(&mut self) {
        if self.pending != 0 {
            self.current = std::mem::take(&mut self.pending);
        }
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

/// Who has just asked for a way waits for it. Otherwise people could go on and on to the next place at once.
const WAITS: OnWay = OnWay { waits: true, walks: false, is_done: false, has_failed: false };

/// What somebody else asks for.
pub const ORDER: Order = Order {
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
    prefers_roads: false,
    waits_for_player: false,
    may_warp: false,
    curves: None,
    flies: false,
    floats: false,
};

/// The pace of a request of the game, if it has one.
pub fn pace(request: Address) -> Option<f32> {
    let parameters: Address = get(request, PARAMETERS);
    (parameters != 0).then(|| get(parameters, PACE))
}

/// An order as numbers.
pub fn numbers(order: &Order) -> Vec<f32> {
    let Order { goal, radius, is_soft, aim, end_pace, goes_on, start, start_heading, starts_moving, ignores, .. } =
        order;
    let Order { prefers_roads, waits_for_player, may_warp, curves, flies, floats, .. } = order;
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
    numbers.extend([prefers_roads, waits_for_player, may_warp, flies, floats].map(|flag| f32::from(*flag)));
    numbers.extend(curves.iter().flat_map(|Curves { width, length }| [*width, *length].concat()));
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
        prefers_roads: get::<u16>(request, SEARCH_BITS) & 8 != 0,
        waits_for_player: get::<u32>(request, MORE_BITS) & 0x80 != 0,
        may_warp: get::<u32>(request, MORE_BITS) & 0x400 != 0,
        curves: (get::<u32>(request, CURVES) == 1).then(|| {
            let [width, length] = get(request, CURVES + 4);
            Curves { width, length }
        }),
        flies: get::<Address>(request, 0) == FLYING_REQUEST || crate::travel::perch_of_game(request).is_some(),
        floats: bits & 0x10 != 0,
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
    /// The ways for which they only stop.
    pub stops: Vec<u32>,
    /// The handle of the person, or 0 for 1.
    pub number: u32,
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
        self.ways.on_way = WAITS;
        is_accepted(order).then(|| self.add(*order))
    }

    fn stop(&mut self) {
        did("stop", []);
    }

    fn get_up(&mut self) {
        did("get up", [self.number.max(1) as f32]);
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
    /// Looks for a way from where they will be.
    pub fn go_soon(&mut self, order: &Order, seconds: f32) -> Option<WayKey> {
        let mut numbers = numbers(order);
        numbers.push(seconds);
        (asked("go soon", numbers).below(8) != 0).then(|| {
            self.orders.push((*order, None));
            self.ways.count += 1;
            self.ways.pending = self.ways.count;
            key(self.ways.pending).unwrap()
        })
    }

    /// Takes the way that they have looked for, if it is found.
    pub fn take_way(&mut self) {
        if asked("take way", []).below(2) == 0 {
            self.ways.take_pending();
        }
    }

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
    ///
    /// With `only_stops`, they are to stop where they are.
    pub fn send_away(&mut self, only_stops: bool) {
        let number = number(Some(self.add(ORDER)));
        if only_stops {
            self.stops.push(number);
        }
        theirs(Ways::add);
        let request = object(0x188);
        put(request, 0, class(&[(8, if only_stops { kind_of_stops as _ } else { no_kind as _ })]));
        put(request, 8, USERS);
        REQUESTS.with_borrow_mut(|all| all.push(request));
    }
}

/// Stands for `BGSDeferredPathHelper::BuildDeferredPath`.
unsafe extern "win64" fn go_soon(_: Address, _: Address, request: *const Address, seconds: f32, _: bool) -> bool {
    // SAFETY: the game passes a request.
    let request = unsafe { *request };
    let mut numbers = numbers(&read(request));
    numbers.push(seconds);
    let is_accepted = asked("go soon", numbers).below(8) != 0;
    put(request, 8, get::<u32>(request, 8) + USERS);
    if is_accepted {
        REQUESTS.with_borrow_mut(|all| all.push(request));
        theirs(|ways| {
            ways.count += 1;
            ways.pending = ways.count;
        });
    }
    is_accepted
}

/// Stands for `BGSDeferredPathHelper::CheckAndSetDeferredPath`.
unsafe extern "win64" fn take_way(_: Address, _: Address) -> bool {
    let is_found = asked("take way", []).below(2) == 0;
    if is_found {
        theirs(Ways::take_pending);
    }
    is_found
}

/// Gives the type of requests to stop.
unsafe extern "win64" fn kind_of_stops(_: Address) -> u32 {
    const KIND: usize = 0x1_4079_8c50;
    // SAFETY: the signature is that of the original, which only makes the number when it is called first.
    unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn() -> u32>(KIND)() }
}

/// The virtual functions of a request that only is there.
pub fn no_functions() -> Address {
    class(&[(8, no_kind as _)])
}

unsafe extern "win64" fn no_kind(_: Address) -> u32 {
    u32::MAX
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
    (0x1_4000_c5a0, go_soon as _),
    (0x1_4000_c7b0, take_way as _),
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
    if !is_search {
        theirs(|ways| ways.on_way = WAITS);
    }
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
    if let Some(perch) = crate::travel::perch_of_game(request) {
        did("perch", [perch as f32]);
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

pub unsafe extern "win64" fn get_up(actor: Address) {
    did("get up", [crate::handle_of(actor) as f32]);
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
