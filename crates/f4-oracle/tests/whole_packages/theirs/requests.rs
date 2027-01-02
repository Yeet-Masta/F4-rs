//! What people ask for in the game when they want to go somewhere.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

use f4_ai::packages::{
    places::Space,
    tree::{
        guard::{Maneuver, Turning},
        walk::order::{Aim, Curves, Order, Where},
        whole::{Journey, Leads},
    },
};
use f4_navigation::{ClosedDoors, Facing, Hazard, HazardKind};
use glam::Vec3;

use super::{StandIns, by_handle, handle, objects_of, space_of, ways};
use crate::{
    answers,
    events::{Event, did, note},
    memory::{Address, MANY, get, object, put, room, stop},
    scene::{FIRST_ID, ME, key, scene},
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
/// The numbers that those have in saves whom somebody does not avoid, and how many these are.
const IGNORED: usize = 0xe8;
const IGNORED_COUNT: usize = 0xf0;
/// Bits for the search, and for what happens on the way.
const SEARCH_BITS: usize = 0xba;
const MORE_BITS: usize = 0xd8;
const CURVES: usize = 0x108;
/// Where a `BSPathingLocation` has the object for its cell, and that the cell and the world.
const CELL: usize = 0x20;
/// Where that object has the door behind which the place is. The game has nothing there.
const DOOR: usize = 0x20;
/// Where a request has how fast somebody is on the way, if that is not as usual.
const PARAMETERS: usize = 0x100;

thread_local! {
    /// The objects for cells, by the square and the door behind which they are.
    static CELLS: RefCell<HashMap<([i32; 2], Option<usize>), Address>> = RefCell::default();
    /// The requests of this frame.
    static NEW: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
    /// Where somebody looks who hovers next.
    static HEADING: Cell<f32> = const { Cell::new(0.0) };
    /// The requests of the game with the numbers from 1.
    static REQUESTS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
    static ARBITER: Address = {
        let arbiter = room(0x100);
        put(arbiter, 0, 0x1_4303_0028_usize);
        arbiter
    };
}

pub fn forget() {
    REQUESTS.take();
    CELLS.take();
}

/// The number of a request, or 0 if it was refused.
pub fn number(request: Address) -> u32 {
    REQUESTS.with_borrow(|all| all.iter().rposition(|&one| one == request)).map_or(0, |index| index as u32 + 1)
}

pub fn request(number: u32) -> Address {
    REQUESTS.with_borrow(|all| number.checked_sub(1).map(|index| all[index as usize])).unwrap_or(0)
}

/// The object in which the game has the way of somebody.
pub fn arbiter() -> Address {
    ARBITER.with(|&it| it)
}

/// Lets that object know the current way.
pub fn sync() {
    let (way, stage) = ways(|ways| (ways.current, ways.stage(&scene())));
    set_stage(stage as u32, request(way));
}

/// Lets somebody have a request, and be so far with it.
pub fn set_stage(stage: u32, request: Address) {
    put(arbiter(), 0x28, stage);
    put(arbiter(), 0x30, request);
}

/// What was asked for in a frame can be changed until its end.
pub fn finish(events: &mut [Event]) {
    let mut requests = NEW.take().into_iter();
    for event in events {
        if let Event::Go(journey, _) = event {
            let request = requests.next().expect("a request for each");
            **journey = read(request);
        }
    }
}

/// Keeps a request, so that it is never freed.
fn keep(request: Address) {
    put(request, 8, get::<u32>(request, 8) + MANY);
    REQUESTS.with_borrow_mut(|all| all.push(request));
}

/// Keeps what is only looked for, and gives the number of the way.
pub fn keep_search(request: Address, journey: &Journey) -> u32 {
    keep(request);
    ways(|ways| ways.add(Some(journey.clone())))
}

/// Lets somebody take another way, which was found before. Gives its number.
pub fn go_on_with(request: Address, journey: &Journey) -> u32 {
    keep(request);
    let way = ways(|ways| ways.go(Some(journey.clone())));
    sync();
    way
}

/// How fast somebody is to go a way, if that was said.
pub fn pace(request: Address) -> Option<f32> {
    const PACE: usize = 0x1c;
    let parameters: Address = get(request, PARAMETERS);
    (parameters != 0).then(|| get(parameters, PACE))
}

pub fn vector(address: Address) -> Vec3 {
    Vec3::from_array(get(address, 0))
}

/// The object for the cell of a location, which the game compares with others. Worlds have one for each square.
fn cell_of(place: Where, door: Option<usize>) -> Address {
    const SQUARE: f32 = 4096.0;
    let square = match place.space {
        None => return 0,
        Some(Space::Room(_)) => [0; 2],
        Some(Space::World(_)) => (place.position.truncate() / SQUARE).floor().to_array().map(|number| number as i32),
    };
    CELLS.with_borrow_mut(|cells| {
        *cells.entry((square, door)).or_insert_with(|| {
            let cell = object(0x30);
            put(cell, 8, MANY);
            put(cell, 0x10, objects_of(place.space));
            put(cell, DOOR, handle(door));
            cell
        })
    })
}

/// Fills a `BSPathingLocation`.
pub fn write_where(location: Address, place: Where) {
    put(location, 0, [0_u64; 6]);
    put(location, 0, place.position.to_array());
    put(location, CELL, cell_of(place, None));
}

/// Lets a location be the one behind a door.
pub fn write_behind(location: Address, door: usize) {
    let here = scene().place_of(ME);
    write_where(location, here);
    put(location, CELL, cell_of(here, Some(door)));
}

fn door_of(location: Address) -> Option<usize> {
    let cell: Address = get(location, CELL);
    if cell == 0 { None } else { by_handle(get(cell, DOOR)) }
}

fn read_where(location: Address) -> Where {
    let cell: Address = get(location, CELL);
    let [cell, world] = if cell == 0 { [0; 2] } else { get(cell, 0x10) };
    Where { position: vector(location), space: space_of(cell, world) }
}

/// The types of requests, by the functions of the game that give their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Kind {
    Ordinary = 0,
    Search = 0x1_4078_e840,
    Stop = 0x1_4079_8c50,
    Flee = 0x1_4079_2010,
    Fly = 0x1_4079_26c0,
    Act = 0x1_4079_32a0,
    Hover = 0x1_4079_3e60,
    Land = 0x1_4079_5140,
    Orbit = 0x1_4079_5bd0,
}

fn kind(request: Address) -> Kind {
    // SAFETY: requests have their type as the second function, and the others are some of the game without arguments.
    unsafe {
        let kind: unsafe extern "win64" fn(Address) -> u32 = std::mem::transmute(get::<Address>(get(request, 0), 8));
        let number = kind(request);
        let all = [Kind::Search, Kind::Stop, Kind::Flee, Kind::Fly, Kind::Act, Kind::Hover, Kind::Land, Kind::Orbit];
        let is_it = |it: &Kind| {
            let it: unsafe extern "win64" fn() -> u32 = std::mem::transmute(*it as usize);
            it() == number
        };
        all.into_iter().find(is_it).unwrap_or(Kind::Ordinary)
    }
}

/// What a request keeps away from.
fn hazards(request: Address) -> Vec<Hazard> {
    const SIZE: usize = 0x24;
    let hazards: Address = get(request, 0x98);
    if hazards == 0 {
        return Vec::new();
    }
    let (first, count): (Address, u32) = (get(hazards, 0), get(hazards, 0x10));
    let nodes = (0..count as usize).map(|place| first + place * SIZE);
    nodes
        .map(|node| Hazard {
            position: vector(node),
            radius: get(node, 0x18),
            cost: get(node, 0x1c),
            kind: match get(node, 0x20) {
                0_u32 => HazardKind::Sphere,
                other => stop(format_args!("somebody keeps away from a hazard of the kind {other}")),
            },
        })
        .collect()
}

/// What a request asks for.
pub fn read(request: Address) -> Journey {
    let (kind, bits) = (kind(request), get::<u8>(request, GOAL_BITS));
    let target: [f32; 3] = get(request, TARGET);
    let at = match bits & 0xc {
        0 => None,
        4 => Some(Facing::Heading(target[0])),
        _ => Some(Facing::Toward(target.into())),
    };
    let tolerance: f32 = get(request, TARGET + 0xc);
    let start = read_where(request + START);
    let start_heading: f32 = get(request, START_HEADING);
    let flies = matches!(kind, Kind::Fly | Kind::Act | Kind::Hover | Kind::Land | Kind::Orbit);
    let order = Order {
        // Who only wants to get away has no goal. Ours is where they are.
        goal: if kind == Kind::Flee { scene().place_of(ME) } else { read_where(request + GOAL) },
        radius: get(request, RADIUS),
        is_soft: bits & 3 == 1,
        aim: at.map(|at| Aim { at, tolerance: (tolerance != f32::MAX).then_some(tolerance) }),
        end_pace: get(request, END_PACE),
        goes_on: get(request, GOES_ON),
        // To say where they are changes nothing.
        start: (start.space.is_some() && start != scene().place_of(ME)).then_some(start),
        start_heading: (start_heading != f32::MAX).then_some(start_heading),
        starts_moving: get::<u8>(request, START_BITS) & 8 != 0,
        ignores: (get::<u32>(request, IGNORED_COUNT) > 0)
            .then(|| key((get::<u32>(request, IGNORED) - FIRST_ID) as usize)),
        prefers_roads: get::<u16>(request, SEARCH_BITS) & 8 != 0,
        waits_for_player: get::<u32>(request, MORE_BITS) & 0x80 != 0,
        may_warp: get::<u32>(request, MORE_BITS) & 0x400 != 0,
        curves: (get::<u32>(request, CURVES) == 1).then(|| {
            let [width, length] = get(request, CURVES + 4);
            Curves { width, length }
        }),
        flies,
        floats: bits & 0x10 != 0,
    };
    let behind = door_of(request + GOAL).map(key);
    let leads = match kind {
        Kind::Land => Leads::Landing(by_handle(get(request, 0x160)).map(key)),
        Kind::Flee => Leads::Away(get(request, 0x140)),
        Kind::Hover => Leads::Air(Maneuver::Hover { heading: HEADING.get() }),
        Kind::Orbit => {
            let direction = [None, Some(Turning::Clockwise), Some(Turning::Counterclockwise)];
            Leads::Air(Maneuver::Orbit { direction: direction[get::<u32>(request, 0x164) as usize] })
        }
        Kind::Act => {
            let target = by_handle(get(request, 0x164)).map_or_else(Default::default, key);
            Leads::Air(Maneuver::Grab { target, ignores_collisions: get(request, 0x190) })
        }
        Kind::Fly => Leads::Air(if bits & 3 == 2 { Maneuver::Halt } else { Maneuver::Arrive }),
        _ => behind.map_or(Leads::There, Leads::Behind),
    };
    // For most ways it is as always.
    let closed_doors = match get::<u32>(request, MORE_BITS) >> 2 & 3 {
        1 => None,
        2 => Some(ClosedDoors::Avoid),
        3 => Some(ClosedDoors::IfAllowed),
        other => stop(format_args!("closed doors count as {other}")),
    };
    Journey {
        leads,
        closed_doors,
        hazards: hazards(request),
        may_end_early: Some(get::<u16>(request, SEARCH_BITS) & 1 == 1),
        keeps_speed: get::<Address>(request, PARAMETERS) != 0,
        ..Journey::from(order)
    }
}

/// Stands for the function that lets those who hover look somewhere.
unsafe extern "win64" fn face(_: Address, target: Address) -> Address {
    HEADING.set(get(target, 0x10));
    target
}

/// Stands for `Actor::SetPathfindingGoal`.
unsafe extern "win64" fn go(_: Address, request: *const Address) -> bool {
    // SAFETY: the game passes a request.
    let request = unsafe { *request };
    if kind(request) == Kind::Search {
        let center = vector(request + START);
        let on_road = match get::<[bool; 2]>(request, 0x180) {
            [true, false] => 1.0,
            [false, true] => 2.0,
            _ => 0.0,
        };
        did("search", &[center.x, center.y, center.z, get(request, 0x17c), get(request, 0x178), on_road]);
        keep(request);
        ways(|ways| ways.go(None));
        sync();
        return true;
    }
    let journey = read(request);
    let is_refused = super::ask_again("go", 8);
    keep(request);
    NEW.with_borrow_mut(|new| new.push(request));
    let way = ways(|ways| if is_refused { ways.add(Some(journey.clone())) } else { ways.go(Some(journey.clone())) });
    note(Event::Go(Box::new(journey), if is_refused { 0 } else { way }));
    sync();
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
    let is_found = ways(|ways| {
        let is_found = answers::is_late_way_found(&scene()) && ways.late != 0;
        if is_found {
            ways.current = std::mem::take(&mut ways.late);
        }
        is_found
    });
    sync();
    is_found
}

unsafe extern "win64" fn current(_: Address, found: *mut Address) {
    let request = request(ways(|ways| ways.current));
    if request != 0 {
        put(request, 8, get::<u32>(request, 8) + 1);
    }
    // SAFETY: the game passes room for a pointer.
    unsafe { found.write(request) };
}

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

/// Stands for `BSPathingLocation::IsCloseTo`.
unsafe extern "win64" fn is_close(one: Address, other: Address, distance: f32) -> bool {
    let (one, other) = (read_where(one), read_where(other));
    one.space.is_some()
        && one.space == other.space
        && one.position.distance_squared(other.position) <= distance * distance
}

/// Stands for the constructor of a location from a position, near another one.
unsafe extern "win64" fn with_hint(location: Address, position: Address, hint: Address) -> Address {
    write_where(location, Where { position: vector(position), ..read_where(hint) });
    location
}

/// Stands for the functions that look for the navigation mesh at a location. There is none.
unsafe extern "win64" fn has_no_mesh(_: Address, _: Address) -> bool {
    false
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[
    (0x1_4248_af80, is_close as _),
    (0x1_4248_9110, with_hint as _),
    (0x1_4248_9ab0, has_no_mesh as _),
    (0x1_4248_9830, has_no_mesh as _),
    (0x1_40da_e310, go as _),
    (0x1_4000_c5a0, go_soon as _),
    (0x1_4000_c7b0, take_way as _),
    (0x1_40da_e8e0, current as _),
    (0x1_40da_f050, build as _),
    (0x1_4250_35e0, face as _),
    (0x1_40da_e680, go as _),
    (0x1_4076_8700, at_position as _),
    (0x1_4076_8570, at_reference as _),
    (0x1_4076_8620, at_reference as _),
    (0x1_4076_8860, in_cell as _),
];
