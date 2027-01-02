//! To use an object.

use std::{cell::RefCell, collections::BTreeMap, ffi::c_void};

use f4_ai::packages::tree::live::Posture;
use f4_ai::{
    life::Flight,
    packages::{
        inputs::Value,
        places::{Area, Around, Fixed, Kind, Nearness, Presence, Space, Surroundings},
        rules::objects::ObjectKind,
        targets::found::Access,
        tree::{
            Outcome,
            use_object::activation::{
                self, Activation, Awaited, AwaitedEvent, Deed, Facing, Goal, Habits, Handler, Reach, Thing, Walk,
                WayIn, WayKeeper,
            },
        },
    },
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{Any, FormId, Link};
use f4_navigation::{Footing, PathPoint};
use f4_oracle::game::Game;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::stage::{
    self, Choose, Did, LAST, ME, Ours, Stage, TestTarget, Theirs, class, form, game_with_stage, given, inputs, key,
    link, number, number_of, object, part, position_at, process, read, room, same_bytes, take_theirs, theirs, write,
};

/// Where somebody begins.
const FIRST_AREA: usize = 0x1_406c_3aa0;
const PROCESS: usize = 0x1_406c_3b20;
const INIT: usize = 0x1_406c_39c0;
const NEW: usize = 0x1_406c_3cc0;
const LOAD: usize = 0x1_406c_42d0;
const SAVE: usize = 0x1_406c_4060;
const FETCHED: usize = 0x1_406c_69b0;
const ENTERED: usize = 0x1_406c_6b90;

const PLAYER: u32 = 2;

/// Keywords that the game asks for: of power armor to get into, of what keeps somebody in it, of who fetches things,
/// and of what nobody may fetch.
const POWER_ARMOR: u32 = 0x501;
const STAYS_IN_ARMOR: u32 = 0x502;
const FETCHES: u32 = 0x503;
const CANNOT_BE_FETCHED: u32 = 0x504;

/// Objects that somebody can want, each of another type: a container, a person, a weapon, and what nobody can carry.
pub const OBJECTS: [(u32, u8); 4] = [(0x610, 0x1f), (0x611, 0x2d), (0x612, 0x2b), (0x613, 0x24)];
/// The kind of one of these objects, as the game would say it.
pub fn kind_of(object: u32) -> Option<ObjectKind> {
    match object {
        0x610 => Some(ObjectKind::Container),
        0x611 => Some(ObjectKind::Person),
        0x612 => Some(ObjectKind::MeleeWeapon),
        _ => None,
    }
}
/// What a reference is one of, if that is not what is wanted, has this number and that of the reference.
const BASES: u32 = 0x620;

/// Worlds outdoors.
const WORLDS: [u32; 2] = [0x900, 0x901];

/// What is known of a reference in this test only.
#[derive(Clone, Copy, Debug)]
struct Used {
    is_deleted: bool,
    is_disabled: bool,
    is_loaded: bool,
    is_perch: bool,
    is_power_armor: bool,
    kind: Kind,
    base: u32,
    radius: f32,
    /// In the room, or in one of the worlds.
    space: Space,
    can_be_ridden: bool,
    rest: u8,
    is_entering: bool,
}

/// The facts of this test.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    used: BTreeMap<u32, Used>,
    flight: u8,
    can_fly: bool,
    is_in_combat: bool,
    runs: bool,
    fetches: bool,
    wears_armor: bool,
    is_locked_in: bool,
    has_room: bool,
    could_use: bool,
    must_complete: bool,
    pub has_speed: bool,
    /// The way that the person has now, by the number of the request, and whether that is one to land.
    way: u32,
    lands: bool,
    waits: bool,
    arrived: bool,
    failed: bool,
    points: Option<[[Vec3; 2]; 2]>,
    occupied: u32,
    furniture: u32,
    place: Option<u32>,
    /// The place that they get if they look for one.
    new_place: Option<u32>,
    way_in: WayIn,
    is_used: bool,
    user: u32,
    free_place: Option<u32>,
    last_seen: Option<Vec3>,
    can_play: bool,
    can_activate: bool,
    can_go: bool,
    can_go_far: bool,
    can_greet: bool,
    can_wake: bool,
    /// How many ways were asked for.
    ways: u32,
    /// Ways at whose end they slow down after all.
    slowed: Vec<u32>,
    pub nearness: Nearness,
    /// Whether a way may end early if nothing else is said.
    may_end_early: bool,
}

impl Facts {
    pub fn presence(&self, number: u32, position: Vec3) -> Option<Presence> {
        let used = self.used.get(&number)?;
        Some(Presence {
            position,
            angle: Vec3::Z,
            scale: 1.0,
            cell: if let Space::Room(cell) = used.space { Some(cell) } else { None },
            space: Some(used.space),
            is_cell_loaded: true,
            base: link(used.base),
            kind: used.kind,
            shape: None,
            radius: used.radius,
            is_absent: used.is_deleted || used.is_disabled,
            can_move: true,
            floats: false,
        })
    }

    pub fn is_disabled(&self, number: u32) -> bool {
        self.used.get(&number).is_some_and(|used| used.is_disabled)
    }

    pub fn space(&self, number: u32) -> Option<Space> {
        self.used.get(&number).map(|used| used.space)
    }

    /// Lets somebody be in no furniture.
    pub fn sit_up(&mut self, number: u32) {
        if let Some(used) = self.used.get_mut(&number) {
            used.rest = 0;
        }
    }

    fn of(&self, number: u32) -> Used {
        self.used[&number]
    }
}

impl Stage {
    /// Does something that needs no answer, and that later questions may depend on.
    pub fn act(&mut self, deed: Deed) {
        let facts = &mut self.activation;
        match deed {
            Deed::ChooseFurniture(furniture) => facts.furniture = number(furniture),
            Deed::ForgetFurniture => (facts.furniture, facts.place) = (0, None),
            Deed::ForgetPlace => facts.place = None,
            Deed::ForgetWay => facts.way = 0,
            _ => {}
        }
        self.did.push(Did::Deed(deed));
    }

    fn choose_place(&mut self, standing: bool) -> bool {
        let facts = &mut self.activation;
        facts.place = facts.new_place;
        facts.way_in.has_idle = facts.place.is_some();
        self.did.push(Did::ChoosePlace { standing });
        self.activation.place.is_some()
    }

    fn take_free_place(&mut self, furniture: u32) -> Option<u32> {
        self.did.push(Did::TakeFreePlace(furniture));
        self.activation.free_place
    }

    fn go(&mut self, walk: Walk, way: u32, is_again: bool) -> bool {
        self.did.push(Did::Go(walk, if is_again { way } else { 0 }));
        if self.activation.can_go {
            self.activation.way = way;
        }
        self.activation.can_go
    }

    pub fn activate(&mut self, target: u32, object: u32, count: i32) -> bool {
        self.did.push(Did::Activate { target, object, count });
        self.activation.can_activate
    }
}

/// A space by the number of its cell or world, and back.
fn room_space() -> Space {
    Space::Room(Link::new(FormId(0x800)))
}

thread_local! {
    /// Requests for ways, by their addresses: the number, whether it was sent before, and what the game said about it.
    static REQUESTS: RefCell<BTreeMap<usize, Request>> = RefCell::default();
}

#[derive(Clone, Copy, Debug, Default)]
struct Request {
    number: u32,
    was_sent: bool,
    position: Vec3,
    space: Option<Space>,
    is_on_mesh: bool,
    radius: f32,
    faces: Option<Vec3>,
}

/// Parts of a request for a way.
mod request {
    pub const HOLDERS: usize = 0x8;
    pub const START_HEADING: usize = 0x40;
    pub const GOAL: usize = 0x48;
    pub const HEADING: usize = 0x48;
    pub const TOLERANCE: usize = 0x54;
    pub const GOAL_FLAGS: usize = 0x83;
    pub const SPEED: usize = 0x90;
    pub const SEARCH_FLAGS: usize = 0xba;
    pub const WALKER_FLAGS: usize = 0xd8;
    pub const SKIPS_END: usize = 0x13a;
}
const MAY_WARP: u32 = 1 << 10;
/// How fast somebody goes at the end who keeps the speed, and in which direction they move.
const FULL_SPEED: f32 = 1.75;
const MOVES_TO: f32 = 2.5;
/// Stands for no tolerance.
const NO_TOLERANCE: f32 = -7.0;

fn request_of(way: u32) -> usize {
    if way == 0 {
        return 0;
    }
    let known = REQUESTS.with_borrow(|requests| {
        requests.iter().find(|(_, request)| request.number == way).map(|(&address, _)| address)
    });
    known.unwrap_or_else(|| {
        let address = room(0x140);
        // SAFETY: there is so much room.
        unsafe { prepare_request(address) };
        REQUESTS.with_borrow_mut(|requests| {
            requests.insert(address, Request { number: way, was_sent: true, ..Request::default() })
        });
        address
    })
}

fn way_of(request: usize) -> u32 {
    if request == 0 { 0 } else { REQUESTS.with_borrow(|requests| requests[&request].number) }
}

/// Makes an empty request.
///
/// # Safety
///
/// There must be room for it.
unsafe fn prepare_request(address: usize) {
    thread_local!(static CLASS: usize = class(&[(0x8, type_of_request as _)]));
    // SAFETY: the caller vouches for it.
    unsafe {
        write(address, 0, CLASS.with(|&class| class));
        write(address, request::HOLDERS, 0x10_0000_u32);
        write(address, request::SPEED, FULL_SPEED + 1.0);
        write(address, request::SKIPS_END, 0_u8);
    }
}

unsafe extern "win64" fn type_of_request(address: usize) -> u32 {
    let (way, lands) = theirs(|stage| (stage.activation.way, stage.activation.lands));
    if lands && way_of(address) == way { LANDING } else { 0 }
}
const LANDING: u32 = 77;

unsafe extern "win64" fn type_of_landing() -> u32 {
    LANDING
}

unsafe extern "win64" fn new_request(address: usize) -> usize {
    let number = theirs(|stage| {
        stage.activation.ways += 1;
        stage.activation.ways
    });
    // SAFETY: the game passes room for a request.
    unsafe { prepare_request(address) };
    REQUESTS.with_borrow_mut(|requests| requests.insert(address, Request { number, ..Request::default() }));
    address
}

unsafe extern "win64" fn set_pointer(to: *mut usize, pointer: usize) -> *mut usize {
    // SAFETY: the game passes the place of a pointer.
    unsafe { *to = pointer };
    to
}

/// What a cell and a world mean together.
fn space_of(cell: usize, world: usize) -> Option<Space> {
    // SAFETY: the game passes a cell of ours, which has its flags there, or none.
    if cell != 0 && unsafe { read::<u16>(cell, 0x40) } & 1 != 0 {
        Some(room_space())
    } else {
        (world != 0).then(|| Space::World(Link::new(FormId(number_of(world)))))
    }
}

/// Stands for both functions that fill a request. Where it leads comes as a position, or as a place on a mesh.
///
/// The game leaves some switches of a request that is filled again as the last way had them, such as the speed at the
/// end. That is an error of the original, which is not here: each way is only as it was asked for.
unsafe fn fill(address: usize, position: Vec3, space: Option<Space>, is_on_mesh: bool, radius: f32) {
    REQUESTS.with_borrow_mut(|requests| {
        let request = requests.get_mut(&address).expect("a request of `new_request`");
        *request = Request {
            number: request.number,
            was_sent: request.was_sent,
            position,
            space,
            is_on_mesh,
            radius,
            faces: None,
        };
    });
    let may_end_early = theirs(|stage| stage.activation.may_end_early);
    // SAFETY: the callers have a request, with room for all of this.
    unsafe {
        write(address, request::TOLERANCE, NO_TOLERANCE);
        write(address, request::GOAL_FLAGS, 0_u8);
        write(address, request::SEARCH_FLAGS, 0x40 | u16::from(may_end_early));
        write(address, request::WALKER_FLAGS, MAY_WARP);
        write(address, request::SPEED, FULL_SPEED + 1.0);
        write(address, request::SKIPS_END, 0_u8);
    }
}

unsafe extern "win64" fn fill_by_position(
    _: usize,
    address: *const usize,
    position: usize,
    cell: usize,
    world: usize,
    radius: f32,
) {
    // SAFETY: the game passes a pointer to a request.
    unsafe { fill(*address, position_at(position), space_of(cell, world), false, radius) };
}

unsafe extern "win64" fn new_place(_: usize, place: usize, position: usize, cell: usize, world: usize) -> usize {
    // SAFETY: the game passes room for a place.
    unsafe {
        write(place, 0, position_at(position).to_array());
        write(place, 0x10, [cell, world]);
        write(place, 0x20, false);
    }
    place
}

unsafe extern "win64" fn find_mesh(place: usize) {
    // SAFETY: as above.
    unsafe { write(place, 0x20, true) };
}

unsafe extern "win64" fn fill_by_place(_: usize, address: *const usize, place: usize, radius: f32) {
    // SAFETY: the game passes a pointer to a request, and a place from above.
    unsafe {
        let [cell, world] = read(place, 0x10);
        fill(*address, position_at(place), space_of(cell, world), read(place, 0x20), radius);
    }
}

unsafe extern "win64" fn look_at_position(goal: usize, position: usize, _: f32) {
    REQUESTS.with_borrow_mut(|requests| {
        requests.get_mut(&(goal - request::GOAL)).unwrap().faces = Some(position_at(position));
    });
}

unsafe extern "win64" fn moves_to(_: usize) -> f32 {
    MOVES_TO
}

unsafe extern "win64" fn full_speed(_: usize, _: bool, _: bool) -> f32 {
    FULL_SPEED
}

/// Stands for `BuildDeferredPath`: here the request is complete.
unsafe extern "win64" fn send(_: usize, _: usize, address: *const usize, ahead: f32, _: bool) -> bool {
    assert_eq!(ahead, 1.0);
    // SAFETY: the game passes a pointer to a request, which has these parts.
    let (way, walk) = unsafe {
        let address = *address;
        let sent = REQUESTS.with_borrow_mut(|requests| {
            let request = requests.get_mut(&address).unwrap();
            let before = *request;
            request.was_sent = true;
            before
        });
        assert_eq!(read::<f32>(address, request::START_HEADING), MOVES_TO);
        let goal: u8 = read(address, request::GOAL_FLAGS);
        let tolerance: f32 = read(address, request::TOLERANCE);
        let facing = match (goal >> 2 & 3, sent.faces) {
            (0, None) => None,
            (0, Some(position)) => Some(Facing::At(position)),
            (_, None) => Some(Facing::Heading {
                heading: read(address, request::HEADING),
                tolerance: (tolerance != NO_TOLERANCE).then_some(tolerance),
            }),
            (_, Some(_)) => panic!("two directions"),
        };
        let keeps_speed: bool = read(address, request::SKIPS_END);
        assert!(!keeps_speed || read::<f32>(address, request::SPEED) == FULL_SPEED);
        let walk = Walk {
            position: sent.position,
            space: sent.space,
            is_on_mesh: sent.is_on_mesh,
            radius: sent.radius,
            stops_at_edge: goal & 3 == 2,
            facing,
            may_end_early: Some(read::<u16>(address, request::SEARCH_FLAGS) & 1 != 0),
            may_warp: read::<u32>(address, request::WALKER_FLAGS) & MAY_WARP != 0,
            has_exact_height: goal & 0x10 != 0,
            keeps_speed,
        };
        (sent, walk)
    };
    theirs(|stage| stage.go(walk, way.number, way.was_sent))
}

thread_local! {
    /// Areas that the game made here, by their addresses.
    static AREAS: RefCell<BTreeMap<usize, Area>> = RefCell::default();
}

/// Gives the game an area of ours.
pub fn their_area(area: Area) -> usize {
    thread_local!(static CLASS: usize = class(&[
        (0x18, is_in_space_of_area as _),
        (0x28, is_in_area as _),
        (0x30, heading_of_area as _),
        (0x38, position_of_area as _),
        (0x40, cell_of_area as _),
        (0x48, world_of_area as _),
        (0x58, radius_of_area as _),
        (0x68, turns_in_area as _),
        (0x98, is_area_valid as _),
        (0xb8, no_name as _),
    ]));
    let object = room(0x20);
    // SAFETY: there is so much room.
    unsafe { write(object, 0, CLASS.with(|&class| class)) };
    AREAS.with_borrow_mut(|areas| areas.insert(object, area));
    object
}

pub fn our_area(object: usize) -> Option<Area> {
    AREAS.with_borrow(|areas| areas.get(&object).copied())
}

/// What the game's side of the world is, as ours sees it.
fn view() -> Ours {
    let mut view = Ours::new(Random::new(1));
    view.stage = theirs(|stage| stage.clone());
    view
}

fn area(object: usize) -> Area {
    our_area(object).expect("an area from `their_area`")
}

fn space_of_area(area: &Area, world: &impl Surroundings) -> Option<Space> {
    match area {
        Area::Fixed(fixed) => fixed.space,
        _ => world.presence(area.reference()?)?.space,
    }
}

unsafe extern "win64" fn no_name(_: usize) -> *const usize {
    &0
}

unsafe extern "win64" fn is_in_space_of_area(object: usize, who: usize) -> bool {
    let view = view();
    space_of_area(&area(object), &view) == view.presence(key(number_of(who))).unwrap().space
}

unsafe extern "win64" fn is_in_area(object: usize, who: usize) -> bool {
    area(object).contains(key(number_of(who)), &view())
}

unsafe extern "win64" fn heading_of_area(object: usize) -> f32 {
    area(object).heading(&view())
}

unsafe extern "win64" fn position_of_area(object: usize) -> usize {
    let position = area(object).find_position(&view()).unwrap();
    // SAFETY: the object has room for it there.
    unsafe { write(object, 0x10, position.to_array()) };
    object + 0x10
}

unsafe extern "win64" fn cell_of_area(object: usize) -> usize {
    cell_object(space_of_area(&area(object), &view()))
}

unsafe extern "win64" fn world_of_area(object: usize) -> usize {
    world_object(space_of_area(&area(object), &view()))
}

unsafe extern "win64" fn radius_of_area(object: usize) -> f32 {
    area(object).radius(&view())
}

unsafe extern "win64" fn turns_in_area(object: usize) -> bool {
    area(object).turns_at_end(&view())
}

unsafe extern "win64" fn is_area_valid(object: usize) -> bool {
    area(object).is_valid(&view())
}

/// The cell of somebody in a space: a room, or a part of a world.
fn cell_object(space: Option<Space>) -> usize {
    thread_local!(static CELLS: [usize; 2] = {
        let cells = [room(0x80), room(0x80)];
        // SAFETY: there is so much room.
        unsafe { write(cells[0], 0x40, 1_u16) };
        cells
    });
    CELLS.with(|cells| match space {
        Some(Space::Room(_)) => cells[0],
        Some(Space::World(_)) => cells[1],
        None => 0,
    })
}

fn world_object(space: Option<Space>) -> usize {
    if let Some(Space::World(world)) = space { form(world.id.0) } else { 0 }
}

unsafe extern "win64" fn world_of(what: usize) -> usize {
    world_object(theirs(|stage| Some(stage.activation.of(number_of(what)).space)))
}

/// Stands for the three functions that make areas.
unsafe extern "win64" fn area_around(what: *const usize, radius: f32, height: f32) -> usize {
    // SAFETY: the game passes a pointer to a reference.
    let what = number_of(unsafe { *what });
    let (nearness, kind) = theirs(|stage| (stage.activation.nearness, stage.activation.of(what).kind));
    their_area(Area::Around(Around::new(key(what), kind, radius, &nearness).with_height(height, &nearness)))
}

unsafe extern "win64" fn area_near(what: *const usize, radius: f32) -> usize {
    // SAFETY: the game passes a pointer to a reference.
    let what = number_of(unsafe { *what });
    let (nearness, kind) = theirs(|stage| (stage.activation.nearness, stage.activation.of(what).kind));
    their_area(Area::Around(Around::new(key(what), kind, radius, &nearness)))
}

unsafe extern "win64" fn area_at(position: usize, cell: usize, world: usize, radius: f32, heading: f32) -> usize {
    let nearness = theirs(|stage| stage.activation.nearness);
    let space = space_of(cell, world);
    their_area(Area::Fixed(Fixed::new(position_at(position), space, Some(heading), radius, &nearness)))
}

macro_rules! answers {
    ($($name:ident: $type:ty = $facts:ident => $value:expr;)*) => {$(
        unsafe extern "win64" fn $name() -> $type {
            theirs(|stage| {
                let $facts = &stage.activation;
                $value
            })
        }
    )*};
}

answers! {
    wears_armor: bool = facts => facts.wears_armor;
    is_locked_in: bool = facts => facts.is_locked_in;
    has_room: bool = facts => facts.has_room;
    is_arrived: bool = facts => facts.arrived;
    has_failed: bool = facts => facts.failed;
    waits: bool = facts => facts.waits;
    can_fly: bool = facts => facts.can_fly;
    place: i32 = facts => facts.place.map_or(-1, |place| place as i32);
    is_used: bool = facts => facts.is_used;
    can_greet: bool = facts => facts.can_greet;
    entry_heading: f32 = facts => facts.way_in.heading;
    entry_step: f32 = facts => if facts.way_in.keeps_walking { 0.0 } else { -1.0 };
    has_idle: usize = facts => usize::from(facts.way_in.has_idle);
}

unsafe extern "win64" fn level(_: usize) -> u32 {
    theirs(|stage| stage.level.into())
}

pub unsafe extern "win64" fn is_in_combat(_: usize) -> bool {
    theirs(|stage| stage.activation.is_in_combat)
}

pub unsafe extern "win64" fn race(_: usize) -> usize {
    form(0x506)
}

unsafe extern "win64" fn armor_race() -> usize {
    form(0x505)
}

unsafe extern "win64" fn armor_keyword() -> usize {
    form(POWER_ARMOR)
}

unsafe extern "win64" fn locking_keyword() -> usize {
    form(STAYS_IN_ARMOR)
}

pub unsafe extern "win64" fn nothing() -> usize {
    0
}

/// Stands for `CollectInteractionData`, which adds to a list what animations there are.
unsafe extern "win64" fn collect(
    race: usize,
    _: u32,
    _: usize,
    _: u32,
    _: u32,
    _: usize,
    _: usize,
    _: usize,
    list: usize,
) {
    assert_eq!(number_of(race), 0x505);
    if theirs(|stage| stage.activation.could_use) {
        // SAFETY: the list has room for items, and has their number there.
        unsafe {
            let items: usize = read(list, 8);
            write(items, 0, [0_u64; 7]);
            write(list, 0x18, 1_u32);
        }
    }
}

pub fn has_keyword(what: u32, keyword: u32) -> bool {
    theirs(|stage| match keyword {
        POWER_ARMOR => stage.activation.of(what).is_power_armor,
        FETCHES => {
            assert_eq!(what, ME);
            stage.activation.fetches
        }
        _ => panic!("{keyword:x}"),
    })
}

/// Some records cannot be fetched, by their number.
fn resists_fetching(base: u32) -> bool {
    base % 4 == 1
}

unsafe extern "win64" fn has_record_keyword(part_of: usize, keyword: usize, _: usize) -> bool {
    assert_eq!(number_of(keyword), CANNOT_BE_FETCHED);
    resists_fetching(number_of(part_of - 8))
}

unsafe extern "win64" fn same(this: usize) -> usize {
    this
}

fn can_be_inside(kind: u8) -> bool {
    kind == 0x2b
}

unsafe extern "win64" fn can_hold(kind: u8) -> bool {
    can_be_inside(kind)
}

fn used<T>(what: usize, read: impl FnOnce(&Used) -> T) -> Option<T> {
    theirs(|stage| stage.activation.used.get(&number_of(what)).map(read))
}

unsafe extern "win64" fn is_furniture(what: usize) -> bool {
    used(what, |used| used.kind == Kind::Furniture).unwrap_or(false)
}

unsafe extern "win64" fn is_perch(what: usize) -> bool {
    used(what, |used| used.is_perch).unwrap()
}

unsafe extern "win64" fn size_of(what: usize) -> f32 {
    used(what, |used| used.radius).unwrap()
}

unsafe extern "win64" fn is_entering(what: usize) -> bool {
    used(what, |used| used.is_entering).unwrap()
}

unsafe extern "win64" fn has_seat(mount: usize, rider: usize) -> bool {
    assert_eq!(number_of(rider), ME);
    used(mount, |used| used.can_be_ridden).unwrap()
}

pub unsafe extern "win64" fn rest(state: usize) -> u32 {
    used(state - part::STATE_PART, |used| used.rest.into()).unwrap_or(0)
}

fn act(deed: Deed) {
    theirs(|stage| stage.act(deed));
}

pub unsafe extern "win64" fn set_rest(_: usize, rest: u32) {
    assert_eq!(rest, 0);
    act(Deed::BeUp);
}

pub unsafe extern "win64" fn stand_up(_: usize) {
    theirs(|stage| stage.did.push(Did::StandUp));
}

pub unsafe extern "win64" fn use_at_once(_: usize, furniture: usize, place: u32) {
    act(Deed::UseAtOnce { furniture: key(number_of(furniture)), place: (place != u32::MAX).then_some(place) });
}

unsafe extern "win64" fn mount(_: usize, mount: usize) -> bool {
    act(Deed::Mount(key(number_of(mount))));
    true
}

unsafe extern "win64" fn leave_armor(_: usize) {
    act(Deed::LeaveArmor);
}

unsafe extern "win64" fn make_room(_: usize) {
    act(Deed::MakeRoomToLeaveArmor);
}

unsafe extern "win64" fn enter_armor(_: usize, armor: usize, _: bool) {
    act(Deed::EnterArmor(key(number_of(armor))));
}

unsafe extern "win64" fn take_late_way(_: usize, _: usize) -> bool {
    theirs(|stage| stage.did.push(Did::TakeLateWay));
    false
}

/// Gives a handle where the game wants one.
macro_rules! handles {
    ($($name:ident = $facts:ident => $value:expr;)*) => {$(
        unsafe extern "win64" fn $name(_: usize, handle: *mut u32) -> *mut u32 {
            // SAFETY: the game passes room for a handle.
            unsafe { *handle = theirs(|stage| { let $facts = &stage.activation; $value }) };
            handle
        }
    )*};
}

handles! {
    occupied = facts => facts.occupied;
    furniture = facts => facts.furniture;
    user = facts => facts.user;
    own_handle = facts => if facts.used.is_empty() { 0 } else { ME };
}

unsafe extern "win64" fn forget_furniture(_: usize, _: usize, _: u32) {
    act(Deed::ForgetFurniture);
}

unsafe extern "win64" fn choose_furniture(_: usize, _: usize, furniture: *const u32) {
    // SAFETY: the game passes a handle.
    act(Deed::ChooseFurniture(key(unsafe { *furniture })));
}

unsafe extern "win64" fn choose_place(_: usize, _: usize, standing: bool) -> bool {
    theirs(|stage| stage.choose_place(standing))
}

unsafe extern "win64" fn forget_place(_: usize, place: u32) {
    assert_eq!(place, u32::MAX);
    act(Deed::ForgetPlace);
}

unsafe extern "win64" fn entry_position(_: usize) -> usize {
    thread_local!(static POSITION: usize = room(0x10));
    let position = theirs(|stage| stage.activation.way_in.position);
    POSITION.with(|&place| {
        // SAFETY: there is so much room.
        unsafe { write(place, 0, position.to_array()) };
        place
    })
}

unsafe extern "win64" fn forget_way(_: usize) {
    act(Deed::ForgetWay);
}

unsafe extern "win64" fn give_up(_: usize) {
    act(Deed::GiveUpWay);
}

unsafe extern "win64" fn land(_: usize, on: usize) {
    act(Deed::LandOn(key(number_of(on))));
}

unsafe extern "win64" fn way(_: usize, found: *mut usize) {
    // SAFETY: the game passes room for a pointer.
    unsafe { *found = request_of(theirs(|stage| stage.activation.way)) };
}

unsafe extern "win64" fn last_seen(_: usize) -> usize {
    thread_local!(static POSITION: usize = room(0x10));
    let Some(position) = theirs(|stage| stage.activation.last_seen) else { return 0 };
    POSITION.with(|&place| {
        // SAFETY: there is so much room.
        unsafe { write(place, 0, position.to_array()) };
        place
    })
}

unsafe extern "win64" fn remember(_: usize, position: usize) {
    act(Deed::Remember(position_at(position)));
}

/// Stands for what knows the movement of an actor. It answers all that the game asks on the way to the points.
unsafe extern "win64" fn movement(_: usize) -> usize {
    thread_local!(static POINTER: usize = {
        let (pointer, object) = (room(8), room(8));
        // SAFETY: there is so much room.
        unsafe {
            write(object, 0, class(&[(0x18, same as _), (0x10, points as _)]));
            write(pointer, 0, object);
        }
        pointer
    });
    POINTER.with(|&pointer| pointer)
}

unsafe extern "win64" fn points(_: usize, found: *mut usize) -> bool {
    let Some(points) = theirs(|stage| stage.activation.points) else { return false };
    const SIZE: usize = 0x48;
    let (path, nodes) = (room(0x100), room(3 * SIZE));
    // SAFETY: there is so much room. A path counts its holders, and has its points and their number at these places.
    unsafe {
        write(path, 0, 0x1000_u32);
        write(path, 0x90, nodes);
        write(path, 0xa0, 3_u32);
        for (place, [position, tangent]) in points.into_iter().enumerate() {
            write(nodes, (place + 1) * SIZE, position.to_array());
            write(nodes, (place + 1) * SIZE + 0x38, tangent.to_array());
        }
        *found = path;
    }
    true
}

unsafe extern "win64" fn own_speed(_: usize, _: u8) -> u16 {
    const MARK: u16 = 0x1040;
    MARK
}

unsafe extern "win64" fn set_speed(_: usize, movement: u16) -> bool {
    const RUNS: u16 = 0x80;
    act(if movement == RUNS { Deed::Run } else { Deed::TakeSpeed });
    true
}

unsafe extern "win64" fn look_at(_: usize, _: usize, what: usize) {
    act(Deed::LookAt(key(number_of(what))));
}

unsafe extern "win64" fn look_away(_: usize, _: usize, _: bool) {
    act(Deed::LookAway);
}

unsafe extern "win64" fn reach_for(_: usize, height: f32) {
    act(Deed::ReachFor(height));
}

unsafe extern "win64" fn play_use(_: usize, _: usize, action: u32, _: usize, what: usize) -> bool {
    assert_eq!(action, 0x2b);
    theirs(|stage| {
        stage.did.push(Did::PlayUse(number_of(what)));
        stage.activation.can_play
    })
}

unsafe extern "win64" fn activate(what: usize, who: usize, object: usize, count: i32) -> bool {
    assert_eq!(number_of(who), ME);
    theirs(|stage| stage.activate(number_of(what), number_of(object), count))
}

unsafe extern "win64" fn finish_action(_: usize, is_done: bool) {
    assert!(is_done);
    act(Deed::FinishAction);
}

unsafe extern "win64" fn enter(_: usize, _: usize) {
    act(Deed::Enter);
}

unsafe extern "win64" fn take_free_place(what: usize, _: usize, _: bool) -> u32 {
    theirs(|stage| stage.take_free_place(number_of(what))).unwrap_or(u32::MAX)
}

unsafe extern "win64" fn let_stand_up(_: usize, who: usize) {
    act(Deed::LetStandUp(key(number_of(who))));
}

unsafe extern "win64" fn wake_player(_: usize) {
    act(Deed::WakePlayer);
}

unsafe extern "win64" fn go_far(_: usize, what: usize, _: f32) -> bool {
    theirs(|stage| {
        stage.did.push(Did::GoFar(number_of(what)));
        stage.activation.can_go_far
    })
}

/// The model of a thing is the thing itself here, if it has one.
pub unsafe extern "win64" fn model(what: usize) -> usize {
    if used(what, |used| used.is_loaded).unwrap() { what } else { 0 }
}

unsafe extern "win64" fn pick_up(_: usize, _: u32, model: usize, _: usize) {
    act(Deed::PickUp(key(number_of(model))));
}

/// The package that the person has, which begins with the same room for both things that the game asks for.
unsafe extern "win64" fn package(_: usize) -> usize {
    thread_local!(static PACKAGE: usize = room(0x40));
    let (must_complete, has_speed) = theirs(|stage| (stage.activation.must_complete, stage.activation.has_speed));
    PACKAGE.with(|&package| {
        // SAFETY: there is so much room. The record has its flags first, and the other one behind it.
        unsafe {
            write(package, 0x20, u32::from(must_complete) << 2);
            write(package, 0x24, u32::from(has_speed) << 13);
        }
        package
    })
}

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_409c_c980, wears_armor as _),
        (0x1_4040_0050, is_locked_in as _),
        (0x1_409c_cb90, has_room as _),
        (0x1_40da_f7c0, is_arrived as _),
        (0x1_40da_f860, has_failed as _),
        (0x1_40da_f7e0, waits as _),
        (0x1_40d7_1a40, can_fly as _),
        (0x1_40e7_5750, place as _),
        (0x1_40e7_5310, place as _),
        (0x1_4047_bc70, is_used as _),
        (0x1_40e3_c770, can_greet as _),
        (0x1_40e7_5670, entry_heading as _),
        (0x1_40e7_56b0, entry_step as _),
        (0x1_40e7_52d0, has_idle as _),
        (0x1_40e7_5620, entry_position as _),
        (0x1_40d7_3dd0, level as _),
        (0x1_401e_2c10, armor_race as _),
        (0x1_401e_29d0, armor_keyword as _),
        (0x1_401e_2a50, locking_keyword as _),
        (0x1_405a_a0f0, nothing as _),
        (0x1_40d7_4630, nothing as _),
        (0x1_406a_d9d0, nothing as _),
        (0x1_4043_5e50, nothing as _),
        (0x1_4043_5e80, nothing as _),
        (0x1_40d6_df10, nothing as _),
        (0x1_40d6_df30, nothing as _),
        (0x1_4248_91c0, nothing as _),
        (0x1_4249_c4f0, nothing as _),
        (0x1_4019_9140, collect as _),
        (0x1_4014_14d0, same as _),
        (0x1_4008_a430, nothing as _),
        (0x1_4014_f1f0, can_hold as _),
        (0x1_4047_c9a0, is_furniture as _),
        (0x1_4047_c9d0, is_perch as _),
        (0x1_4047_e610, size_of as _),
        (0x1_40da_8850, is_entering as _),
        (0x1_40e0_fa30, has_seat as _),
        (0x1_40db_5250, mount as _),
        (0x1_409c_ee60, leave_armor as _),
        (0x1_40db_5cc0, make_room as _),
        (0x1_409c_cfd0, enter_armor as _),
        (0x1_4000_c7b0, take_late_way as _),
        (0x1_40e7_53a0, occupied as _),
        (0x1_40e7_5370, furniture as _),
        (0x1_4047_bd90, user as _),
        (0x1_40d8_9690, own_handle as _),
        (0x1_40e6_fbc0, forget_furniture as _),
        (0x1_40e7_7e90, choose_furniture as _),
        (0x1_40e7_5840, choose_place as _),
        (0x1_40e7_5350, forget_place as _),
        (0x1_40da_eec0, forget_way as _),
        (0x1_40d8_1060, give_up as _),
        (0x1_40d8_12f0, land as _),
        (0x1_40da_e8e0, way as _),
        (0x1_4079_5140, type_of_landing as _),
        (0x1_4077_b570, new_request as _),
        (0x1_4000_d790, set_pointer as _),
        (0x1_40da_f050, fill_by_position as _),
        (0x1_4076_8860, new_place as _),
        (0x1_4248_9f90, find_mesh as _),
        (0x1_40da_ef70, fill_by_place as _),
        (0x1_4250_3940, look_at_position as _),
        (0x1_424c_b530, moves_to as _),
        (0x1_40d8_72f0, full_speed as _),
        (0x1_4000_c5a0, send as _),
        (0x1_4040_f290, world_of as _),
        (0x1_4000_bfd0, area_around as _),
        (0x1_4000_be80, area_near as _),
        (0x1_4000_7ff0, area_at as _),
        (0x1_40e3_60b0, last_seen as _),
        (0x1_40e3_6080, remember as _),
        (0x1_40da_dbf0, movement as _),
        (0x1_40e2_2e60, own_speed as _),
        (0x1_40e2_2fe0, set_speed as _),
        (0x1_40e4_5250, look_at as _),
        (0x1_40e4_54a0, look_away as _),
        (0x1_40e3_a490, reach_for as _),
        (0x1_40e3_52d0, play_use as _),
        (0x1_4040_c750, activate as _),
        (0x1_40e2_b850, finish_action as _),
        (0x1_40e7_3370, enter as _),
        (0x1_4047_c640, take_free_place as _),
        (0x1_40e7_2ea0, let_stand_up as _),
        (0x1_40e9_96d0, wake_player as _),
        (0x1_40da_e490, go_far as _),
        (0x1_40d8_a950, pick_up as _),
        (0x1_40e2_a710, package as _),
        (0x1_40e7_2d30, package as _),
    ]
}

/// Puts the facts into the objects of the game, for what it reads without asking anybody.
pub fn show(stage: &Stage) {
    const IS_A_MOUNT: u32 = 1 << 1;
    /// What the game has for the keywords of fetching.
    const KEYWORDS: [(usize, u32); 2] = [(0x1_459d_7190, FETCHES), (0x1_459d_7200, CANNOT_BE_FETCHED)];
    thread_local!(static RECORD_KEYWORDS: usize = class(&[(0x8, has_record_keyword as _)]));

    let facts = &stage.activation;
    for (&number, used) in &facts.used {
        let (what, base) = (object(number), form(used.base));
        // SAFETY: the objects have these places.
        unsafe {
            write(what, 0x10, u32::from(used.is_deleted) << 5 | u32::from(used.is_disabled) << 11);
            write(what, part::TYPE, if used.kind == Kind::Actor { 0x41_u8 } else { 0x40 });
            write(what, part::CELL, cell_object(Some(used.space)));
            write(what, 0xe0, base);
            write(what, 0xf0, usize::from(used.is_loaded));
            write(what, 0x43c, if used.can_be_ridden { IS_A_MOUNT } else { 0 });
            write(base, 8, RECORD_KEYWORDS.with(|&class| class));
            for (number, kind) in OBJECTS {
                write(form(number), part::TYPE, kind);
                write(form(number), 8, RECORD_KEYWORDS.with(|&class| class));
            }
            write(object(ME), part::STATE, u32::from(facts.flight) << 14 | u32::from(facts.runs) << 29);
            write(object(PLAYER), 0xdfc, u8::from(!facts.can_wake) << 3);
            for (address, keyword) in KEYWORDS {
                (address as *mut usize).write(form(keyword));
            }
        }
    }
}

impl Handler for Ours {
    type Way = u32;

    fn must_complete(&self) -> bool {
        self.stage.activation.must_complete
    }
    fn player(&self) -> ReferenceKey {
        key(PLAYER)
    }
    fn flight(&self) -> Flight {
        Flight::from_number(self.stage.activation.flight)
    }
    fn can_fly(&self) -> bool {
        self.stage.activation.can_fly
    }
    fn is_in_combat(&self) -> bool {
        self.stage.activation.is_in_combat
    }
    fn is_forced_to_run(&self) -> bool {
        self.stage.activation.runs
    }
    fn fetches(&self) -> bool {
        self.stage.activation.fetches
    }
    fn wears_power_armor(&self) -> bool {
        self.stage.activation.wears_armor
    }
    fn is_locked_in_armor(&self) -> bool {
        self.stage.activation.is_locked_in
    }
    fn has_room_to_leave_armor(&self) -> bool {
        self.stage.activation.has_room
    }
    fn could_use_without_armor(&self, _: Option<ReferenceKey>) -> bool {
        self.stage.activation.could_use
    }
    fn thing(&self, reference: ReferenceKey) -> Option<Thing> {
        let number = number(reference);
        let used = self.stage.activation.used.get(&number)?;
        Some(Thing {
            is_deleted: used.is_deleted,
            is_disabled: used.is_disabled,
            is_dead: self.stage.things.get(&number)?.is_dead,
            is_loaded: used.is_loaded,
            is_perch: used.is_perch,
            is_power_armor: used.is_power_armor,
            resists_fetching: resists_fetching(used.base),
        })
    }
    fn count_items(&self, reference: ReferenceKey, object: Link<Any>) -> i32 {
        super::search::inside(number(reference), object.id.0)
    }
    fn is_portable(&self, object: Link<Any>) -> bool {
        let kind = OBJECTS.iter().find(|(number, _)| *number == object.id.0).unwrap().1;
        kind == 0x1f || can_be_inside(kind)
    }
    fn is_person(&self, object: Link<Any>) -> bool {
        object.id.0 == OBJECTS[1].0
    }
    fn can_mount(&self, mount: ReferenceKey) -> bool {
        self.stage.activation.of(number(mount)).can_be_ridden
    }
    fn rest_of(&self, other: ReferenceKey) -> Posture {
        const ALL: [Posture; 9] = [
            Posture::Up,
            Posture::WantsToSit,
            Posture::WaitsToSit,
            Posture::Sitting,
            Posture::WantsToStand,
            Posture::WantsToSleep,
            Posture::WaitsToSleep,
            Posture::Sleeping,
            Posture::WantsToWake,
        ];
        ALL[usize::from(self.stage.activation.of(number(other)).rest)]
    }
    fn is_entering_furniture(&self, other: ReferenceKey) -> bool {
        self.stage.activation.of(number(other)).is_entering
    }
    fn can_greet_player(&self) -> bool {
        self.stage.activation.can_greet
    }
    fn can_wake_player(&self) -> bool {
        self.stage.player_sleeps && self.stage.activation.can_wake
    }
    fn way(&self) -> Option<u32> {
        Some(self.stage.activation.way).filter(|&way| way != 0)
    }
    fn is_landing(&self, way: &u32) -> bool {
        self.stage.activation.lands && *way == self.stage.activation.way
    }
    fn waits_for_way(&self) -> bool {
        self.stage.activation.waits
    }
    fn has_arrived(&self) -> bool {
        self.stage.activation.arrived
    }
    fn has_way_failed(&self) -> bool {
        self.stage.activation.failed
    }
    fn last_points(&self) -> Option<(PathPoint, PathPoint)> {
        let [from, to] = self.stage.activation.points?.map(|[position, tangent]| PathPoint {
            footing: Footing::Unknown,
            position,
            tangent,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        });
        Some((from, to))
    }
    fn take_late_way(&mut self) {
        self.did(Did::TakeLateWay);
    }
    fn go(&mut self, walk: &Walk, again: Option<u32>) -> (u32, bool) {
        let way = again.unwrap_or_else(|| {
            self.stage.activation.ways += 1;
            self.stage.activation.ways
        });
        let may_end_early = walk.may_end_early.or(Some(self.stage.activation.may_end_early));
        let is_sought = self.stage.go(Walk { may_end_early, ..*walk }, way, again.is_some());
        (way, is_sought)
    }
    fn go_far(&mut self, target: ReferenceKey) -> bool {
        self.did(Did::GoFar(number(target)));
        self.stage.activation.can_go_far
    }
    fn slow_down_at_end(&mut self, way: &u32) {
        self.stage.activation.slowed.push(*way);
    }
    fn occupied_furniture(&self) -> Option<ReferenceKey> {
        Some(self.stage.activation.occupied).filter(|number| self.stage.things.contains_key(number)).map(key)
    }
    fn furniture(&self) -> Option<ReferenceKey> {
        Some(self.stage.activation.furniture).filter(|&number| number != 0).map(key)
    }
    fn place_in_furniture(&self) -> Option<u32> {
        self.stage.activation.place
    }
    fn is_place_used(&self, _: ReferenceKey, _: Option<u32>) -> bool {
        self.stage.activation.is_used
    }
    fn user_of_place(&self, _: ReferenceKey, _: Option<u32>) -> Option<ReferenceKey> {
        Some(self.stage.activation.user).filter(|&user| user != 0).map(key)
    }
    fn choose_place(&mut self, standing: bool) -> bool {
        self.stage.choose_place(standing)
    }
    fn take_free_place(&mut self, furniture: ReferenceKey) -> Option<u32> {
        self.stage.take_free_place(number(furniture))
    }
    fn way_in(&self) -> WayIn {
        self.stage.activation.way_in
    }
    fn last_seen(&self) -> Option<Vec3> {
        self.stage.activation.last_seen
    }
    fn play_use(&mut self, target: ReferenceKey) -> bool {
        self.did(Did::PlayUse(number(target)));
        self.stage.activation.can_play
    }
    fn activate(&mut self, target: ReferenceKey, object: Option<Link<Any>>, count: i32) -> bool {
        self.stage.activate(number(target), object.map_or(0, |object| object.id.0), count)
    }
    fn act(&mut self, deed: Deed) {
        self.stage.act(deed);
    }
}

/// Facts about everybody and everything, of which the targets are more often as they have to be.
pub fn make_up(random: &mut Random, stage: &mut Stage, wanted: u32, kind: Kind) {
    let facts = &mut stage.activation;
    let common = random.one_of(&[room_space(), Space::World(Link::new(FormId(WORLDS[0])))]);
    facts.used.clear();
    stage.things.clear();
    for number in 1..=LAST {
        if number != ME && random.one_in(12) {
            continue;
        }
        let used = Used {
            is_deleted: random.one_in(30),
            is_disabled: random.one_in(20),
            is_loaded: !random.one_in(8),
            is_perch: random.one_in(3),
            is_power_armor: random.one_in(3),
            kind: if number <= PLAYER { Kind::Actor } else { kind },
            base: if random.one_in(2) { wanted } else { BASES + number },
            radius: random.between(0.0, 80.0),
            space: if random.one_in(8) { Space::World(Link::new(FormId(WORLDS[1]))) } else { common },
            can_be_ridden: random.one_in(12),
            rest: if random.one_in(2) { random.below(9) as u8 } else { 0 },
            is_entering: random.one_in(6),
        };
        facts.used.insert(number, used);
        let reach = random.one_of(&[60.0, 600.0]);
        let position = random.position(reach);
        let thing =
            stage::Thing { position, is_dead: random.one_in(5), is_enemy: random.one_in(2), ..stage::Thing::default() };
        stage.things.insert(number, thing);
    }
}

/// What one frame is like.
pub fn next_frame(random: &mut Random, stage: &mut Stage, own_way: Option<u32>) {
    stage.level = random.one_of(&[0, 0, 0, 1, 1, 2, 3, 3, 4]);
    stage.is_walking = random.one_in(2);
    stage.player_sleeps = random.one_in(2);
    let numbers: Vec<u32> = stage.things.keys().copied().collect();
    let target = stage.target().map_or(ME, |target| target.number);
    let facts = &mut stage.activation;
    facts.flight = random.one_of(&[0, 0, 0, 0, 1, 2, 2, 2, 3, 4, 5, 6]);
    facts.can_fly = random.one_in(3);
    facts.is_in_combat = random.one_in(5);
    facts.runs = random.one_in(3);
    facts.wears_armor = random.one_in(6);
    facts.is_locked_in = random.one_in(3);
    facts.has_room = random.one_in(2);
    facts.could_use = random.one_in(2);
    facts.has_speed = random.one_in(2);
    facts.arrived = random.one_in(2);
    facts.failed = random.one_in(4);
    facts.waits = random.one_in(4);
    facts.way = match (random.below(6), own_way) {
        (0, _) => 0,
        (1, _) => 1_000_000 + random.below(3),
        (_, own) => own.unwrap_or(facts.way),
    };
    facts.lands = facts.way != 0 && random.one_in(10);
    if facts.lands {
        // Whoever fails to land has no way of their own to try again, and the original would crash.
        (facts.failed, stage.is_walking) = (false, false);
    }
    // The original would crash if somebody who has no way of their own came from the wrong side.
    facts.points = random
        .maybe(|random| [(); 2].map(|()| [random.position(40.0), random.position(40.0)]))
        .filter(|_| own_way.is_some());
    let furniture = |random: &mut Random| {
        if random.one_in(2) { target } else { random.one_of(&numbers) * u32::from(!random.one_in(3)) }
    };
    facts.occupied = furniture(random);
    facts.furniture = furniture(random);
    facts.place = random.maybe(|random| random.below(4));
    facts.new_place = random.maybe(|random| random.below(4));
    facts.way_in = WayIn {
        has_idle: random.one_in(2),
        position: random.position(100.0),
        heading: random.angle(),
        keeps_walking: random.one_in(2),
    };
    if let (Some([from, to]), true) = (facts.points, random.one_in(2)) {
        // So that they come from the right side.
        let heading = f4_core::maths::heading(to[0] - from[0]).unwrap_or(0.0);
        facts.points = Some([[from[0], to[0] - from[0]], [to[0], to[0] - from[0]]]);
        facts.way_in.heading = heading + random.between(-0.3, 0.3);
    }
    facts.is_used = random.one_in(4);
    facts.user = random.one_of(&[0, ME, ME, 3]);
    facts.free_place = random.maybe(|random| random.below(4));
    facts.last_seen = random.maybe(|random| {
        let reach = random.one_of(&[5.0, 100.0, 500.0]);
        let offset = random.position(reach);
        stage.things.get(&target).map_or(offset, |thing| thing.position + offset)
    });
    facts.can_play = random.one_in(2);
    facts.can_activate = random.one_in(2);
    facts.can_go = !random.one_in(4);
    facts.can_go_far = random.one_in(2);
    facts.can_greet = random.one_in(2);
    facts.can_wake = random.one_in(2);
    facts.may_end_early = random.one_in(2);
}

/// Both sides of somebody who uses objects, for the tests of this procedure and of those that use it.
pub struct Both {
    pub state: usize,
}

impl Both {
    /// Compares what both remember.
    pub fn compare(&self, ours: &Activation<u32>, about: &str) {
        let state = self.state;
        // SAFETY: the state has its parts at these places.
        unsafe {
            assert_eq!(ours.object.map_or(0, |object| object.id.0), number_of(read(state, 0x38)), "{about}");
            let area: usize = read(state, 0x40);
            assert_eq!(ours.area, if area == 0 { None } else { our_area(area) }, "{about}");
            assert_eq!(ours.way.unwrap_or(0), way_of(read(state, 0x48)), "{about}");
            let awaited: usize = read(state, 0x50);
            let their_awaited = (awaited != 0).then(|| {
                let [person, target, event] = read::<[u32; 3]>(awaited, 0);
                let event = if event == 0 { AwaitedEvent::Fetched } else { AwaitedEvent::Entered };
                Awaited { event, person: key(person), target: key(target) }
            });
            assert_eq!(ours.awaited, their_awaited, "{about}");
            assert_eq!(ours.remaining, read::<i32>(state, 0x58), "{about}");
            assert_eq!(ours.seconds_left.to_bits(), read::<u32>(state, 0x5c), "{about}");
            let switches =
                [ours.has_reached, ours.is_exact, ours.has_checked_approach, ours.has_to_stop, ours.has_failed];
            assert_eq!(switches, read::<[bool; 5]>(state, 0x60), "{about}");
        }
    }
}

/// How often each thing happened.
#[derive(Debug, Default)]
struct Seen(BTreeMap<String, u32>);

impl Seen {
    fn note(&mut self, did: &[Did]) {
        for did in did {
            let text = format!("{did:?}");
            let name = text.split(['(', ' ']).take(2).collect::<Vec<_>>().join(" ");
            let name = name.trim_end_matches(|c: char| !c.is_alphabetic()).to_owned();
            *self
                .0
                .entry(if name.starts_with("Deed") { name } else { text.split(['(', ' ']).next().unwrap().into() })
                .or_default() += 1;
        }
    }
}

/// Forgets all requests and areas of the last world.
pub fn forget_all() {
    REQUESTS.take();
    AREAS.take();
}

pub fn habits(game: &Game, seed: u32) -> Habits {
    Habits { reach: game.settings::<Reach>(seed), nearness: game.settings(seed) }
}

#[test]
#[ignore = "needs private/kit"]
fn objects_are_used_alike() {
    let seeds: u32 = if std::env::var_os("F4_ALL_USES").is_some() { 400_000 } else { 12_000 };
    let game = game_with_stage();
    let mut seen = Seen::default();
    let [mut finished, mut failed] = [0; 2];
    for seed in 1..seeds {
        forget_all();
        let habits = habits(&game, seed % 500 + 1);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        let (wanted, _) = random.one_of(&OBJECTS);
        let kind = random.one_of(&[Kind::Furniture, Kind::Furniture, Kind::Object, Kind::Object, Kind::Actor]);
        let stage = &mut ours.stage;
        make_up(random, stage, wanted, kind);
        stage.activation.nearness = habits.nearness;
        stage.activation.fetches = random.one_in(2);
        stage.activation.must_complete = random.one_in(3);
        stage.is_list = random.one_in(2);
        let count = if stage.is_list { random.below(4) } else { 1 };
        stage.targets = (0..count)
            .map(|_| TestTarget {
                number: if random.one_in(6) { random.index_between(1, 3) } else { random.index_between(3, LAST + 1) },
                object: wanted,
                count: 1,
                access: random.one_of(&[Access::Own, Access::Free]),
            })
            .collect();

        let state = room(0x80);
        // SAFETY: the signature is that of the original, and there is so much room.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(NEW)(state) };
        let both = Both { state };
        let mut activation = Activation::new(Goal::Input(0));
        both.compare(&activation, "new");
        let their_side = Theirs::new(state, &[0]);
        // SAFETY: the procedure begins with its table of functions.
        unsafe { write(their_side.procedure, 0, class(&[(0x48, INIT as *const c_void)])) };
        let values = inputs([(1, random.maybe(|random| Value::Int(random.integer_between(0, 4))))]);
        their_side.set_inputs(&values);
        let count = activation::count(given(&values));
        for frame in 0..14 {
            if random.one_in(5) {
                make_up(random, &mut ours.stage, wanted, kind);
            }
            next_frame(random, &mut ours.stage, activation.way);
            ours.manner.flags.set(f4_ai::packages::rules::flags::Flags::HAS_SPEED, ours.stage.activation.has_speed);
            let seconds = random.between(0.0, 0.6);
            let about = format!("seed {seed}, frame {frame}, {activation:?} {:?}", ours.stage);
            if frame == 0 && random.one_in(4) {
                let theirs = their_side.first_area(&game, FIRST_AREA, &ours.stage);
                let first = activation.first_area(count, &habits, &mut ours);
                assert_eq!(first, (theirs != 0).then(|| our_area(theirs)).flatten(), "{about}");
                assert_eq!(std::mem::take(&mut ours.stage.did), take_theirs(), "{about}");
            }
            let their_outcome = their_side.go_on(&game, PROCESS, &ours.stage, seconds);
            let outcome = activation.go_on(count, &habits, seconds, &mut ours);
            let did = std::mem::take(&mut ours.stage.did);
            assert_eq!(did, take_theirs(), "{about}");
            assert_eq!(outcome, their_outcome, "{about}");
            both.compare(&activation, &about);
            for way in ours.stage.activation.slowed.drain(..) {
                // SAFETY: a request has the speed there.
                assert_eq!(unsafe { read::<f32>(request_of(way), request::SPEED) }, 0.0, "{about}");
            }
            seen.note(&did);
            finished += u32::from(outcome == Outcome::Succeeded);
            failed += u32::from(outcome == Outcome::Failed);

            if random.one_in(3) {
                seen.note(&notify(&game, &both, &mut activation, &mut ours, random));
            }
            if outcome != Outcome::Continues {
                break;
            }
        }
    }
    assert!(finished > seeds / 10 && failed > seeds / 20, "{finished} {failed}");
    for deed in [
        "FinishAction",
        "LookAt",
        "LookAway",
        "Remember",
        "ReachFor",
        "Mount",
        "WakePlayer",
        "LetStandUp",
        "ChooseFurniture",
        "ForgetFurniture",
        "ForgetPlace",
        "Enter",
        "UseAtOnce",
        "BeUp",
        "LandOn",
        "LeaveArmor",
        "MakeRoomToLeaveArmor",
        "EnterArmor",
        "ForgetWay",
        "GiveUpWay",
        "Run",
        "TakeSpeed",
        "PickUp",
    ] {
        let count = seen.0.get(&format!("Deed {deed}")).copied().unwrap_or(0);
        assert!(count > 10, "{deed}: {count}, {seen:?}");
    }
    assert!(seen.0["Go"] > 1000 && seen.0["GoFar"] > 100 && seen.0["Activate"] > 1000, "{seen:?}");
}

/// Tells both sides that an animation has come to a moment, or that somebody got into furniture.
fn notify(
    game: &Game,
    both: &Both,
    activation: &mut Activation<u32>,
    ours: &mut Ours,
    random: &mut Random,
) -> Vec<Did> {
    type Notify = unsafe extern "win64" fn(usize, usize, usize) -> u32;
    stage::show(game, &ours.stage);
    let Some(awaited) = activation.awaited else { return Vec::new() };
    let before = activation.clone();
    let who = random.one_of(&[ME, ME, ME, 3]);
    let what = random.one_of(&[number(awaited.target), number(awaited.target), 4]);
    let there = |number: u32| if ours.stage.things.contains_key(&number) { object(number) } else { 0 };
    let event = room(0x20);
    // SAFETY: the signature is that of the original. The listener is a part of the state. The event has who and what it
    // is about, and for furniture that they got in and not out.
    unsafe {
        write(event, 0, [there(who), there(what)]);
        match awaited.event {
            AwaitedEvent::Fetched => {
                game.function::<Notify>(FETCHED)(both.state + 8, event, 0);
                activation.note_fetched(key(who), ours);
            }
            AwaitedEvent::Entered if there(who) != 0 && there(what) != 0 => {
                game.function::<Notify>(ENTERED)(both.state + 0x10, event, 0);
                activation.note_entered(key(who), key(what));
            }
            AwaitedEvent::Entered => {}
        }
    }
    let did = std::mem::take(&mut ours.stage.did);
    assert_eq!(did, take_theirs(), "{awaited:?} {who} {what}");
    both.compare(activation, &format!("{awaited:?} {who} {what} {before:?}"));
    did
}

impl WayKeeper for Ours {
    type Way = u32;

    /// Ways have their own tests. Here they are only a number, as the game's stand-ins have them.
    fn save_way(&self, way: Option<&u32>, writer: &mut Writer<'_>) {
        writer.bytes(way.copied().unwrap_or(0).to_le_bytes());
    }
    fn load_way(&self, reader: &mut Reader<'_>) -> Result<Option<u32>> {
        Ok(Some(reader.read()?).filter(|&way| way != 0))
    }
}

/// Makes the game write and read a way as [`WayKeeper`] does here.
pub fn save_ways_as_numbers(game: &mut Game) {
    const NEW_WRITER: usize = 0x1_40f3_fe10;
    const NEW_READER: usize = 0x1_40f3_fa20;
    unsafe extern "win64" fn new_stream(stream: usize, buffer: usize) -> usize {
        thread_local!(static CLASS: usize = class(&[(0x60, save_way as _), (0x68, load_way as _)]));
        // SAFETY: the game passes room for a stream, which begins with its table, and has its buffer behind it.
        unsafe {
            write(stream, 0, CLASS.with(|&class| class));
            write(stream, 8, buffer);
        }
        stream
    }
    unsafe extern "win64" fn save_way(stream: usize, request: *const usize) {
        // SAFETY: the buffer has its bytes and the position there, and the game passes a pointer to a request.
        unsafe {
            let buffer: usize = read(stream, 8);
            let position: u32 = read(buffer, 0x14);
            write(read(buffer, 8), position as usize, way_of(*request));
            write(buffer, 0x14, position + 4);
        }
    }
    unsafe extern "win64" fn load_way(stream: usize, request: *mut usize) {
        // SAFETY: as above, for a buffer to read from.
        unsafe {
            let buffer: usize = read(stream, 8);
            let position: u32 = read(buffer, 0x24);
            *request = request_of(read(read(buffer, 8), position as usize));
            write(buffer, 0x24, position + 4);
        }
    }
    for (address, function) in [
        (NEW_WRITER, new_stream as *const c_void),
        (NEW_READER, new_stream as _),
        (0x1_40f3_fe30, nothing as _),
        (0x1_40f3_fa40, nothing as _),
    ] {
        // SAFETY: the functions here have the signatures of those that they replace.
        unsafe { game.replace(address, function) };
    }
}

/// Something that somebody remembers of using an object, for saves.
pub fn remembered(random: &mut Random) -> Activation<u32> {
    let mut activation = Activation::new(Goal::Only(None));
    activation.object = random.maybe(|random| Link::new(FormId(random.one_of(&OBJECTS).0)));
    activation.area = random.maybe(|random| {
        Area::Fixed(Fixed {
            position: random.position(900.0),
            space: None,
            radius: 80.0,
            heading: None,
            prefers_soft_path: false,
        })
    });
    activation.way = random.maybe(|random| 1 + random.below(50));
    activation.remaining = random.integer_between(-1, 9);
    activation.seconds_left = random.between(0.0, 1.0);
    let mut switch = || random.one_in(2);
    activation.has_reached = switch();
    activation.is_exact = switch();
    activation.has_checked_approach = switch();
    activation.has_to_stop = switch();
    activation.awaited = random.maybe(|random| Awaited {
        event: random.one_of(&[AwaitedEvent::Fetched, AwaitedEvent::Entered]),
        person: key(ME),
        target: key(random.index_between(2, LAST + 1)),
    });
    activation
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_use() {
    let mut game = game_with_stage();
    save_ways_as_numbers(&mut game);
    let _ = process();
    let random = &mut Random::new(3);
    for _ in 0..200 {
        let activation = remembered(random);
        same_bytes(
            &mut game,
            0.0,
            (LOAD, SAVE),
            |writer, world| activation.save(None, world, writer),
            |reader, world| Activation::load(Goal::Only(None), world, reader),
            |loaded| assert_eq!(*loaded, activation),
        );
    }
}
