//! What people ask for in the game when they want to go somewhere.

use std::cell::RefCell;

use f4_ai::packages::tree::{
    walk::order::{Aim, Curves, Order, Where},
    whole::{Journey, Leads},
};
use f4_navigation::{ClosedDoors, Facing};
use glam::Vec3;

use super::{StandIns, by_handle, objects_of, space_of, ways};
use crate::{
    answers,
    events::{Event, did, note},
    memory::{Address, MANY, get, object, put, room, stop},
    scene::{key, scene},
};

/// Where a `BSPathingRequest` has these things.
const START: usize = 0x10;
const START_BITS: usize = 0x3b;
const START_HEADING: usize = 0x40;
const TARGET: usize = 0x48;
const GOAL: usize = 0x58;
const GOAL_BITS: usize = 0x83;
const RADIUS: usize = 0x8c;
const END_PACE: usize = 0x90;
const GOES_ON: usize = 0x13a;
/// Whom somebody does not avoid, and how many these are.
const IGNORED: usize = 0xe8;
const IGNORED_COUNT: usize = 0xf0;
/// Bits for the search, and for what happens on the way.
const SEARCH_BITS: usize = 0xba;
const MORE_BITS: usize = 0xd8;
const CURVES: usize = 0x108;
/// What somebody is to do who lands, and where.
const PERCH: usize = 0x160;
/// Where a `BSPathingLocation` has the object for its cell, and that the cell and the world.
const CELL: usize = 0x20;

thread_local! {
    /// The requests of the game with the numbers from 1.
    static REQUESTS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
    static LANDING_CLASS: Address = {
        let request = room(0x200);
        // SAFETY: the constructor of `PathingRequestFlyLand`, and room for what it makes.
        unsafe { std::mem::transmute::<usize, extern "win64" fn(Address) -> Address>(0x1_4079_4f40)(request) };
        get(request, 0)
    };
}

pub fn forget() {
    REQUESTS.take();
}

/// The number of a request, or 0 if it was refused.
pub fn number(request: Address) -> u32 {
    REQUESTS.with_borrow(|all| all.iter().position(|&one| one == request)).map_or(0, |index| index as u32 + 1)
}

pub fn request(number: u32) -> Address {
    REQUESTS.with_borrow(|all| number.checked_sub(1).map(|index| all[index as usize])).unwrap_or(0)
}

/// Keeps a request, so that it is never freed.
fn keep(request: Address) {
    put(request, 8, get::<u32>(request, 8) + MANY);
    REQUESTS.with_borrow_mut(|all| all.push(request));
}

pub fn vector(address: Address) -> Vec3 {
    Vec3::from_array(get(address, 0))
}

/// Fills a `BSPathingLocation`.
fn write_where(location: Address, place: Where) {
    put(location, 0, [0_u64; 6]);
    put(location, 0, place.position.to_array());
    if place.space.is_some() {
        let cell = object(0x20);
        put(cell, 8, MANY);
        put(cell, 0x10, objects_of(place.space));
        put(location, CELL, cell);
    }
}

fn read_where(location: Address) -> Where {
    let cell: Address = get(location, CELL);
    let [cell, world] = if cell == 0 { [0; 2] } else { get(cell, 0x10) };
    Where { position: vector(location), space: space_of(cell, world) }
}

/// What a request asks for.
fn read(request: Address) -> Journey {
    let bits: u8 = get(request, GOAL_BITS);
    let target: [f32; 3] = get(request, TARGET);
    let at = match bits & 0xc {
        0 => None,
        4 => Some(Facing::Heading(target[0])),
        _ => Some(Facing::Toward(target.into())),
    };
    let tolerance: f32 = get(request, TARGET + 0xc);
    let start = read_where(request + START);
    let start_heading: f32 = get(request, START_HEADING);
    let order = Order {
        goal: read_where(request + GOAL),
        radius: get(request, RADIUS),
        is_soft: bits & 3 == 1,
        aim: at.map(|at| Aim { at, tolerance: (tolerance != f32::MAX).then_some(tolerance) }),
        end_pace: get(request, END_PACE),
        goes_on: get(request, GOES_ON),
        start: start.space.is_some().then_some(start),
        start_heading: (start_heading != f32::MAX).then_some(start_heading),
        starts_moving: get::<u8>(request, START_BITS) & 8 != 0,
        ignores: (get::<u32>(request, IGNORED_COUNT) > 0).then(|| by_handle(get(request, IGNORED))).flatten().map(key),
        prefers_roads: get::<u16>(request, SEARCH_BITS) & 8 != 0,
        waits_for_player: get::<u32>(request, MORE_BITS) & 0x80 != 0,
        may_warp: get::<u32>(request, MORE_BITS) & 0x400 != 0,
        curves: (get::<u32>(request, CURVES) == 1).then(|| {
            let [width, length] = get(request, CURVES + 4);
            Curves { width, length }
        }),
        flies: LANDING_CLASS.with(|&class| class) == get::<Address>(request, 0),
        floats: bits & 0x10 != 0,
    };
    let leads = if order.flies { Leads::Landing(by_handle(get(request, PERCH)).map(key)) } else { Leads::There };
    // For most ways it is as always.
    let closed_doors = match get::<u32>(request, MORE_BITS) >> 2 & 3 {
        1 => None,
        2 => Some(ClosedDoors::Avoid),
        3 => Some(ClosedDoors::IfAllowed),
        other => stop(format_args!("closed doors count as {other}")),
    };
    Journey { leads, closed_doors, ..Journey::from(order) }
}

/// Whether a request is one for a place that is close to somebody.
fn is_search(request: Address) -> bool {
    const SEARCH: usize = 0x1_4078_e840;
    // SAFETY: requests have their type as the second function, and the other is one of the game without arguments.
    unsafe {
        let kind: unsafe extern "win64" fn(Address) -> u32 = std::mem::transmute(get::<Address>(get(request, 0), 8));
        let search: unsafe extern "win64" fn() -> u32 = std::mem::transmute(SEARCH);
        kind(request) == search()
    }
}

/// Stands for `Actor::SetPathfindingGoal`.
unsafe extern "win64" fn go(_: Address, request: *const Address) -> bool {
    // SAFETY: the game passes a request.
    let request = unsafe { *request };
    if is_search(request) {
        let center = vector(request + START);
        let on_road = match get::<[bool; 2]>(request, 0x180) {
            [true, false] => 1.0,
            [false, true] => 2.0,
            _ => 0.0,
        };
        did("search", &[center.x, center.y, center.z, get(request, 0x17c), get(request, 0x178), on_road]);
        keep(request);
        ways(|ways| ways.go(None));
        return true;
    }
    let journey = read(request);
    let is_refused = super::ask_again("go", 8);
    keep(request);
    let way = ways(|ways| if is_refused { ways.add(Some(journey.clone())) } else { ways.go(Some(journey.clone())) });
    note(Event::Go(Box::new(journey), if is_refused { 0 } else { way }));
    !is_refused
}

/// Stands for `BGSDeferredPathHelper::BuildDeferredPath`.
unsafe extern "win64" fn go_soon(_: Address, _: Address, request: *const Address, seconds: f32, _: bool) -> bool {
    // SAFETY: the game passes a request.
    let request = unsafe { *request };
    let journey = read(request);
    let is_refused = super::ask_again("go", 8);
    keep(request);
    let way = ways(|ways| {
        let way = ways.add(Some(journey.clone()));
        if !is_refused {
            ways.late = way;
        }
        way
    });
    note(Event::GoSoon(Box::new(journey), seconds, if is_refused { 0 } else { way }));
    !is_refused
}

/// Stands for `BGSDeferredPathHelper::CheckAndSetDeferredPath`.
unsafe extern "win64" fn take_way(_: Address, _: Address) -> bool {
    did("take way", &[]);
    ways(|ways| {
        let is_found = answers::is_late_way_found(&scene()) && ways.late != 0;
        if is_found {
            ways.current = std::mem::take(&mut ways.late);
        }
        is_found
    })
}

unsafe extern "win64" fn current(_: Address, found: *mut Address) {
    let request = request(ways(|ways| ways.current));
    if request != 0 {
        put(request, 8, get::<u32>(request, 8) + 1);
    }
    // SAFETY: the game passes room for a pointer.
    unsafe { found.write(request) };
}

macro_rules! on_way {
    ($($name:ident)*) => {$(
        unsafe extern "win64" fn $name(_: Address) -> bool {
            ways(|ways| ways.on_way(&scene()).$name)
        }
    )*};
}
on_way!(walks is_done waits has_failed);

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
    if hazards != 0 {
        stop(format_args!("a way has hazards"));
    }
    // SAFETY: the game passes a request.
    let request = unsafe { *request };
    let bits: u8 = get(request, GOAL_BITS);
    write_where(request + GOAL, Where { position: vector(position), space: space_of(cell, world) });
    put(request, GOAL_BITS, bits);
    put(request, RADIUS, radius);
}

/// Stands for `Pathing::MakePathingLocation` with a position near a reference.
unsafe extern "win64" fn at_position(_: Address, location: Address, position: Address, _: Address) -> Address {
    write_where(location, Where { position: vector(position), space: scene().space });
    location
}

/// Stands for the same with an actor or another reference.
unsafe extern "win64" fn at_reference(_: Address, location: Address, reference: Address) -> Address {
    write_where(location, scene().place_of(super::number(reference)));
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
    write_where(location, Where { position: vector(position), space: space_of(cell, world) });
    location
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[
    (0x1_40da_e310, go as _),
    (0x1_4000_c5a0, go_soon as _),
    (0x1_4000_c7b0, take_way as _),
    (0x1_40da_e8e0, current as _),
    (0x1_40da_f800, walks as _),
    (0x1_40da_f7c0, is_done as _),
    (0x1_40da_f7e0, waits as _),
    (0x1_40da_f860, has_failed as _),
    (0x1_40da_f050, build as _),
    (0x1_4076_8700, at_position as _),
    (0x1_4076_8570, at_reference as _),
    (0x1_4076_8620, at_reference as _),
    (0x1_4076_8860, in_cell as _),
];
