//! The game's side: objects that it takes for people, things and areas, and functions that answer it from the
//! [`World`].

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    ptr::null,
    sync::{MutexGuard, Once},
};

use f4_ai::{
    life::Flight,
    packages::{
        places::{Area, Around, Fixed, Kind, Nearness, Space, Surroundings},
        tree::{
            Outcome,
            live::{
                Animation, Deed, FoundPath, PathKind, Posture, Purpose, Resident, Stroll, Target, UseOrder, Walk,
                WalkManner,
            },
        },
    },
};
use f4_forms::{Any, FormId, Link};
use f4_oracle::game::{Game, game};
use f4_world::furniture::{Entry, Steps};
use glam::Vec3;

use super::world::{Event, FIRST_ID, ME, OTHER, OUTDOORS, PLACES, PLAYER, ROOMS, WORLDS, World};

/// The address of something in the game's memory.
pub type Object = usize;

/// So many users that the game never frees it.
const MANY_USERS: u32 = 1 << 30;

/// Writes into an object that [`room`] made, or the game.
pub fn put<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the objects are larger than all offsets that are used here, and only one thread has the game.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads from an object of the game.
pub fn get<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Room for an object, filled with zeros. It is never freed.
pub fn room(size: usize) -> Object {
    Box::leak(vec![0_u64; size.div_ceil(8)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// The objects of the game for one world.
struct Stage {
    world: World,
    things: Vec<Object>,
    bases: Vec<Object>,
    areas: Vec<Area>,
    /// The requests for ways, by their numbers.
    paths: Vec<Object>,
    process: Object,
    nearness: Nearness,
    /// What somebody is to use, until they have the way for it.
    orders: HashMap<Object, UseOrder<u32>>,
    /// The food that they equipped, and the item that they use for an animation.
    equipped: Option<u32>,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

fn with<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(|stage| action(stage.as_mut().expect("a stage")))
}

/// The world as it is for the game now.
pub fn with_world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    with(|stage| action(&mut stage.world))
}

/// Ends the process with a message, as nothing can be thrown through the game.
fn stop(what: std::fmt::Arguments<'_>) -> ! {
    eprintln!("{what}");
    std::process::abort()
}

/// The handle of a thing.
const FIRST_HANDLE: u32 = 100;
pub fn handle(number: Option<usize>) -> u32 {
    number.map_or(0, |number| FIRST_HANDLE + number as u32)
}
pub fn by_handle(handle: u32) -> Option<usize> {
    handle.checked_sub(FIRST_HANDLE).map(|number| number as usize)
}

impl Stage {
    fn number(&self, thing: Object) -> usize {
        match self.things.iter().position(|&it| it == thing) {
            Some(number) => number,
            None => stop(format_args!("the game means something at {thing:x}, which is no thing")),
        }
    }

    fn path_number(&self, request: Object) -> Option<u32> {
        if request == 0 {
            return None;
        }
        match self.paths.iter().position(|&it| it == request) {
            Some(number) => Some(number as u32),
            None => stop(format_args!("the game means an unknown request")),
        }
    }

    /// The request for a way, which is made for those that only the world knows.
    fn request(&mut self, path: Option<u32>) -> Object {
        let Some(path) = path else { return 0 };
        while self.paths.len() <= path as usize {
            let way = self.world.ways[self.paths.len()];
            let request = new_request(way.kind);
            set_goal(request, way.goal, way.space);
            self.paths.push(request);
        }
        self.paths[path as usize]
    }

    fn key(&self, number: Option<usize>) -> Option<f4_world::ReferenceKey> {
        number.map(|number| self.world.things[number].key)
    }

    fn act(&mut self, deed: Deed<u32>) {
        self.world.act_out(deed);
    }
}

// Objects.

extern "win64" fn unknown<const SLOT: usize>(object: Object) -> usize {
    stop(format_args!("the game calls function {SLOT:#x} of an object at {object:x}, which has no answer"))
}

/// A table of functions, with others that end the process.
pub fn table(functions: &[(usize, *const c_void)]) -> Object {
    const SLOTS: usize = 0x108;
    let table = room(SLOTS * 8);
    macro_rules! fill {
        ($($high:literal)*) => { $(fill!(@ $high 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);)* };
        (@ $high:literal $($low:literal)*) => { $(
            put(table, ($high * 16 + $low) * 8, unknown::<{ ($high * 16 + $low) * 8 }> as *const c_void);
        )* };
    }
    fill!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
    for &(offset, function) in functions {
        put(table, offset, function);
    }
    table
}

thread_local! {
    static THING_TABLE: Object = table(&[
        (0x138, is_ignored_by_sandbox as _), (0x270, is_talking as _), (0x3f0, is_child as _), (0x488, race as _),
        (0x460, model as _), (0x590, own_model as _), (0x638, heading as _), (0x668, use_at_once as _),
        (0x7c8, get_up as _), (0x7f0, fights as _),
    ]);
    static STATE_TABLE: Object = table(&[(0x118, set_posture as _), (0x120, posture as _)]);
    static LABEL_TABLE: Object = table(&[(8, has_label as _)]);
    static AREA_TABLE: Object = table(&[
        (0x08, copy_area as _), (0x18, std::ptr::with_exposed_provenance(IS_IN_SAME_SPACE)), (0x28, is_in_area as _), (0x30, area_heading as _), (0x38, area_position as _),
        (0x40, area_cell as _), (0x48, area_world as _), (0x50, area_outer_radius as _), (0x58, area_radius as _),
        (0x68, area_turns as _), (0x88, area_is_round as _), (0x90, area_reference as _),
        (0x98, is_area_valid as _), (0xb8, area_name as _), (0xc0, save_area as _), (0xd0, finish_area as _),
    ]);
    /// The game's menus, of which only is asked whether one stops the game.
    static MENUS: Object = room(0x200);
    static BASE_TABLE: Object = table(&[(0x170, is_object as _)]);
    static CELLS: [Object; 4] = std::array::from_fn(|number| {
        let cell = room(0x100);
        put(cell, 0x14, [ROOMS, OUTDOORS].concat()[number]);
        put(cell, 0x40, number < 2);
        put(cell, 0xc8, if number < 2 { 0 } else { worldspace(number - 2) });
        cell
    });
    static WORLDSPACES: [Object; 2] = std::array::from_fn(|number| {
        let world = room(0x300);
        put(world, 0x14, WORLDS[number]);
        world
    });
    /// The request that the game has for the two special kinds of ways.
    static SPECIAL_WAYS: RefCell<HashMap<u32, Object>> = RefCell::default();
}

pub fn worldspace(number: usize) -> Object {
    WORLDSPACES.with(|worlds| worlds[number])
}

pub fn cell_object(cell: Option<Link<f4_forms::cell::Cell>>) -> Object {
    let number = cell.map(World::cell_number);
    number.map_or(0, |number| CELLS.with(|cells| cells[number]))
}

fn world_object(space: Option<Space>) -> Object {
    match space {
        Some(Space::World(world)) => worldspace((world.id.0 - WORLDS[0]) as usize),
        _ => 0,
    }
}

/// The space that the game means with a cell and a world.
fn space_of(cell: Object, world: Object) -> Option<Space> {
    let room = CELLS.with(|cells| cells[..2].iter().position(|&it| it == cell));
    let world = WORLDSPACES.with(|worlds| worlds.iter().position(|&it| it == world));
    room.map(|room| World::space_of(room as u32).0).or_else(|| world.map(|world| World::space_of(world as u32 + 2).0))
}

/// Where the game has its table of handles.
const HANDLES: Object = 0x1_438c_d030;

/// Lets a world be the one that the game is in.
pub fn enter(world: World) {
    let (things, bases): (Vec<_>, Vec<_>) = (0..world.things.len())
        .map(|_| {
            let (thing, base) = (room(0x490), room(0x220));
            put(thing, 0, THING_TABLE.with(|&it| it));
            put(thing, 0x20, THING_TABLE.with(|&it| it));
            put(thing, 0xe0, base);
            put(thing, 0x100, room(0x60));
            put(thing, 0x128, STATE_TABLE.with(|&it| it));
            put(base, 0, BASE_TABLE.with(|&it| it));
            put(thing, LABELS, LABEL_TABLE.with(|&it| it));
            (thing, base)
        })
        .unzip();
    let process = room(0x100);
    put(things[ME], 0x300, process);
    let stage = Stage {
        world,
        things,
        bases,
        areas: Vec::new(),
        paths: Vec::new(),
        process,
        nearness: Nearness::default(),
        orders: HashMap::new(),
        equipped: None,
    };
    STAGE.set(Some(stage));
    update();
}

/// Tells the objects of the game what the world is like now.
pub fn update() {
    const PLAYER_HANDLE: Object = 0x1_45aa_4390;
    const CLOCK: Object = 0x1_45ac_7a08;
    const UI: Object = 0x1_458d_0898;
    with(|stage| {
        for (number, thing) in stage.world.things.iter().enumerate() {
            let (object, base) = (stage.things[number], stage.bases[number]);
            let flags = u32::from(thing.is_deleted) << 5
                | u32::from(thing.is_disabled) << 11
                | u32::from(thing.is_ignored) << 14;
            put(object, 0x10, flags);
            put(object, 0x14, FIRST_ID + number as u32);
            // The number of its handle, and a count of users, which the game leaves as it was.
            put(object, 0x28, (FIRST_HANDLE + number as u32) << 11 | 0x200);
            put(object, 0x1a, if number <= OTHER { 0x41_u8 } else { 0x40 });
            put(object, 0xb8, cell_object(thing.presence.cell));
            put(object, 0xc0, thing.presence.angle.to_array());
            put(object, 0xd0, thing.presence.position.to_array());
            let entry = HANDLES + 16 * (FIRST_HANDLE as usize + number);
            put(entry, 0, if thing.is_gone { 0_u32 } else { 1 << 26 });
            put(entry, 8, object + 0x20);

            put(base, 0x14, thing.presence.base.unwrap().id.0);
            let kind = match thing.presence.kind {
                Kind::Furniture => 0x2a_u8,
                Kind::IdleMarker => 0x31,
                _ => 0x24,
            };
            put(base, 0x1a, kind);
            if kind == 0x2a {
                let flags = match thing.purpose {
                    Some(Purpose::Bed) => 1_u32 << 31,
                    Some(Purpose::Special) => 1 << 29,
                    _ => 0,
                };
                put(base, 0x17c, flags);
                put(base, 0x188 + 0x10, if thing.purpose.is_some() { PLACES as u32 } else { 0 });
            } else if kind == 0x31 {
                let record = &thing.record;
                put(base, 0xc0, [record.animations.flags, record.animations.list.len() as u8]);
                put(base, 0xd0, record.animations.wait);
                put(base, 0xd8, record.archetype.map_or(0, |it| it.id.0 as usize));
                put(base, 0xe0, record.flavor.map_or(0, |it| it.id.0 as usize));
            }
        }
        let (world, me) = (&stage.world, stage.things[ME]);
        for (number, &is_loaded) in world.loaded_cells.iter().enumerate() {
            CELLS.with(|cells| put(cells[number], 0x44, if is_loaded { 2_u8 } else { 1 }));
        }
        MENUS.with(|&menus| {
            put(menus, 0x1e0, u32::from(world.is_stopped));
            put(UI, 0, menus);
        });
        put(me, 0x130, (world.flight as u32) << 14);
        put(me, 0x134, u32::from(world.is_entering) << 18);
        put(me, 0x2d0, u32::from(world.is_paralyzed) << 31 | 1 << 22);
        put(stage.process, 0xdf, world.closeness as u8);
        put(CLOCK, 0, world.now);
        put(PLAYER_HANDLE, 0, handle(Some(PLAYER)));
    });
}

// Ways.

const KIND_OF_CLOSE_POINT: Object = 0x1_4078_e840;
const KIND_OF_STOP: Object = 0x1_4079_8c50;

extern "win64" fn close_point_kind(_: Object) -> u32 {
    // SAFETY: a function without arguments, which gives a number.
    unsafe { std::mem::transmute::<Object, extern "win64" fn() -> u32>(KIND_OF_CLOSE_POINT)() }
}
extern "win64" fn stop_kind(_: Object) -> u32 {
    // SAFETY: as above.
    unsafe { std::mem::transmute::<Object, extern "win64" fn() -> u32>(KIND_OF_STOP)() }
}

/// A request that the game makes itself.
fn new_request(kind: PathKind) -> Object {
    const CONSTRUCT: Object = 0x1_4077_b570;
    let request = room(0x140);
    // SAFETY: the constructor, and room for what it makes.
    unsafe { std::mem::transmute::<Object, extern "win64" fn(Object) -> Object>(CONSTRUCT)(request) };
    let class = match kind {
        PathKind::Ordinary => None,
        PathKind::ClosePoint => Some(close_point_kind as *const c_void),
        PathKind::Stop => Some(stop_kind as _),
    };
    if let Some(class) = class {
        put(request, 0, table(&[(8, class)]));
    }
    put(request, 8, MANY_USERS);
    request
}

/// Writes the goal into a request.
fn set_goal(request: Object, goal: Vec3, space: Option<Space>) {
    let cell = room(0x20);
    put(cell, 8, MANY_USERS);
    let room = match space {
        Some(Space::Room(cell)) => cell_object(Some(cell)),
        _ => 0,
    };
    put(cell, 0x10, [room, world_object(space)]);
    put(request, 0x58, goal.to_array());
    put(request, 0x78, cell);
}

/// Stands for `Actor::BuildRequest`.
extern "win64" fn build_request(
    _: Object,
    request: &Object,
    goal: &[f32; 3],
    cell: Object,
    world: Object,
    radius: f32,
    avoid: Object,
    is_walking_out: bool,
) {
    assert_eq!(avoid, 0);
    set_goal(*request, Vec3::from(*goal), space_of(cell, world));
    put(*request, 0x8c, radius);
    // Nobody reads this here. It tells the two kinds of searches apart.
    put(*request, 0x110, if is_walking_out { 1_u32 } else { 0 });
}

/// What a request of the game asks for.
fn walk_of(request: Object, stage: &Stage) -> Walk {
    let flags: u8 = get(request, 0x83);
    let cell: [Object; 2] = get(get(request, 0x78), 0x10);
    let facing = (flags & 0xc == 4).then(|| (get(request, 0x48), get(request, 0x54)));
    let is_land = has_landing(request);
    let uses_furniture = get::<u16>(request, 0xba) & 1 == 0;
    let manner = if is_land {
        WalkManner::Land(stage.key(by_handle(get(request, 0x160))).unwrap())
    } else if get::<u32>(request, 0x110) == 1 {
        assert!(uses_furniture);
        let keeps_walking = get(request, 0x13a);
        assert_eq!(get::<f32>(request, 0x90) == SPEED, keeps_walking);
        WalkManner::IntoFurniture { keeps_walking }
    } else if uses_furniture {
        WalkManner::ToFurniture
    } else {
        WalkManner::Ordinary
    };
    if flags & 3 == 0 || flags & 3 == 3 {
        stop(format_args!("the goal is neither an area nor a point"));
    }
    Walk {
        position: Vec3::from(get::<[f32; 3]>(request, 0x58)),
        space: space_of(cell[0], cell[1]),
        radius: get(request, 0x8c),
        is_area: flags & 3 == 2,
        facing,
        manner,
    }
}

/// Whether a request is one to fly and land, which has more fields than others.
fn has_landing(request: Object) -> bool {
    LANDING_TABLE.with(|&table| get::<Object>(request, 0) == table)
}

thread_local! {
    static LANDING_TABLE: Object = {
        let request = room(0x200);
        // SAFETY: the constructor of `PathingRequestFlyLand`, and room for what it makes.
        unsafe { std::mem::transmute::<Object, extern "win64" fn(Object) -> Object>(0x1_4079_4f40)(request) };
        get(request, 0)
    };
}

fn keep(request: Object) {
    put(request, 8, MANY_USERS);
}

/// Stands for `Actor::SetPathfindingGoal`.
extern "win64" fn go(_: Object, request: &Object) -> bool {
    keep(*request);
    with(|stage| {
        stage.request(stage.world.ways.len().checked_sub(1).map(|last| last as u32));
        let walk = walk_of(*request, stage);
        stage.world.go(&walk);
        stage.paths.push(*request);
    });
    true
}

/// A list of answers has nothing here, until something is searched for it.
const IS_IN_USE: usize = 4;

/// Forgets all searches if a list of answers is a new one.
fn look_at_answers(queue: Object, stage: &mut Stage) {
    if queue == 0 || !get::<bool>(queue, IS_IN_USE) {
        stage.world.searches.clear();
        stage.world.answers.clear();
    }
}

/// The same for the list that somebody has now.
pub fn forget_old_answers(queue: Object) {
    with(|stage| look_at_answers(queue, stage));
}

/// Stands for `BSPathManager::BuildPath`.
extern "win64" fn search(_: Object, request: &Object, queue: &Object, _: bool) -> bool {
    keep(*request);
    with(|stage| {
        look_at_answers(*queue, stage);
        put(*queue, IS_IN_USE, true);
        stage.request(stage.world.ways.len().checked_sub(1).map(|last| last as u32));
        let walk = walk_of(*request, stage);
        stage.world.search(&walk);
        stage.paths.push(*request);
    });
    true
}

/// Stands for `BSActorPathingMessageQueue::TryPop`.
extern "win64" fn next_answer(queue: Object, message: &mut [Object; 3]) -> bool {
    with(|stage| {
        look_at_answers(queue, stage);
        let Some(answer) = stage.world.next_answer() else { return false };
        let request = stage.request(Some(answer.path));
        keep(request);
        *message = [usize::from(answer.found.is_none()), request, 0];
        if let Some(found) = &answer.found {
            message[2] = solution(found);
            set_starts(request, &found.starts);
        }
        true
    })
}

/// A `BSPathingSolution`.
pub fn solution(found: &FoundPath) -> Object {
    const NODE: usize = 0x48;
    let (solution, nodes) = (room(0xb0), room(NODE * found.points.len().max(1)));
    for (number, point) in found.points.iter().enumerate() {
        put(nodes, NODE * number, point.position.to_array());
        put(nodes, NODE * number + 0x38, point.tangent.to_array());
    }
    put(solution, 0, MANY_USERS);
    put(solution, 0x90, nodes);
    put(solution, 0xa0, found.points.len() as u32);
    solution
}

/// Writes into a request where the way can begin.
pub fn set_starts(request: Object, starts: &[(Vec3, Option<f32>)]) {
    const START: usize = 0x38;
    let others = room(START * starts.len().max(1));
    for (number, &(position, heading)) in starts.iter().enumerate() {
        let start = if number == 0 { request + 0x10 } else { others + START * (number - 1) };
        put(start, 0, position.to_array());
        put(start, 0x2b, u8::from(heading.is_some()));
        put(start, 0x30, heading.unwrap_or(5.0));
    }
    put(request, 0x120, others);
    put(request, 0x130, starts.len() as u32 - 1);
}

extern "win64" fn cell_of_path(_: Object, cell: &Object) -> Object {
    get(*cell, 0x10)
}
extern "win64" fn world_of_path(_: Object, cell: &Object) -> Object {
    get(*cell, 0x18)
}

/// Stands for `Actor::GetCurrentPathingRequest`.
extern "win64" fn current_path(_: Object, out: &mut Object) {
    let request = with(|stage| stage.request(stage.world.path));
    if request != 0 {
        keep(request);
    }
    if *out != 0 {
        put(*out, 8, get::<u32>(*out, 8) - 1);
    }
    *out = request;
}

extern "win64" fn clear_path(_: Object) {
    with(|stage| stage.act(Deed::ForgetPath));
}
extern "win64" fn is_walking(_: Object) -> bool {
    with_world(|world| world.is_walking)
}
extern "win64" fn waits(_: Object) -> bool {
    with_world(|world| world.waits)
}
extern "win64" fn has_arrived(_: Object) -> bool {
    with_world(|world| world.has_arrived)
}
extern "win64" fn has_failed(_: Object) -> bool {
    with_world(|world| world.has_failed)
}
extern "win64" fn destination(_: Object, out: &mut [f32; 3]) -> bool {
    let goal = with_world(|world| world.destination);
    *out = goal.unwrap_or_default().to_array();
    goal.is_some()
}
extern "win64" fn turn(_: Object, heading: f32, tolerance: f32) -> bool {
    with_world(|world| world.turn(heading, tolerance))
}
extern "win64" fn take_path_turn(_: Object) -> bool {
    with_world(|world| world.allows_path(true))
}
extern "win64" fn may_search(_: Object) -> bool {
    with_world(|world| world.allows_path(false))
}
extern "win64" fn count_path(_: Object) {
    with_world(|world| world.count_path());
}
extern "win64" fn may_look(_: Object) -> bool {
    with_world(|world| world.may_look_around())
}
extern "win64" fn count_look(_: Object) {
    with_world(|world| world.count_look());
}
/// How fast somebody goes into furniture.
const SPEED: f32 = 1.25;
extern "win64" fn usual_speed(_: Object, _: bool, _: bool) -> f32 {
    SPEED
}
/// Stands for `Actor::QMovementControllerNPC`, whose interface takes a way.
extern "win64" fn mover(_: Object) -> *const Object {
    extern "win64" fn interface(this: Object, _: Object) -> Object {
        this
    }
    extern "win64" fn take(_: Object, solution: &Object, request: &Object) {
        assert_ne!(*solution, 0);
        with(|stage| {
            let path = stage.path_number(*request).unwrap();
            stage.act(Deed::TakePath(path));
        });
    }
    extern "win64" fn either(this: Object, what: Object, request: Object) -> Object {
        if request_is(request) {
            // SAFETY: the game passes two pointers here.
            take(this, unsafe { &*(what as *const Object) }, unsafe { &*(request as *const Object) });
            0
        } else {
            interface(this, what)
        }
    }
    fn request_is(address: Object) -> bool {
        address != 0 && address > 0x7f00_0000_0000 && with(|stage| stage.paths.contains(&get(address, 0)))
    }
    thread_local! {
        static MOVER: Object = {
            let (mover, holder) = (room(8), room(8));
            put(mover, 0, table(&[(0x18, either as _)]));
            put(holder, 0, mover);
            holder
        };
    }
    MOVER.with(|&mover| mover as *const Object)
}
/// Stands for `TES::IsCellLoaded`.
extern "win64" fn is_cell_loaded(_: Object, _: Object, _: bool) -> bool {
    with_world(|world| world.things[ME].presence.is_cell_loaded)
}
extern "win64" fn warp(
    _: Object,
    to: &[f32; 3],
    heading: f32,
    _pitch: f32,
    cell: Object,
    world: Object,
    a: bool,
    b: bool,
    c: bool,
) {
    assert!(!a && !b && !c);
    let space = space_of(cell, world);
    with(|stage| stage.act(Deed::Warp { position: Vec3::from(*to), heading, space }));
}

// Areas.

/// `BGSAIWorldLocation::IsInSameSpaceAs`, which asks the others here.
const IS_IN_SAME_SPACE: Object = 0x1_4000_1090;

/// An `IAIWorldLocation`.
pub fn area_object(area: Area) -> Object {
    let object = room(0x10);
    let number = with(|stage| {
        stage.areas.push(area);
        stage.areas.len() - 1
    });
    put(object, 0, AREA_TABLE.with(|&it| it));
    put(object, 8, number);
    object
}

pub fn area_of(object: Object) -> Option<Area> {
    (object != 0).then(|| with(|stage| stage.areas[get::<usize>(object, 8)]))
}

fn ask_area<R>(object: Object, ask: impl FnOnce(&mut Area, &World) -> R) -> R {
    with(|stage| ask(&mut stage.areas[get::<usize>(object, 8)], &stage.world))
}

extern "win64" fn copy_area(area: Object) -> Object {
    area_object(area_of(area).unwrap())
}
extern "win64" fn is_in_area(area: Object, thing: Object) -> bool {
    let key = with(|stage| stage.world.things[stage.number(thing)].key);
    ask_area(area, |area, world| area.contains(key, world))
}
extern "win64" fn area_heading(area: Object) -> f32 {
    ask_area(area, |area, world| area.heading(world))
}
extern "win64" fn area_position(area: Object) -> *const [f32; 4] {
    thread_local! {
        static POSITION: Object = room(0x10);
    }
    let position = ask_area(area, |area, world| area.find_position(world)).unwrap_or(Vec3::MAX);
    POSITION.with(|&place| {
        put(place, 0, position.to_array());
        place as *const [f32; 4]
    })
}
extern "win64" fn area_cell(area: Object) -> Object {
    cell_object(ask_area(area, |area, world| area.cell(world)))
}
extern "win64" fn area_world(area: Object) -> Object {
    world_object(ask_area(area, |area, world| area.world(world)).map(Space::World))
}
extern "win64" fn area_outer_radius(area: Object) -> f32 {
    ask_area(area, |area, world| area.outer_radius(world))
}
extern "win64" fn area_radius(area: Object) -> f32 {
    ask_area(area, |area, world| area.radius(world))
}
extern "win64" fn area_turns(area: Object) -> bool {
    ask_area(area, |area, world| area.turns_at_end(world))
}
extern "win64" fn area_is_round(area: Object) -> bool {
    ask_area(area, |area, _| area.is_round())
}
extern "win64" fn area_reference(area: Object, out: &mut u32) -> *const u32 {
    *out = ask_area(area, |area, world| handle(area.reference().map(|key| world.number(key))));
    out
}
extern "win64" fn is_area_valid(area: Object) -> bool {
    ask_area(area, |area, world| area.is_valid(world))
}
/// The game's own name for an area of this kind.
extern "win64" fn area_name(area: Object) -> Object {
    let function: Object = match area_of(area).unwrap() {
        Area::Around(_) => 0x1_4000_c480,
        Area::Fixed(_) => 0x1_4000_88b0,
        Area::Cell { .. } => 0x1_4000_7c20,
        Area::Trigger(_) => 0x1_4000_b070,
    };
    // SAFETY: the game is there, as it has called this. These functions only give a pointer.
    unsafe {
        let function: *const c_void = std::ptr::with_exposed_provenance(function);
        std::mem::transmute::<*const c_void, unsafe extern "win64" fn() -> Object>(function)()
    }
}
extern "win64" fn save_area(area: Object, buffer: Object) {
    let bytes = ask_area(area, |area, world| super::saving::area_bytes(area, world));
    super::saving::append(buffer, &bytes);
}
extern "win64" fn finish_area(_: Object, _: Object) {}
/// Stands for `BGSAIWorldLocationRefRadius::Allocate`.
extern "win64" fn area_around(thing: &Object, radius: f32) -> Object {
    let around = with(|stage| {
        let thing = &stage.world.things[stage.number(*thing)];
        Around::new(thing.key, thing.presence.kind, radius, &stage.nearness)
    });
    area_object(Area::Around(around))
}
/// Stands for the one of `BGSAIWorldLocationPointRadius` with a heading.
extern "win64" fn area_at(position: &[f32; 3], cell: Object, world: Object, radius: f32, heading: f32) -> Object {
    let space = space_of(cell, world);
    let fixed = with(|stage| Fixed::new(Vec3::from(*position), space, Some(heading), radius, &stage.nearness));
    area_object(Area::Fixed(fixed))
}
extern "win64" fn free_area(_: Object) {}
extern "win64" fn has_shape(_: Object) -> Object {
    0
}
extern "win64" fn linked(extra: Object, _: Object, _: bool) -> Object {
    with(|stage| {
        let number = stage.things.iter().position(|&thing| get::<Object>(thing, 0x100) == extra).unwrap();
        let linked = stage.world.linked(stage.world.things[number].key, None);
        linked.map_or(0, |linked| stage.things[stage.world.number(linked)])
    })
}
extern "win64" fn patrol(extra: Object) -> *const f32 {
    with(|stage| {
        let number = stage.things.iter().position(|&thing| get::<Object>(thing, 0x100) == extra).unwrap();
        match stage.world.things[number].pause {
            Some(pause) => Box::leak(Box::new(pause)),
            None => null(),
        }
    })
}

// Things.

extern "win64" fn world_of(thing: Object) -> Object {
    with(|stage| world_object(stage.world.things[stage.number(thing)].presence.space))
}
/// Stands for `TESWorldSpace::GetParentWorld`. The second world has the land of the first one.
extern "win64" fn parent_world(world: Object, _: u32) -> Object {
    if world == worldspace(1) { worldspace(0) } else { 0 }
}
extern "win64" fn handle_of(thing: Object, out: &mut u32) -> *const u32 {
    *out = with(|stage| handle(Some(stage.number(thing))));
    out
}
extern "win64" fn user(thing: Object, out: &mut u32, place: u32, ignores_reserved: bool) -> *const u32 {
    *out = with(|stage| handle(stage.world.is_user(stage.number(thing), place, !ignores_reserved)));
    out
}
/// Stands for `SetMarkerReserved`.
extern "win64" fn reserve(thing: Object, place: u32, who: Object, is_reserved: bool, overwrites: bool) -> bool {
    assert!(!overwrites);
    if who == 0 {
        // Nobody can free a place that somebody else has reserved.
        assert!(!is_reserved);
        return false;
    }
    if place == u32::MAX {
        // There is no such place.
        return true;
    }
    with(|stage| stage.world.reserve_for_me(stage.number(thing), place, is_reserved))
}
extern "win64" fn first_free(thing: Object, _: Object, ignores_reserved: bool) -> u32 {
    with(|stage| stage.world.first_free(stage.number(thing), !ignores_reserved)).unwrap_or(u32::MAX)
}
extern "win64" fn reserve_free(thing: Object, _: Object, ignores_reserved: bool) -> u32 {
    assert!(!ignores_reserved);
    with(|stage| stage.world.reserve_first_free(stage.number(thing))).unwrap_or(u32::MAX)
}
extern "win64" fn is_perch(thing: Object) -> bool {
    with(|stage| stage.world.things[stage.number(thing)].is_perch)
}
extern "win64" fn may_use(thing: Object, _: Object, by_faction: bool, needs_owner: bool) -> bool {
    assert!(by_faction);
    with(|stage| stage.world.things[stage.number(thing)].may_use[usize::from(needs_owner)])
}
extern "win64" fn lock(thing: Object) -> *const [u8; 0x18] {
    static LOCKS: [[u8; 0x18]; 2] = [[0; 0x18], {
        let mut lock = [0; 0x18];
        lock[0x10] = 1;
        lock
    }];
    with(|stage| {
        let number = stage.number(thing);
        if number.is_multiple_of(3) && !stage.world.things[number].is_locked {
            return null();
        }
        &LOCKS[usize::from(stage.world.things[number].is_locked)]
    })
}
extern "win64" fn completes_group(_: Object, _: Object, thing: Object) -> bool {
    with(|stage| stage.world.things[stage.number(thing)].completes_group)
}
extern "win64" fn is_child_allowed(_: Object, thing: Object) -> bool {
    with(|stage| !stage.world.things[stage.number(thing)].is_nothing_for_children)
}
extern "win64" fn is_child(_: Object) -> bool {
    with_world(|world| world.is_child)
}
extern "win64" fn is_ignored_by_sandbox(thing: Object) -> bool {
    with(|stage| stage.world.things[stage.number(thing)].is_ignored_by_sandbox)
}
extern "win64" fn can_interact(_: Object, thing: Object) -> bool {
    with(|stage| stage.world.things[stage.number(thing)].can_interact)
}
extern "win64" fn settle(_: Object, _: bool) {}
extern "win64" fn has_animations(
    _race: Object,
    _sex: u32,
    is_first_person: bool,
    _role: u32,
    _action: u32,
    _who: Object,
    thing: Object,
    _filter: Object,
    _out: Object,
) -> bool {
    assert!(!is_first_person);
    with(|stage| stage.world.things[stage.number(thing)].has_animations)
}
/// Stands for `InteractionUtils::GetAllAvailableEntryPoints`.
extern "win64" fn ways_in(
    _who: Object,
    _race: Object,
    _sex: u32,
    _for_player: bool,
    minds_player: bool,
    thing: Object,
    out: Object,
) -> bool {
    const PLACE: usize = 0x28;
    const ENTRY: usize = 0x30;
    assert!(minds_player);
    // The game frees this itself.
    let memory = |size: usize| {
        // SAFETY: a new block.
        unsafe { libc_calloc(size.max(1)) }
    };
    with(|stage| {
        let places = &stage.world.things[stage.number(thing)].ways;
        if places.is_empty() {
            return false;
        }
        let list = memory(PLACE * places.len());
        for (number, place) in places.iter().enumerate() {
            let entries = memory(ENTRY * place.entries.len());
            for (number, entry) in place.entries.iter().enumerate() {
                let entry_object = entries + ENTRY * number;
                put(entry_object, 0, entry.position.to_array());
                put(entry_object, 0x10, entry.idle.idle.id.0 as usize);
                put(entry_object, 0x18, entry.idle.graph);
                put(entry_object, 0x20, entry.heading);
                put(entry_object, 0x24, [entry.steps.left, entry.steps.right].map(|time| time.unwrap_or(f32::MAX)));
            }
            let object = list + PLACE * number;
            put(object, 0, place.marker as u32);
            put(object, 0x10, entries);
            put(object, 0x18, place.entries.len() as u32);
            put(object, 0x20, place.entries.len() as u32);
        }
        put(out, 8, list);
        put(out, 0x10, places.len() as u32);
        put(out, 0x18, places.len() as u32);
        true
    })
}

/// Stands for `GetAllAvailableExitPoints`.
extern "win64" fn ways_out(
    _who: Object,
    _race: Object,
    _sex: u32,
    _for_player: bool,
    minds_player: bool,
    thing: Object,
    out: Object,
) -> bool {
    const PLACE: usize = 0x28;
    assert!(!minds_player);
    with(|stage| {
        let places = &stage.world.things[stage.number(thing)].exits;
        if places.is_empty() {
            return false;
        }
        // SAFETY: a new block.
        let list = unsafe { libc_calloc(PLACE * places.len()) };
        for (number, &place) in places.iter().enumerate() {
            put(list, PLACE * number, place);
        }
        put(out, 8, list);
        put(out, 0x10, places.len() as u32);
        put(out, 0x18, places.len() as u32);
        true
    })
}
extern "win64" fn model(thing: Object) -> usize {
    with(|stage| stage.world.things[stage.number(thing)].has_model.into())
}
extern "win64" fn own_model(_: Object) -> usize {
    with_world(|world| world.is_drawn.into())
}
extern "win64" fn fights(_: Object) -> bool {
    with_world(|world| world.fights)
}
extern "win64" fn is_for_fights(thing: Object) -> bool {
    with(|stage| stage.world.things[stage.number(thing)].is_for_fights)
}
extern "win64" fn use_free(thing: Object, _: Object, ignores_reserved: bool) -> u32 {
    assert!(ignores_reserved);
    with(|stage| stage.world.use_first_free(stage.number(thing))).unwrap_or(u32::MAX)
}
extern "win64" fn use_at_once(_: Object, thing: Object, place: u32) -> bool {
    with(|stage| {
        let furniture = stage.key(Some(stage.number(thing))).unwrap();
        stage.act(Deed::UseAtOnce { furniture, place });
    });
    true
}
/// Stands for `AIProcess::SetSitSleepState`.
extern "win64" fn rest_from_now(_: Object, _: Object, posture: u32) {
    let posture = match posture {
        3 => Posture::Sitting,
        7 => Posture::Sleeping,
        other => stop(format_args!("nobody begins in posture {other}")),
    };
    with(|stage| stage.act(Deed::Pose(posture)));
}

/// Stands for `Pathing::MakePathingLocation`. People who begin get one for where they are, which nothing looks at.
extern "win64" fn no_ground(_: Object, out: Object, _: Object, _: Object) -> Object {
    const CONSTRUCT: Object = 0x1_4248_8da0;
    // SAFETY: the signature of the constructor, with the room that the game has for it.
    unsafe { std::mem::transmute::<Object, extern "win64" fn(Object) -> Object>(CONSTRUCT)(out) }
}

/// Memory as the game's own allocator gives it here.
///
/// # Safety
///
/// None: it is a new block.
unsafe fn libc_calloc(size: usize) -> Object {
    const ALLOCATE: Object = 0x1_41b1_3f70;
    // SAFETY: the signature of `ScrapHeap::Allocate`.
    unsafe { std::mem::transmute::<Object, extern "win64" fn(Object, usize, usize) -> Object>(ALLOCATE)(0, size, 8) }
}

/// Stands for both functions that go through all loaded things of a kind around a position.
fn near(position: &[f32; 3], radius: f32, kind: Kind, call: Visit, data: Object) {
    let things: Vec<Object> = with(|stage| {
        let keys = stage.world.objects_near(Vec3::from(*position), radius, kind);
        keys.into_iter().map(|key| stage.things[stage.world.number(key)]).collect()
    });
    for thing in things {
        call(thing, data);
    }
}
type Visit = extern "win64" fn(Object, Object) -> bool;
extern "win64" fn markers_near(_: Object, position: &[f32; 3], radius: f32, call: Visit, data: Object) {
    near(position, radius, Kind::IdleMarker, call, data);
}
extern "win64" fn furniture_near(_: Object, position: &[f32; 3], radius: f32, call: Visit, data: Object) {
    near(position, radius, Kind::Furniture, call, data);
}
extern "win64" fn has_idle(_: Object, _: Object, thing: Object) -> bool {
    with(|stage| !stage.world.things[stage.number(thing)].idles.is_empty())
}
/// Stands for `BGSIdleCollection::GetIdlesForActor`.
extern "win64" fn possible_idles(_: Object, _: Object, thing: Object, out: Object) -> u32 {
    with(|stage| {
        let idles = &stage.world.things[stage.number(thing)].idles;
        let list: Object = get(out, 8);
        for (number, idle) in idles.iter().enumerate() {
            put(list, number * 8, idle.id.0 as usize);
        }
        put(out, 0x18, idles.len() as u32);
        idles.len() as u32
    })
}
extern "win64" fn has_label(labels: Object, label: Object, _: Object) -> bool {
    with(|stage| {
        let thing = stage.number(labels - LABELS);
        if label == power_armor_label() {
            return stage.world.things[thing].is_power_armor;
        }
        stage.world.things[thing].label.is_some_and(|it| it.id.0 == get::<u32>(label, 0x14))
    })
}
/// Where a thing has the part that knows its labels.
pub const LABELS: usize = 0x50;
extern "win64" fn is_object(form: Object) -> bool {
    !matches!(get::<u8>(form, 0x1a), 4 | 0x5e)
}

// The person.

extern "win64" fn race(_: Object) -> usize {
    0x1000
}
extern "win64" fn sex(_: Object) -> u32 {
    0
}
extern "win64" fn heading(_: Object) -> f32 {
    with_world(|world| world.things[ME].presence.angle.z)
}
extern "win64" fn posture(state: Object) -> u32 {
    with(|stage| {
        let number = stage.number(state - 0x128);
        if number == ME {
            stage.world.posture as u32
        } else if stage.world.things[number].rests {
            if number.is_multiple_of(2) { 3 } else { 7 }
        } else {
            number as u32 % 3
        }
    })
}
extern "win64" fn set_posture(_: Object, posture: u32) {
    assert_eq!(posture, 0);
    with(|stage| stage.act(Deed::Pose(Posture::Up)));
}
extern "win64" fn is_resting(_: Object, counts_mount: bool) -> bool {
    assert!(!counts_mount);
    with_world(|world| world.is_resting())
}
extern "win64" fn float_height(_: Object) -> f32 {
    with_world(|world| world.float_height)
}
extern "win64" fn can_fly(_: Object) -> bool {
    with_world(|world| world.can_fly)
}
extern "win64" fn always_flies(_: Object) -> bool {
    with_world(|world| world.always_flies)
}
extern "win64" fn fly(_: Object, how: u32) -> bool {
    with(|stage| stage.act(Deed::Fly(Flight::from_number(how as u8))));
    true
}
extern "win64" fn is_talking(_: Object) -> bool {
    with_world(|world| world.is_talking)
}
extern "win64" fn wants_to_greet(_: Object) -> bool {
    with_world(|world| world.wants_to_greet)
}
extern "win64" fn is_time_skipped(_: Object) -> bool {
    with_world(|world| world.is_time_skipped)
}
extern "win64" fn closeness(_: Object) -> i32 {
    with_world(|world| world.closeness as i32)
}
extern "win64" fn location(thing: Object) -> Object {
    thing + 0xd0
}
extern "win64" fn wears_power_armor(_: Object) -> bool {
    with_world(|world| world.wears_power_armor)
}
extern "win64" fn enter_power_armor(_: Object, armor: Object, at_once: bool) {
    assert!(!at_once);
    with(|stage| {
        let armor = stage.world.things[stage.number(armor)].key;
        stage.act(Deed::EnterPowerArmor(armor));
    });
}
thread_local! {
    /// The label of power armor.
    static POWER_ARMOR: Object = room(0x40);
}
extern "win64" fn power_armor_label() -> Object {
    POWER_ARMOR.with(|&label| label)
}
/// Stands for what takes people from the list of those who fill a scene. Nobody is ever added to it.
extern "win64" fn fill_scene_no_more(_: Object, _: Object) {}
extern "win64" fn give_up_path(_: Object) {
    with(|stage| stage.act(Deed::GiveUpPath));
}
extern "win64" fn get_up(_: Object) {
    with(|stage| stage.act(Deed::GetUp));
}
extern "win64" fn stand_at_once(_: Object, a: bool, b: bool, c: bool) {
    assert!(a && b && c);
    with(|stage| stage.act(Deed::StandAtOnce));
}
extern "win64" fn look_ahead(_: Object) {
    with(|stage| stage.act(Deed::LookAhead));
}
extern "win64" fn base_energy(_: Object) -> u32 {
    ENERGY.into()
}
/// How active the person is, if the package does not say it.
pub const ENERGY: u8 = 50;

// What the person thinks.

extern "win64" fn finish_action(_: Object, is_finished: bool) {
    assert!(is_finished);
    with(|stage| stage.act(Deed::FinishAction));
}
extern "win64" fn close_eyes(_: Object, _: Object) {
    with(|stage| stage.act(Deed::CloseEyes));
}
extern "win64" fn set_target(_: Object, _: Object, target: &u32) {
    with(|stage| {
        let target = stage.key(by_handle(*target));
        stage.act(Deed::Target(target));
    });
}
extern "win64" fn set_idle_target(_: Object, target: &u32) {
    with(|stage| {
        let target = stage.key(by_handle(*target));
        stage.act(Deed::AimIdle(target));
    });
}
extern "win64" fn stop_idle(_: Object, _: Object, a: bool, b: bool) -> bool {
    assert!(!a && b);
    with(|stage| stage.act(Deed::StopIdle));
    true
}
extern "win64" fn current_idle(_: Object) -> usize {
    with_world(|world| world.idle.map_or(0, |idle| idle.id.0 as usize))
}
extern "win64" fn wants_idle(_: Object) -> bool {
    with_world(|world| world.wants_idle)
}
extern "win64" fn play(_: Object, _: Object, action: u32, idle: Object, _: bool, _: Object) -> bool {
    assert_eq!(action, 0x35);
    with_world(|world| Resident::play(world, FormId(idle as u32).link()))
}
extern "win64" fn has_area(_: Object) -> usize {
    with_world(|world| world.has_area.into())
}
extern "win64" fn stay_in(_: Object, area: Object) {
    let area = area_of(area);
    with(|stage| stage.act(area.map_or(Deed::LeaveArea, Deed::StayIn)));
}
extern "win64" fn begin_anew(_: Object) {
    with(|stage| stage.act(Deed::BeginAnew));
}
extern "win64" fn wait_to_think(_: Object, seconds: f32) {
    with(|stage| stage.act(Deed::WaitToThink(seconds)));
}
/// Stands for `AIProcess::SetActorsAnimation`. Somebody who hurries gets a mode that `choose_speed` made.
extern "win64" fn animate(_: Object, _: Object, mode: u32, as_package_wants: bool) {
    const WALK: u32 = 0x41;
    with(|stage| match (mode, as_package_wants) {
        (WALK, true) => stage.world.log(Event::TakeSpeed),
        (WALK, false) => stage.act(Deed::Walk),
        (HURRY, true) => {}
        other => stop(format_args!("nobody moves like {other:?}")),
    });
}
const HURRY: u32 = 0x7777;
extern "win64" fn choose_speed(
    _: Object,
    _: Object,
    distance_squared: f32,
    near: f32,
    far: f32,
    a: bool,
    b: bool,
) -> u32 {
    assert!(!a && !b && far == near * 4.0);
    with(|stage| stage.act(Deed::Approach { distance_squared, radius: near.sqrt() }));
    HURRY
}
extern "win64" fn current_furniture(_: Object, out: &mut u32) -> *const u32 {
    *out = with_world(|world| handle(world.furniture));
    out
}
extern "win64" fn occupied_furniture(_: Object, out: &mut u32) -> *const u32 {
    *out = with_world(|world| handle(world.occupied));
    out
}
extern "win64" fn clear_furniture(_: Object, _: Object, state: u32) {
    assert_eq!(state, 9);
    with(|stage| stage.act(Deed::ForgetFurniture));
}
thread_local! {
    /// What the person is told about a way into furniture, piece by piece.
    static WAY_IN: RefCell<Option<(u32, Entry<Animation>)>> = const { RefCell::new(None) };
}
extern "win64" fn set_furniture(_: Object, _: Object, furniture: &u32) {
    with(|stage| {
        let furniture = stage.key(by_handle(*furniture)).unwrap();
        stage.act(Deed::ChooseFurniture(furniture));
    });
}
extern "win64" fn furniture_place(_: Object) -> u32 {
    with_world(|world| world.place).unwrap_or(u32::MAX)
}
extern "win64" fn choose_place(_: Object, _: Object, _: bool) -> bool {
    with_world(|world| world.choose_place())
}
extern "win64" fn way_in_position(_: Object) -> *const [f32; 4] {
    let position = with_world(|world| world.way_in.0);
    Box::leak(Box::new(position.extend(0.0).to_array()))
}
extern "win64" fn way_in_heading(_: Object) -> f32 {
    with_world(|world| world.way_in.1)
}
extern "win64" fn set_place(_: Object, place: u32) {
    // The game has chosen the furniture right before. Both are one deed here.
    let chosen = with_world(|world| world.events.pop());
    assert!(matches!(chosen, Some(Event::Deed(Deed::ChooseFurniture(_)))), "{chosen:?}");
    let idle = Animation { idle: Link::new(FormId(0)), graph: 0 };
    let entry = Entry { idle, position: Vec3::ZERO, heading: 0.0, steps: Steps::default() };
    WAY_IN.set(Some((place, entry)));
}
fn change_way_in(change: impl FnOnce(&mut Entry<Animation>)) {
    WAY_IN.with_borrow_mut(|way_in| change(&mut way_in.as_mut().unwrap().1));
}
extern "win64" fn set_furniture_idle(_: Object, idle: usize) {
    change_way_in(|entry| entry.idle.idle = Link::new(FormId(idle as u32)));
}
extern "win64" fn set_entry_position(_: Object, position: &[f32; 3]) {
    change_way_in(|entry| entry.position = Vec3::from(*position));
}
extern "win64" fn set_entry_heading(_: Object, heading: f32) {
    change_way_in(|entry| entry.heading = heading);
}
extern "win64" fn set_graph(_: Object, graph: &u64) {
    change_way_in(|entry| entry.idle.graph = *graph);
}
fn choose_way_in(steps: Steps) {
    let (place, entry) = WAY_IN.take().unwrap();
    with(|stage| {
        let furniture = stage.key(stage.world.furniture).unwrap();
        stage.act(Deed::ChooseWayIn { furniture, place, entry: Entry { steps, ..entry } });
    });
}
extern "win64" fn set_no_steps(_: Object, steps: f32) {
    assert_eq!(steps, -1.0);
    choose_way_in(Steps::default());
}
extern "win64" fn set_steps(_: Object, left: f32, right: f32) {
    let [left, right] = [left, right].map(|time| (time != f32::MAX).then_some(time));
    choose_way_in(Steps { left, right });
}
extern "win64" fn load_graph(_: Object, _: Object, furniture: Object, _: bool) {
    with(|stage| assert_eq!(Some(stage.number(furniture)), stage.world.furniture));
}
extern "win64" fn remember(_: Object, position: &[f32; 3]) {
    let position = Vec3::from(*position);
    with(|stage| stage.act(Deed::Remember(position)));
}
extern "win64" fn change_archetype(_: Object, label: Object) -> bool {
    with(|stage| stage.act(Deed::ChangeArchetype(Link::new(FormId(label as u32)))));
    true
}
extern "win64" fn change_flavor(_: Object, label: Object) -> bool {
    with(|stage| stage.act(Deed::ChangeFlavor(Link::new(FormId(label as u32)))));
    true
}

// Eating.

pub fn food(form: Object) -> Option<Link<Any>> {
    (form != 0).then(|| Link::new(FormId(get(form, 0x14))))
}
extern "win64" fn is_eating(_: Object) -> bool {
    with_world(|world| world.is_eating)
}
extern "win64" fn set_eating(_: Object, is_eating: bool) {
    with(|stage| stage.act(Deed::SetEating(is_eating)));
}
extern "win64" fn running_package(_: Object) -> usize {
    1
}
extern "win64" fn set_item(process: Object, item: Object) {
    put(process, 0xa8, item);
}
extern "win64" fn play_about(process: Object, _: Object, action: u32, item: Object, _: Object) -> bool {
    assert_eq!(action, 0x35);
    assert_eq!(get::<Object>(process, 0xa8), item);
    with_world(|world| world.play_eating(food(item).unwrap()))
}
extern "win64" fn instance(instance: &mut [Object; 2], form: Object, _: Object) -> Object {
    *instance = [form, 0];
    (&raw const *instance).expose_provenance()
}
extern "win64" fn equip(_: Object, _: Object, item: &[Object; 2], _: u32, _: u32) -> bool {
    with(|stage| stage.equipped = food(item[0]).map(|food| food.id.0));
    true
}
extern "win64" fn eat(_: Object, item: Object, _: u32) {
    with(|stage| {
        let eaten = food(item);
        assert_eq!(stage.equipped.take(), eaten.map(|food| food.id.0));
        // Without an item nothing is eaten.
        if let Some(food) = eaten {
            stage.act(Deed::Eat(food));
        }
    });
}
thread_local! {
    /// The game's default objects, of which one is food.
    static DEFAULTS: Object = room(0x1000);
}
pub fn set_usual_food(form: Object) {
    DEFAULTS.with(|&defaults| put(defaults, 0x98, form));
}
extern "win64" fn defaults() -> Object {
    DEFAULTS.with(|&defaults| defaults)
}

// What other procedures do.

/// The places of the fields of `BGSProcedureActivateExecState`.
pub mod usage {
    pub const TARGET: usize = 0x30;
    pub const PATH: usize = 0x48;
}

/// Stands for `BGSProcedureActivateExecState::Init`.
extern "win64" fn begin_use(usage: Object, target: Object, count: u32, object: Object, area: Object, is_exact: bool) {
    assert_eq!(count, 1);
    put(usage, usage::TARGET, target);
    let area = area_of(area).unwrap();
    let target = target_of(target);
    with(|stage| {
        let reference = target.reference(&stage.world).map(|key| stage.world.number(key)).unwrap();
        assert_eq!(object, stage.bases[reference]);
        stage.orders.insert(usage, UseOrder { target, area, is_exact, path: None });
    });
}
/// Stands for `BGSProcedureActivateExecState::SetPathRequest`.
extern "win64" fn set_path_of_use(usage: Object, path: &Object) {
    if *path != 0 {
        keep(*path);
    }
    put(usage, usage::PATH, *path);
    with(|stage| {
        let path = stage.path_number(*path);
        let event = match stage.orders.remove(&usage) {
            Some(order) => Event::BeginUse(UseOrder { path, ..order }),
            None => Event::FollowInUse(path.unwrap()),
        };
        stage.world.log(event);
    });
}
/// Stands for `BGSProcedureActivateExecState::Process`.
extern "win64" fn use_object(usage: Object, _: Object) {
    with(|stage| {
        let before = stage.path_number(get(usage, usage::PATH));
        let mut path = before;
        stage.world.use_object(&mut path);
        if path != before {
            let request = stage.request(path);
            put(usage, usage::PATH, request);
        }
    });
}
extern "win64" fn begin_stroll(stroll: Object, area: Object, only_preferred: bool, least_distance: f32) {
    let _ = stroll;
    let area = area_of(area).unwrap();
    with_world(|world| world.log(Event::BeginStroll(Stroll { area, only_preferred, least_distance })));
}
extern "win64" fn stroll(_: Object, context: Object, rides: bool) {
    assert!(!rides);
    let outcome = with_world(World::stroll);
    put(context, 0x10, [outcome != Outcome::Continues, outcome == Outcome::Succeeded]);
}
extern "win64" fn end_pause(_: Object, seconds: f32) {
    assert_eq!(seconds, 0.0);
    with_world(|world| world.log(Event::EndPause));
}

extern "win64" fn hour(_: Object) -> f32 {
    with_world(|world| world.hour)
}
extern "win64" fn day(_: Object) -> u32 {
    with_world(|world| world.day)
}

/// The targets that the game has: inputs of the package, which begin with this table.
pub fn target_of(target: Object) -> Target {
    if target == 0 {
        return Target::Chosen(None);
    }
    if INPUT_TABLE.with(|&table| get::<Object>(target, 0) == table) {
        return Target::Input(0);
    }
    // One of the sandbox, which has a target of a package.
    let target: Object = get(target, 0x18);
    Target::Chosen(with(|stage| stage.key(by_handle(get(target, 8)))))
}

thread_local! {
    static INPUT_TABLE: Object = table(&[
        (0x20, input_reference as _), (0x28, input_object as _), (0x38, is_input as _), (0x40, has_more as _),
        (0x48, next_target as _),
    ]);
}
/// An input that is a target.
pub fn target_input() -> Object {
    let input = room(0x20);
    put(input, 0, INPUT_TABLE.with(|&it| it));
    input
}
extern "win64" fn input_reference(_: Object, out: &mut u32, _: Object) -> *const u32 {
    *out = with_world(|world| handle(world.targets.front().copied()));
    out
}
extern "win64" fn input_object(_: Object, _: Object) -> Object {
    with(|stage| stage.bases[*stage.world.targets.front().unwrap()])
}
extern "win64" fn is_input(_: Object, _: Object, thing: Object) -> bool {
    with(|stage| stage.world.targets.front() == Some(&stage.number(thing)))
}
extern "win64" fn has_more(_: Object) -> bool {
    with_world(|world| world.targets.len() > 1)
}
extern "win64" fn next_target(_: Object) {
    with_world(|world| assert!(world.next_target(0)));
}

/// What the game did since the last time.
///
/// It only clears a bit if somebody stops to face others, and calls nothing. So that comes first here, as in
/// [`comparable`].
pub fn take_events() -> Vec<Event> {
    const FACES_OTHERS: u32 = 1 << 22;
    let mut events = with_world(|world| std::mem::take(&mut world.events));
    if get::<u32>(thing(ME), 0x2d0) & FACES_OTHERS == 0 {
        events.insert(0, Event::Deed(Deed::StopFacing));
        put(thing(ME), 0x2d0, FACES_OTHERS);
    }
    events
}

/// What we did since the last time, in the order of [`take_events`].
pub fn comparable(world: &mut World) -> Vec<Event> {
    let mut events = std::mem::take(&mut world.events);
    // The game begins a new list of answers for that, which shows when it searches the next time.
    events.retain(|event| *event != Event::Deed(Deed::ForgetSearches));
    if let Some(place) = events.iter().position(|event| *event == Event::Deed(Deed::StopFacing)) {
        events[..=place].rotate_right(1);
    }
    events
}

/// The number of the request, if there is one.
pub fn path_number(request: Object) -> Option<u32> {
    with(|stage| stage.path_number(request))
}

/// The request with this number, for somebody who holds on to it.
pub fn held_request(path: Option<u32>) -> Object {
    let request = with(|stage| stage.request(path));
    if request != 0 {
        keep(request);
    }
    request
}

/// What a thing is one of.
pub fn base(number: usize) -> Object {
    with(|stage| stage.bases[number])
}

/// Lets a thing be one of something else.
pub fn set_base(number: usize, base: Object) {
    put(thing(number), 0xe0, base);
}

pub fn process() -> Object {
    with(|stage| stage.process)
}

/// What a person has in their record, if anything.
pub fn set_container(container: Object) {
    DEFAULTS.with(|&defaults| put(defaults, CONTAINER, container));
}
pub fn set_best_food(food: Object) {
    DEFAULTS.with(|&defaults| put(defaults, BEST_FOOD, food));
}
/// Where these two are, behind all that the game looks for there.
const CONTAINER: usize = 0xff0;
const BEST_FOOD: usize = 0xff8;
extern "win64" fn container(_: Object) -> Object {
    DEFAULTS.with(|&defaults| get(defaults, CONTAINER))
}
extern "win64" fn best_food(_: Object) -> Object {
    DEFAULTS.with(|&defaults| get(defaults, BEST_FOOD))
}
extern "win64" fn scratch_item() -> Object {
    DEFAULTS.with(|&defaults| defaults + 0xf00)
}

/// A form of the game, as far as it matters for what one can do with it.
pub fn form(kind: u8, id: u32, is_food: bool) -> Object {
    extern "win64" fn yes(_: Object) -> bool {
        true
    }
    extern "win64" fn no(_: Object) -> bool {
        false
    }
    let form = room(0x220);
    let is_food = if is_food { yes as *const c_void } else { no as _ };
    put(form, 0, table(&[(0x170, is_object as _), (0x388, is_food)]));
    put(form, 0x14, id);
    put(form, 0x1a, kind);
    form
}

/// A request for an ordinary way.
pub fn some_request() -> Object {
    new_request(PathKind::Ordinary)
}

pub fn thing(number: usize) -> Object {
    with(|stage| stage.things[number])
}

/// The functions of the game that ask the world, and those here that answer instead.
const REPLACED: &[(Object, *const c_void)] = &[
    (0x1_4002_a010, fill_scene_no_more as _),
    (0x1_4000_7ff0, area_at as _),
    (0x1_4000_be80, area_around as _),
    (0x1_4006_b2a0, defaults as _),
    (0x1_4008_dc80, linked as _),
    (0x1_4009_3a10, has_shape as _),
    (0x1_4009_3b50, patrol as _),
    (0x1_400f_73a0, is_cell_loaded as _),
    (0x1_4014_08a0, has_idle as _),
    (0x1_4014_0990, possible_idles as _),
    (0x1_4019_9140, has_animations as _),
    (0x1_4019_b1c0, ways_in as _),
    (0x1_4019_b2d0, ways_out as _),
    (0x1_401e_29d0, power_armor_label as _),
    (0x1_402f_7b50, instance as _),
    (0x1_401a_5f80, scratch_item as _),
    (0x1_4031_5370, is_for_fights as _),
    (0x1_4031_60d0, completes_group as _),
    (0x1_4032_8bd0, can_interact as _),
    (0x1_4037_a8e0, markers_near as _),
    (0x1_4037_a940, furniture_near as _),
    (0x1_403f_4c10, settle as _),
    (0x1_4040_11f0, container as _),
    (0x1_4040_f290, world_of as _),
    (0x1_4041_1410, handle_of as _),
    (0x1_4047_bd90, user as _),
    (0x1_4047_c180, reserve as _),
    (0x1_4047_c410, first_free as _),
    (0x1_4047_c640, use_free as _),
    (0x1_4047_c6e0, reserve_free as _),
    (0x1_4047_c9d0, is_perch as _),
    (0x1_4047_f770, may_use as _),
    (0x1_4047_fee0, lock as _),
    (0x1_4049_35a0, parent_world as _),
    (0x1_406a_2db0, may_search as _),
    (0x1_406a_2df0, count_path as _),
    (0x1_406a_2e00, take_path_turn as _),
    (0x1_406a_2e20, may_look as _),
    (0x1_406a_2e40, count_look as _),
    (0x1_406a_d9d0, free_area as _),
    (0x1_406c_3d20, begin_use as _),
    (0x1_406c_3f40, use_object as _),
    (0x1_406c_3fe0, set_path_of_use as _),
    (0x1_4071_50c0, end_pause as _),
    (0x1_4071_50f0, stroll as _),
    (0x1_4071_5210, begin_stroll as _),
    (0x1_4076_8690, no_ground as _),
    (0x1_4076_87a0, no_ground as _),
    (0x1_4076_c840, cell_of_path as _),
    (0x1_4076_c860, world_of_path as _),
    (0x1_409c_c980, wears_power_armor as _),
    (0x1_409c_cfd0, enter_power_armor as _),
    (0x1_40ca_5d20, change_archetype as _),
    (0x1_40ca_5ed0, change_flavor as _),
    (0x1_40d1_dae0, hour as _),
    (0x1_40d1_dbd0, day as _),
    (0x1_40d7_04e0, location as _),
    (0x1_40d7_1a40, always_flies as _),
    (0x1_40d7_1c70, can_fly as _),
    (0x1_40d7_4630, sex as _),
    (0x1_40d7_7c50, warp as _),
    (0x1_40d7_9b00, is_resting as _),
    (0x1_40d7_a580, base_energy as _),
    (0x1_40d8_1060, give_up_path as _),
    (0x1_40d8_6820, float_height as _),
    (0x1_40d8_72f0, usual_speed as _),
    (0x1_40d8_e180, best_food as _),
    (0x1_40d8_9690, handle_of as _),
    (0x1_40da_7680, is_child_allowed as _),
    (0x1_40da_dbf0, mover as _),
    (0x1_40da_e310, go as _),
    (0x1_40da_e8e0, current_path as _),
    (0x1_40da_ea10, turn as _),
    (0x1_40da_eec0, clear_path as _),
    (0x1_40da_f050, build_request as _),
    (0x1_40da_f7c0, has_arrived as _),
    (0x1_40da_f7e0, waits as _),
    (0x1_40da_f800, is_walking as _),
    (0x1_40da_f860, has_failed as _),
    (0x1_40da_fed0, look_ahead as _),
    (0x1_40db_03e0, destination as _),
    (0x1_40db_8230, fly as _),
    (0x1_40db_8920, closeness as _),
    (0x1_40e0_eaa0, stand_at_once as _),
    (0x1_40e1_2040, eat as _),
    (0x1_40e1_bcd0, equip as _),
    (0x1_40e2_a1f0, finish_action as _),
    (0x1_40e2_a2a0, set_target as _),
    (0x1_40e2_a2e0, set_idle_target as _),
    (0x1_40e2_a510, set_item as _),
    (0x1_40e2_a710, running_package as _),
    (0x1_40e3_52d0, play_about as _),
    (0x1_40e3_5510, play as _),
    (0x1_40e3_58c0, stop_idle as _),
    (0x1_40e3_5d80, wants_idle as _),
    (0x1_40e3_6080, remember as _),
    (0x1_40e3_7850, has_area as _),
    (0x1_40e3_7870, stay_in as _),
    (0x1_40e3_9170, load_graph as _),
    (0x1_40e3_9fd0, begin_anew as _),
    (0x1_40e3_b300, wants_to_greet as _),
    (0x1_40e3_bae0, choose_speed as _),
    (0x1_40e3_bc40, animate as _),
    (0x1_40e3_bf70, wait_to_think as _),
    (0x1_40e4_6030, current_idle as _),
    (0x1_40e6_fbc0, clear_furniture as _),
    (0x1_40e7_3b90, set_eating as _),
    (0x1_40e7_3bb0, is_eating as _),
    (0x1_40e7_52f0, set_furniture_idle as _),
    (0x1_40e7_49c0, rest_from_now as _),
    (0x1_40e7_5310, furniture_place as _),
    (0x1_40e7_5350, set_place as _),
    (0x1_40e7_5370, current_furniture as _),
    (0x1_40e7_53a0, occupied_furniture as _),
    (0x1_40e7_5620, way_in_position as _),
    (0x1_40e7_5640, set_entry_position as _),
    (0x1_40e7_5670, way_in_heading as _),
    (0x1_40e7_5690, set_entry_heading as _),
    (0x1_40e7_56e0, set_no_steps as _),
    (0x1_40e7_5730, set_graph as _),
    (0x1_40e7_5750, furniture_place as _),
    (0x1_40e7_5800, set_steps as _),
    (0x1_40e7_5840, choose_place as _),
    (0x1_40e7_7e90, set_furniture as _),
    (0x1_40e7_8c30, close_eyes as _),
    (0x1_40e9_9520, is_time_skipped as _),
    (0x1_424a_4760, next_answer as _),
    (0x1_424a_4ab0, search as _),
];

/// The game, with functions of its own in place of those that ask the world.
pub fn made_up_world() -> MutexGuard<'static, Game> {
    /// Tells the game's classes of what packages consist of. The game does it when it starts.
    const REGISTER_CLASSES: Object = 0x1_406b_2eb0;
    static ONCE: Once = Once::new();

    let mut game = game();
    ONCE.call_once(|| {
        for &(address, function) in REPLACED {
            // SAFETY: the functions here have the signatures of those that they replace.
            unsafe { game.replace(address, function) };
        }
        // SAFETY: a function without arguments.
        unsafe { game.function::<unsafe extern "win64" fn()>(REGISTER_CLASSES)() };
    });
    game
}
