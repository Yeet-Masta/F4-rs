//! The made-up world as the game sees it: objects in memory, and functions that stand in for what lies outside of the
//! player. They write down the same deeds as the port.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, ptr};

use f4_gameplay::player::travel::{Deed, Jail, LandingSpot, Request, Space, Stage, Zone};
use f4_oracle::game::Game;
use f4_world::cells::{Place, square_at};
use glam::{Vec2, Vec3};

use crate::{
    carrier::Did,
    original::{Address, MANY_USERS, get, memory, part, put, set_functions},
    scene::{Scene, key, location, number, room, world},
};

/// Places in the player.
pub mod place {
    pub const ANGLES: usize = 0xc0;
    pub const POSITION: usize = 0xd0;
    pub const CELL: usize = 0xb8;
    pub const LAST_SAFE: usize = 0x700;
    pub const LAST_ON_MESH: usize = 0x710;
    pub const OUTSIDE: usize = 0x8b8;
    pub const QUEUED: usize = 0x8e8;
    pub const AFTER_START: usize = 0x948;
    pub const SENTENCE: usize = 0xa30;
    pub const REST: usize = 0xb6c;
    pub const COMMANDED: usize = 0xb1c;
    pub const LAST_MOUNT: usize = 0xbb4;
    pub const LAST_SPACE: usize = 0xc20;
    /// Bytes of flags.
    pub const TRAVELS: (usize, u8) = (0xdfc, 1 << 3);
    pub const SLEEPS: (usize, u8) = (0xdfd, 1 << 2);
    pub const MOVES: (usize, u8) = (0xdff, 1 << 4);
    pub const IS_JAILED: (usize, u8) = (0xe00, 1 << 1);
    pub const SAVES_AT_DOOR: (usize, u8) = (0xe00, 1 << 2);
    pub const CHATTERS: (usize, u8) = (0xe02, 1);
}

/// Variables of the game.
pub mod global {
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    pub const CELLS: usize = 0x1_45aa_4288;
    pub const SAVES: usize = 0x1_45a7_3360;
    pub const PEOPLE: usize = 0x1_458c_ee98;
    pub const FIGHTS: usize = 0x1_459d_9dc8;
    pub const HINDERING_EFFECTS: usize = 0x1_459d_ae08;
    pub const SKIPS_LOAD: usize = 0x1_459d_d940;
    pub const LANDING_KEYWORD: usize = 0x1_458d_f120;
    pub const SAVES_ON_TRAVEL: usize = 0x1_4378_25f8;
    pub const LANDS: usize = 0x1_4379_5db0;
    pub const SPEED: usize = 0x1_4372_c3f0;
    pub const NO_SCREEN: usize = 0x1_458d_08c0;
    pub const CAMERA: usize = 0x1_45aa_4358;
}

const NO_HANDLE: usize = 0x1_438c_ce04;
/// What the handle of the first reference is.
const HANDLES: u32 = 1000;
/// Bits of the sky: it changes with the place, or is that of the new place at once.
const SKY_SWITCHES: u32 = 0x0100_0000;
const SKY_SKIPS: u32 = 0x100;
const SKY_FLAGS: usize = 0x394;

#[derive(Default)]
struct State {
    scene: Scene,
    references: HashMap<u32, Address>,
    cells: HashMap<Place, Address>,
    worlds: HashMap<u32, Address>,
    locations: HashMap<u32, Address>,
    player: usize,
    model: usize,
    sky: usize,
    /// Where the player was put last, to see whether the game moved them by itself.
    position: [u32; 3],
    ears: Vec3,
    did: Vec<Did>,
    /// How the model was turned each time: sine and cosine.
    tilts: Vec<[f32; 2]>,
    /// How often packages still wait.
    waits: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn state<R>(ask: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(ask)
}

fn scene<R>(ask: impl FnOnce(&Scene) -> R) -> R {
    STATE.with_borrow(|state| ask(&state.scene))
}

fn address(number: usize) -> Address {
    ptr::with_exposed_provenance_mut(number)
}

fn player() -> Address {
    address(state(|state| state.player))
}

/// Writes down what the game did by itself since the last time, and then a deed.
fn note(did: impl Into<Did>) {
    let (me, sky) = state(|state| (address(state.player), address(state.sky)));
    let flags: u32 = get(sky, SKY_FLAGS);
    put(sky, SKY_FLAGS, flags & !(SKY_SWITCHES | SKY_SKIPS));
    let position: [f32; 3] = get(me, place::POSITION);
    state(|state| {
        if position.map(f32::to_bits) != state.position {
            state.position = position.map(f32::to_bits);
            state.did.push(Deed::Count(position.into()).into());
        }
        if flags & SKY_SWITCHES != 0 {
            state.did.push(Deed::SwitchSky.into());
        }
        if flags & SKY_SKIPS != 0 {
            state.did.push(Deed::SkipSkyChange.into());
        }
        state.did.push(did.into());
    });
}

fn note_part(name: &'static str) {
    note(Did::Part(name, 0));
}

pub fn flag(me: Address, (offset, bit): (usize, u8)) -> bool {
    get::<u8>(me, offset) & bit != 0
}

pub fn set_flag(me: Address, (offset, bit): (usize, u8), is_set: bool) {
    let others = get::<u8>(me, offset) & !bit;
    put(me, offset, if is_set { others | bit } else { others });
}

fn no_handle() -> u32 {
    // SAFETY: a number of the game.
    unsafe { *(NO_HANDLE as *const u32) }
}

pub fn handle(number: Option<u32>) -> u32 {
    number.map_or_else(no_handle, |number| HANDLES + number)
}

pub fn world_object(number: u32) -> Address {
    state(|state| {
        *state.worlds.entry(number).or_insert_with(|| {
            let object = memory(0x400);
            put(object, 0x14, number);
            put(object, 0x1a, 0x4a_u8);
            // The middle, for points outside.
            let middle = (number & 0xff) as i16;
            put(object, 0x8e, [middle * 3 - 8, 2 - middle]);
            object
        })
    })
}

pub fn cell_object(place: Place) -> Address {
    let world = match place {
        Place::Square(world, _) => world_object(world.id.0),
        Place::Room(_) => ptr::null_mut(),
    };
    let is_transition = scene(|scene| scene.is_transition(place));
    state(|state| {
        *state.cells.entry(place).or_insert_with(|| {
            let object = memory(0x200);
            if let Place::Room(room) = place {
                put(object, 0x14, room.id.0);
            }
            put(object, 0x10, u32::from(is_transition) << 4);
            put(object, 0x1a, 0x3f_u8);
            put(object, 0x40, u16::from(matches!(place, Place::Room(_))));
            put(object, 0xc8, world);
            object
        })
    })
}

fn place_of(cell: Address) -> Option<Place> {
    state(|state| state.cells.iter().find_map(|(&place, &object)| (object == cell).then_some(place)))
}

/// The cell that the game means, which has to be one of ours.
fn known(cell: Address) -> Place {
    place_of(cell).expect("a cell that the test has made")
}

pub fn reference(number: u32) -> Address {
    if let Some(known) = state(|state| state.references.get(&number).copied()) {
        return known;
    }
    let (stand, [is_own, is_dead]) = scene(|scene| (scene.stand(number), scene.mount_state(number)));
    let (is_flying, has_cell) = scene(|scene| (scene.is_flying, scene.mount_has_cell));
    let object = memory(0x400);
    set_functions(object, 0, &[(0x600 / 8, is_dead_stand_in as *const c_void), (0x7c8 / 8, take_off as *const c_void)]);
    put(object, 0x14, number);
    put(object, 0x28, MANY_USERS);
    put(object, 0x80, [is_own, is_dead]);
    put(object, place::POSITION, stand.position.to_array());
    put(object, place::ANGLES, stand.angle.to_array());
    put(object, 0x130, if is_flying { 2_u32 << 14 } else { 0 });
    // Mounts only matter with or without a cell.
    let cell = stand.place.filter(|_| number > 2 || has_cell);
    let cell = cell.or_else(|| (number <= 2 && has_cell).then(|| Place::Room(room(0x1ff))));
    put(object, place::CELL, cell.map_or(ptr::null_mut(), cell_object));
    state(|state| state.references.insert(number, object));
    object
}

fn number_of(reference: Address) -> u32 {
    get(reference, 0x14)
}

fn position_at(position: *const [f32; 3]) -> Vec3 {
    // SAFETY: the game passes a position.
    unsafe { *position }.into()
}

fn world_number(world: Address) -> u32 {
    get(world, 0x14)
}

fn location_object(number: Option<u32>) -> Address {
    let Some(number) = number else { return ptr::null_mut() };
    let marker = scene(|scene| scene.marker_of(number));
    state(|state| {
        *state.locations.entry(number).or_insert_with(|| {
            let object = memory(0x200);
            put(object, 0x14, number);
            put(object, 0x7c, handle(marker));
            put(object, 0x108, 1_u32);
            object
        })
    })
}

/// What a request looks like in the game.
pub fn put_request(at: Address, request: Option<&Request>) {
    let none = Request { resets_weather: true, ..Request::default() };
    let given = request.unwrap_or(&none);
    let Request { space, position, angle, marker, next_door, walks_out_of, furniture, waiting, .. } = given;
    let handle_of = |key: &Option<_>| handle(key.map(number));
    let (world, room) = match *space {
        Some(Space::World(world)) => (world_object(world.id.0), ptr::null_mut()),
        Some(Space::Room(room)) => (ptr::null_mut(), cell_object(Place::Room(room))),
        None => (ptr::null_mut(), ptr::null_mut()),
    };
    put(at, 0x00, world);
    put(at, 0x08, room);
    put(at, 0x10, next_door.map_or(0, |door| teleport(number(door)).addr()));
    put(at, 0x18, position.to_array());
    put(at, 0x24, angle.to_array());
    put(at, 0x30, walks_out_of.map_or(ptr::null_mut(), |door| reference(number(door))));
    put(at, 0x38, if waiting.is_some() { wake as *const c_void } else { ptr::null() });
    put(at, 0x40, waiting.unwrap_or(0));
    put(at, 0x48, handle_of(furniture));
    put(at, 0x4c, handle_of(marker));
    put(at, 0x50, 0.0_f32);
    let flags = [given.resets_weather, given.may_save, given.is_seamless, given.blends_sky, request.is_some()];
    put(at, 0x54, flags);
}

/// What the game has as a request now.
pub fn get_request(at: Address) -> Option<Request> {
    let [resets_weather, may_save, is_seamless, blends_sky, is_valid]: [u8; 5] = get(at, 0x54);
    if is_valid == 0 {
        return None;
    }
    let [world_at, room_at, next_door]: [Address; 3] = get(at, 0);
    let space = if !world_at.is_null() {
        Some(Space::World(world(world_number(world_at))))
    } else {
        (!room_at.is_null()).then(|| Space::from(known(room_at)))
    };
    let of_handle = |handle: u32| (handle != no_handle()).then(|| key(handle - HANDLES));
    let walks_out_of: Address = get(at, 0x30);
    let waiting = !get::<Address>(at, 0x38).is_null();
    Some(Request {
        space,
        position: get::<[f32; 3]>(at, 0x18).into(),
        angle: get::<[f32; 3]>(at, 0x24).into(),
        marker: of_handle(get(at, 0x4c)),
        next_door: (!next_door.is_null()).then(|| key(number_of(next_door))),
        walks_out_of: (!walks_out_of.is_null()).then(|| key(number_of(walks_out_of))),
        furniture: of_handle(get(at, 0x48)),
        waiting: waiting.then(|| get(at, 0x40)),
        resets_weather: resets_weather != 0,
        may_save: may_save != 0,
        is_seamless: is_seamless != 0,
        blends_sky: blends_sky != 0,
    })
}

/// Where a door leads to, which only its number says here.
fn teleport(door: u32) -> Address {
    let object = memory(0x80);
    put(object, 0x14, door);
    put(object, 0x20, scene(|scene| scene.behind(door)).position.to_array());
    object
}

macro_rules! notes {
    ($($function:ident => $deed:expr,)*) => {
        $(unsafe extern "win64" fn $function() -> usize {
            note($deed);
            0
        })*
    };
}

macro_rules! parts {
    ($($function:ident => $name:literal,)*) => {
        $(unsafe extern "win64" fn $function() -> usize {
            note_part($name);
            0
        })*
    };
}

notes! {
    dry => Deed::DryCamera,
    finish_tasks => Deed::FinishTasks,
    allow_controls => Deed::AllowControls,
    end_all => Deed::EndWhatGoesOn,
    get_up => Deed::GetUp,
    save => Deed::Save,
    unload => Deed::UnloadCells,
    start_quests => Deed::StartQuests,
    update_sky => Deed::UpdateSky,
    blend_sky => Deed::BlendSky,
    end_hindering => Deed::EndHinderingEffects,
    stop_commanding => Deed::StopCommanding,
    stop_swimming => Deed::StopSwimming,
    get_off => Deed::GetOff,
    decide => Deed::DecideAgain,
    show_changes => Deed::ShowChanges,
    end_fights => Deed::EndFights,
    release_buttons => Deed::ReleaseButtons,
    stop_attack => Deed::StopAttack,
    forget_sounds => Deed::ForgetSounds,
    forget_triangle => Deed::ForgetTriangle,
    reset_weather => Deed::ResetWeather,
    finish_reading => Deed::FinishReading,
    show_player => Deed::ShowPlayer,
    add_lights => Deed::AddLights,
    forget_greetings => Deed::ForgetGreetings,
    sort => Deed::SortPeople,
    find_quests => Deed::FindQuests,
    update_quests => Deed::UpdateQuests,
    show_people => Deed::ShowPeople,
    forget_trespass => Deed::ForgetTrespass,
    find_neighbors => Deed::FindNeighbors,
    leave_water => Deed::LeaveWater,
    forget_attacks => Deed::ForgetAttacks,
    check_goals => Deed::CheckGoals,
}

parts! {
    limbs => "limbs",
    hands => "hands",
    sheath => "sheath",
    animations => "animations",
    update => "update",
    camera => "camera",
    detection => "detection",
}

pub unsafe extern "win64" fn nothing() -> usize {
    0
}

unsafe extern "win64" fn itself(object: usize) -> usize {
    object
}

unsafe extern "win64" fn yes() -> bool {
    true
}

unsafe extern "win64" fn wake(script: u64) {
    note(Deed::Wake(script));
}

// The names of menus are numbers here.

unsafe extern "win64" fn message_box() -> usize {
    1
}

unsafe extern "win64" fn fader() -> usize {
    2
}

unsafe extern "win64" fn is_open(_: Address, name: usize) -> bool {
    scene(|scene| if name == 1 { scene.has_question } else { scene.is_dark })
}

// Handles and references.

/// Finds what a handle stands for.
pub unsafe extern "win64" fn resolve(handle: *const u32, found: *mut Address) -> bool {
    // SAFETY: the game passes a handle and a place for a reference.
    let handle = unsafe { *handle };
    let number =
        (handle != no_handle()).then(|| handle - HANDLES).filter(|&number| scene(|scene| scene.is_there(number)));
    let object = number.map_or(ptr::null_mut(), reference);
    // SAFETY: as above.
    unsafe { found.write(object) };
    !object.is_null()
}

unsafe extern "win64" fn linked(from: Address, keyword: usize) -> Address {
    assert_eq!(keyword, 0);
    scene(|scene| scene.linked(number_of(from))).map_or(ptr::null_mut(), reference)
}

unsafe extern "win64" fn is_furniture(what: Address) -> bool {
    scene(|scene| scene.is_furniture(number_of(what)))
}

unsafe extern "win64" fn is_dead_stand_in(mount: Address, _: bool) -> bool {
    get::<[bool; 2]>(mount, 0x80)[1]
}

unsafe extern "win64" fn is_owner(mount: Address) -> bool {
    get::<[bool; 2]>(mount, 0x80)[0]
}

pub unsafe extern "win64" fn world_of(what: Address) -> Address {
    let cell: Address = get(what, place::CELL);
    if cell.is_null() { cell } else { get(cell, 0xc8) }
}

unsafe extern "win64" fn location_of(what: Address) -> Address {
    location_object(scene(|scene| scene.location_of(number_of(what))))
}

unsafe extern "win64" fn is_closed_world(of: Address) -> bool {
    scene(|scene| scene.is_closed_world(world_number(of)))
}

unsafe extern "win64" fn is_closed_cell(cell: Address) -> bool {
    let place = known(cell);
    scene(|scene| scene.is_closed_cell(place))
}

// What the player rides.

unsafe extern "win64" fn is_on_mount(_: Address) -> bool {
    scene(|scene| scene.mount.is_some())
}

pub unsafe extern "win64" fn mount(_: Address, found: *mut Address) -> bool {
    let mount = scene(|scene| scene.mount);
    // SAFETY: the game passes a place for a reference, which is empty.
    unsafe { found.write(mount.map_or(ptr::null_mut(), reference)) };
    mount.is_some()
}

unsafe extern "win64" fn can_fly_to(_: Address, marker: *const u32) -> bool {
    // SAFETY: the game passes a handle.
    let marker = unsafe { *marker };
    marker != no_handle() && scene(|scene| scene.can_fly_to(marker - HANDLES))
}

unsafe extern "win64" fn reserve(_: Address, furniture: Address) -> bool {
    scene(|scene| scene.reserves(number_of(furniture)))
}

unsafe extern "win64" fn land(_: Address, at: Address, _: bool, is_on_ground: bool) {
    note(Deed::Land(LandingSpot { at: key(number_of(at)), is_furniture: !is_on_ground }));
}

unsafe extern "win64" fn take_off(_: Address) {
    note(Deed::TakeOff);
}

unsafe extern "win64" fn put_mount_at_marker(_: Address, mount: Address) -> bool {
    note(Deed::BringToMountMarker(key(number_of(mount))));
    true
}

unsafe extern "win64" fn warp(who: Address, position: *const [f32; 3], heading: f32, pitch: f32) {
    assert_eq!(pitch, 0.0);
    note(Deed::Bring { who: key(number_of(who)), position: position_at(position), heading });
}

unsafe extern "win64" fn bring_followers(_: Address, to: Address, has_location: bool, marker: Address) {
    let marker = (!marker.is_null()).then(|| key(number_of(marker)));
    assert!(has_location || marker.is_none());
    note(Deed::BringFollowers { to: key(number_of(to)), location: has_location.then_some(marker) });
}

// Jail.

fn serve(name: &'static str) {
    note_part(name);
    let (me, request) = (player(), scene(|scene| scene.after_jail.clone()));
    if let Some(request) = request {
        put_request(part(me, place::QUEUED), Some(&request));
    }
}

unsafe extern "win64" fn into_jail(_: Address) {
    serve("into jail");
}

unsafe extern "win64" fn out_of_jail(_: Address) {
    serve("out of jail");
}

// Ways through doors. A way knows which reference it leads to.

unsafe extern "win64" fn spot_of(_: Address, spot: Address, what: Address) -> Address {
    put(spot, 0x20, what);
    spot
}

unsafe extern "win64" fn way_length(_: Address, _from: Address, to: Address, range: f32) -> f32 {
    assert_eq!(range, 0.0);
    scene(|scene| scene.way(number_of(get(to, 0x20)))).unwrap_or(f32::MAX)
}

// Cells.

unsafe extern "win64" fn east(cell: Address) -> i32 {
    square_of(cell)[0]
}

unsafe extern "win64" fn north(cell: Address) -> i32 {
    square_of(cell)[1]
}

fn square_of(cell: Address) -> [i32; 2] {
    match known(cell) {
        Place::Square(_, square) => square.map(i32::from),
        Place::Room(_) => [0; 2],
    }
}

unsafe extern "win64" fn is_loaded(_: Address, cell: Address, _: bool) -> bool {
    let place = known(cell);
    scene(|scene| scene.is_loaded(place))
}

fn place_in(of: Address, [east, north]: [i32; 2]) -> Place {
    Place::Square(world(world_number(of)), [east as i16, north as i16])
}

unsafe extern "win64" fn are_loaded(_: Address, of: Address, east: i32, north: i32) -> bool {
    !of.is_null() && scene(|scene| scene.is_loaded(place_in(of, [east, north])))
}

unsafe extern "win64" fn is_valid(of: Address, point: *const [f32; 3]) -> bool {
    scene(|scene| scene.middle_if_outside(world_number(of), position_at(point))).is_none()
}

fn recorded(place: Place) -> Address {
    if scene(|scene| scene.has_record(place)) { cell_object(place) } else { ptr::null_mut() }
}

unsafe extern "win64" fn cell_at(of: Address, point: *const [f32; 3]) -> Address {
    recorded(Place::Square(world(world_number(of)), square_at(position_at(point).truncate())))
}

unsafe extern "win64" fn cell_by_key(of: Address, square: u32) -> Address {
    recorded(Place::Square(world(world_number(of)), [(square >> 16) as i16, square as i16]))
}

unsafe extern "win64" fn load_cell(of: Address, east: i32, north: i32) -> Address {
    recorded(place_in(of, [east, north]))
}

unsafe extern "win64" fn new_cell(_: Address, _: Address, east: i32, north: i32, of: Address) -> Address {
    cell_object(place_in(of, [east, north]))
}

unsafe extern "win64" fn location_of_cell(cell: Address) -> Address {
    let place = known(cell);
    location_object(scene(|scene| scene.location_at(place)))
}

unsafe extern "win64" fn location_at(of: Address, point: *const [f32; 3]) -> Address {
    let place = Place::Square(world(world_number(of)), square_at(position_at(point).truncate()));
    location_object(scene(|scene| scene.location_at(place)))
}

unsafe extern "win64" fn is_shown(cell: Address) -> bool {
    let place = known(cell);
    scene(|scene| scene.is_shown(place))
}

unsafe extern "win64" fn remove_from(_: Address, who: Address) {
    if who == player() {
        put(who, place::CELL, ptr::null_mut::<c_void>());
        note(Deed::LeaveCell);
    } else {
        note(Deed::LeadAway(key(number_of(who))));
    }
}

unsafe extern "win64" fn set_cell(who: Address, cell: Address) {
    put(who, place::CELL, cell);
}

unsafe extern "win64" fn add_to(cell: Address, who: Address) {
    put(who, place::CELL, cell);
    note(Deed::Enter(known(cell)));
}

unsafe extern "win64" fn load_room(_: Address, cell: Address, _: Address) {
    note(Deed::Load(known(cell)));
}

unsafe extern "win64" fn load_outside(_: Address, _: Address) {
    note(Deed::Load(known(get(player(), place::CELL))));
}

/// The area of a cell or world is that itself here.
unsafe extern "win64" fn enter_zone(of: Address) {
    note(Deed::EnterZone(match place_of(of) {
        Some(place) => Zone::OfCell(place),
        None => Zone::OfWorld(world(world_number(of))),
    }));
}

unsafe extern "win64" fn on_map(of: Address, point: *mut [f32; 3], is_inverse: bool) {
    assert!(!is_inverse);
    // SAFETY: the game passes a point.
    unsafe { *point = (*point).map(|number| number + world_number(of) as f32) };
}

unsafe extern "win64" fn land_height(cell: Address, _: Address, height: *mut f32) -> bool {
    let place = known(cell);
    let Some(land) = scene(|scene| scene.land(place)) else { return false };
    // SAFETY: the game passes a place for a number.
    unsafe { height.write(land) };
    true
}

unsafe extern "win64" fn gather_followers(
    _: Address,
    position: *const [f32; 3],
    heading: f32,
    _: f32,
    cell: Address,
    of: Address,
) {
    let me = player();
    assert_eq!(position_at(position).to_array(), get::<[f32; 3]>(me, place::POSITION));
    assert_eq!(heading, scene(|scene| scene.heading));
    assert_eq!(of, get::<Address>(cell, 0xc8));
    note(Deed::GatherFollowers(known(cell)));
}

// Doors.

unsafe extern "win64" fn world_behind(door: Address) -> Address {
    match scene(|scene| scene.behind(number_of(door))).place {
        Some(Place::Square(world, _)) => world_object(world.id.0),
        Some(Place::Room(_)) | None => ptr::null_mut(),
    }
}

unsafe extern "win64" fn cell_behind(door: Address) -> Address {
    match scene(|scene| scene.behind(number_of(door))).place {
        Some(place @ Place::Room(_)) => cell_object(place),
        Some(Place::Square(..)) | None => ptr::null_mut(),
    }
}

unsafe extern "win64" fn position_behind(door: Address) -> Address {
    part(door, 0x20)
}

unsafe extern "win64" fn preload_world(_: Address, of: Address, east: i32, north: i32) {
    note(Deed::Preload(place_in(of, [east, north])));
}

unsafe extern "win64" fn preload_room(_: Address, cell: Address) {
    // A door that leads nowhere is asked for too.
    if !cell.is_null() {
        note(Deed::Preload(known(cell)));
    }
}

unsafe extern "win64" fn walk_out_of(_: Address, door: Address) {
    note(Deed::WalkOutOf(key(number_of(door))));
}

// The player.

unsafe extern "win64" fn model(_: Address) -> Address {
    let (has_model, model) = state(|state| (state.scene.has_model, address(state.model)));
    if has_model { model } else { ptr::null_mut() }
}

unsafe extern "win64" fn stand_at(me: Address, position: *const [f32; 3], _: bool) {
    let position = position_at(position).to_array();
    put(me, place::POSITION, position);
    state(|state| state.position = position.map(f32::to_bits));
    note(Deed::StandAt(position.into()));
}

unsafe extern "win64" fn heading(_: Address) -> f32 {
    scene(|scene| scene.heading)
}

unsafe extern "win64" fn turn(_: Address, angle: *const [f32; 3]) {
    note(Deed::Turn(position_at(angle)));
}

unsafe extern "win64" fn is_overloaded(_: Address) -> bool {
    scene(|scene| scene.is_overloaded)
}

unsafe extern "win64" fn walking_speed(_: Address) -> f32 {
    scene(|scene| scene.walking_speed)
}

unsafe extern "win64" fn sits(_: Address) -> u32 {
    scene(|scene| if scene.sits { 3 } else { 0 })
}

unsafe extern "win64" fn seat_comes_along(_: Address) -> bool {
    scene(|scene| scene.seat_comes_along)
}

unsafe extern "win64" fn put_weapon_away(_: Address, state: u32) {
    assert_eq!(state, 4);
    note_part("weapon");
}

unsafe extern "win64" fn controller(_: Address) -> Address {
    memory(0x400)
}

unsafe extern "win64" fn settle(_: Address) -> bool {
    scene(|scene| scene.settles)
}

unsafe extern "win64" fn has_seat(_: Address) -> bool {
    scene(|scene| scene.has_seat)
}

unsafe extern "win64" fn sit(_: Address, furniture: Address) {
    note(Deed::Use(key(number_of(furniture))));
}

unsafe extern "win64" fn effects(_: Address) -> Address {
    memory(0x40)
}

unsafe extern "win64" fn end_effects(_: Address, kind: u32) {
    assert_eq!(kind, 0x19, "effects that show a way");
    note(Deed::EndGuides);
}

/// The game asks for the height of water right after it has turned the model.
unsafe extern "win64" fn water_height(_: Address) -> f32 {
    let (has_model, model) = state(|state| (state.scene.has_model, address(state.model)));
    if has_model {
        let axes: [[f32; 4]; 3] = get(model, 0x30);
        assert_eq!(axes[0], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!((axes[1][1], axes[1][2]), (axes[2][2], -axes[2][1]));
        state(|state| state.tilts.push([axes[2][1], axes[1][1]]));
        note(Deed::Tilt(0.0));
    }
    0.0
}

unsafe extern "win64" fn has_no_water(_: Address) -> bool {
    false
}

unsafe extern "win64" fn listen_from(_: Address, ears: *const [f32; 3]) {
    let ears = position_at(ears);
    state(|state| state.ears = ears);
}

unsafe extern "win64" fn listen_to(_: Address, ahead: *const [f32; 3], up: *const [f32; 3]) {
    assert_eq!(position_at(up), Vec3::Z);
    let (ahead, from) = (position_at(ahead), state(|state| state.ears));
    note(Deed::Listen { from, ahead: Vec2::new(ahead.x, ahead.y) });
}

// The screen, saves and events.

unsafe extern "win64" fn difficulty() -> u32 {
    scene(|scene| if scene.is_survival { 6 } else { 2 })
}

fn location_from(object: Address) -> Option<f4_forms::Link<f4_forms::world_location::WorldLocation>> {
    (!object.is_null()).then(|| location(get(object, 0x14)))
}

unsafe extern "win64" fn show_loading(_: Address, of: Address, is_loaded: bool, _: bool) {
    // SAFETY: a byte of the game.
    let is_hidden = unsafe { *(global::NO_SCREEN as *const bool) };
    note(Deed::ShowLoading { location: location_from(of), is_loaded, is_hidden });
}

unsafe extern "win64" fn hide_loading(_: Address, of: Address, stays_dark: bool, seconds: f32) {
    assert_eq!(seconds, -1.0);
    note(Deed::HideLoading { location: location_from(of), stays_dark });
}

unsafe extern "win64" fn queue_save(_: Address, task: u32) {
    assert_eq!(task, 1);
    note(Deed::SaveAtDoor);
}

unsafe extern "win64" fn tell(_: Address, event: *const (u32, bool)) {
    // SAFETY: the game passes an event.
    let (stage, is_seamless) = unsafe { *event };
    let me = player();
    let stages = [Stage::Leaves, Stage::PassesTime, Stage::HasPassedTime, Stage::IsThere, Stage::Arrives];
    note(Deed::Tell { stage: stages[stage as usize], is_seamless });
    let is_on_map = [Stage::PassesTime, Stage::HasPassedTime].contains(&stages[stage as usize]);
    assert_eq!(flag(me, place::MOVES), is_on_map);
    assert_eq!(flag(me, place::TRAVELS), is_on_map);
}

unsafe extern "win64" fn still_waits(_: Address) -> bool {
    let is_first = state(|state| state.did.last() != Some(&Deed::AwaitPackages.into()));
    if is_first {
        note(Deed::AwaitPackages);
    }
    state(|state| {
        let waits = state.waits > 0;
        state.waits = state.waits.saturating_sub(1);
        waits
    })
}

// Time on the way.

fn note_time(name: &'static str, seconds: f32) {
    let same = state(|state| {
        state.did.iter().rev().find_map(|did| match did {
            Did::Deed(Deed::PassTime(seconds)) => Some(*seconds),
            _ => None,
        })
    });
    assert_eq!(same.map(f32::to_bits), Some(seconds.to_bits()));
    note_part(name);
}

unsafe extern "win64" fn pass_time(_: Address, seconds: f32) {
    let me = player();
    assert_eq!(get::<u32>(me, place::REST), seconds as i64 as u32, "the player counts as resting");
    assert!(!flag(me, place::SLEEPS));
    note(Deed::PassTime(seconds));
}

unsafe extern "win64" fn pass_effects(_: Address, seconds: f32) {
    note_time("effects", seconds);
}

unsafe extern "win64" fn pass_clocks(_: Address) {
    note_part("clocks");
}

unsafe extern "win64" fn pass_packages(_: Address, seconds: f32, only_packages: bool) {
    assert!(only_packages);
    note_time("packages", seconds);
}

unsafe extern "win64" fn pass_movement(_: Address, seconds: f32) {
    note_time("movement", seconds);
}

unsafe extern "win64" fn pass_far_away(_: Address, seconds: f32, is_asleep: bool, levels: u32) {
    assert!(is_asleep && levels == 7);
    note_time("far away", seconds);
}

unsafe extern "win64" fn heal(_: Address, seconds: f32) {
    note(Deed::Heal(seconds));
}

// People near, each of whom has a controller in the second field of what the game gets.

unsafe extern "win64" fn mover(who: Address) -> Address {
    let number = number_of(who);
    let is_driven = scene(|scene| scene.people.iter().any(|&(other, is_driven)| other == number && is_driven));
    let (holder, controller) = (memory(0x10), memory(0x400));
    put(controller, 0x08, MANY_USERS);
    put(controller, 0x14, number);
    put(controller, 0x80, is_driven);
    put(holder, 0, controller);
    holder
}

unsafe extern "win64" fn is_driven(controller: Address) -> bool {
    get(controller, 0x80)
}

unsafe extern "win64" fn to_safe_point(who: Address, _: bool) {
    note(Did::Part("safe point", number_of(who)));
}

/// The functions that are replaced.
const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_4204_ba90, message_box as *const c_void),
    (0x1_4204_b1f0, fader as *const c_void),
    (0x1_4204_2160, is_open as *const c_void),
    (0x1_4002_4370, is_on_mount as *const c_void),
    (0x1_40eb_5240, into_jail as *const c_void),
    (0x1_40eb_5900, out_of_jail as *const c_void),
    (0x1_40f0_94e0, nothing as *const c_void),
    (0x1_40ec_4d50, dry as *const c_void),
    (0x1_40eb_aa70, can_fly_to as *const c_void),
    (0x1_40e0_f2c0, mount as *const c_void),
    (0x1_4000_ab60, resolve as *const c_void),
    (0x1_4002_3740, resolve as *const c_void),
    (0x1_4000_ac90, resolve as *const c_void),
    (0x1_4048_1000, linked as *const c_void),
    (0x1_4047_c9a0, is_furniture as *const c_void),
    (0x1_40d7_9b80, reserve as *const c_void),
    (0x1_40d8_12f0, land as *const c_void),
    (0x1_40d5_8140, finish_tasks as *const c_void),
    (0x1_403f_7650, allow_controls as *const c_void),
    (0x1_40d3_c220, end_all as *const c_void),
    (0x1_40e0_eaa0, get_up as *const c_void),
    (0x1_40eb_06b0, difficulty as *const c_void),
    (0x1_40ce_e250, save as *const c_void),
    (0x1_4040_eff0, location_of as *const c_void),
    (0x1_4077_9cf0, itself as *const c_void),
    (0x1_4076_8620, spot_of as *const c_void),
    (0x1_4076_8570, spot_of as *const c_void),
    (0x1_4076_acd0, way_length as *const c_void),
    (0x1_4248_91c0, nothing as *const c_void),
    (0x1_4077_9db0, nothing as *const c_void),
    (0x1_400f_73a0, is_loaded as *const c_void),
    (0x1_403b_1060, north as *const c_void),
    (0x1_403b_1040, east as *const c_void),
    (0x1_400f_f410, are_loaded as *const c_void),
    (0x1_4049_2f70, is_valid as *const c_void),
    (0x1_4049_6360, location_at as *const c_void),
    (0x1_4049_3df0, cell_at as *const c_void),
    (0x1_403a_f4d0, location_of_cell as *const c_void),
    (0x1_400f_b180, show_loading as *const c_void),
    (0x1_400f_68f0, unload as *const c_void),
    (0x1_407f_a780, start_quests as *const c_void),
    (0x1_40ee_c1f0, tell as *const c_void),
    (0x1_4064_da60, update_sky as *const c_void),
    (0x1_4064_d240, blend_sky as *const c_void),
    (0x1_40d6_9d80, nothing as *const c_void),
    (0x1_4040_f290, world_of as *const c_void),
    (0x1_40e7_7e90, nothing as *const c_void),
    (0x1_40e7_5840, has_seat as *const c_void),
    (0x1_40e7_5750, nothing as *const c_void),
    (0x1_40e3_aaf0, forget_greetings as *const c_void),
    (0x1_40f0_3c70, sort as *const c_void),
    (0x1_407f_93c0, find_quests as *const c_void),
    (0x1_40f0_6100, still_waits as *const c_void),
    (0x1_40f0_5d90, nothing as *const c_void),
    (0x1_41ca_3a10, finish_reading as *const c_void),
    (0x1_403b_49a0, nothing as *const c_void),
    (0x1_400e_00d0, world_behind as *const c_void),
    (0x1_400d_ff90, position_behind as *const c_void),
    (0x1_400d_ffb0, cell_behind as *const c_void),
    (0x1_400f_c0d0, preload_world as *const c_void),
    (0x1_400f_c340, preload_room as *const c_void),
    (0x1_4049_3070, nothing as *const c_void),
    (0x1_407f_96d0, update_quests as *const c_void),
    (0x1_4019_1c10, nothing as *const c_void),
    (0x1_403e_1150, nothing as *const c_void),
    (0x1_400f_d050, nothing as *const c_void),
    (0x1_40d6_9c40, nothing as *const c_void),
    (0x1_40f0_5460, show_people as *const c_void),
    (0x1_4064_1000, nothing as *const c_void),
    (0x1_400f_67c0, nothing as *const c_void),
    (0x1_40cf_1220, queue_save as *const c_void),
    (0x1_400f_b360, hide_loading as *const c_void),
    (0x1_40e9_9d90, walk_out_of as *const c_void),
    (0x1_4009_4a10, forget_trespass as *const c_void),
    (0x1_40f0_6120, find_neighbors as *const c_void),
    (0x1_407e_03f0, leave_water as *const c_void),
    (0x1_400f_08f0, nothing as *const c_void),
    (0x1_40d5_41f0, nothing as *const c_void),
    (0x1_40d7_e080, forget_attacks as *const c_void),
    (0x1_40ea_4b10, check_goals as *const c_void),
    // Traveling.
    (0x1_40d8_7240, is_overloaded as *const c_void),
    (0x1_40ec_dba0, end_hindering as *const c_void),
    (0x1_40d8_a3b0, stop_commanding as *const c_void),
    (0x1_40db_80d0, stop_swimming as *const c_void),
    (0x1_40d7_3a00, controller as *const c_void),
    (0x1_40e0_efa0, seat_comes_along as *const c_void),
    (0x1_40d9_7b30, walking_speed as *const c_void),
    (0x1_40d1_d850, pass_time as *const c_void),
    (0x1_40e1_47e0, pass_effects as *const c_void),
    (0x1_40f0_5520, pass_clocks as *const c_void),
    (0x1_40f0_c0d0, pass_packages as *const c_void),
    (0x1_40f0_5030, pass_movement as *const c_void),
    (0x1_40f0_49a0, pass_far_away as *const c_void),
    (0x1_40df_6270, heal as *const c_void),
    (0x1_40df_6370, limbs as *const c_void),
    (0x1_4047_f770, is_owner as *const c_void),
    (0x1_4049_31d0, is_closed_world as *const c_void),
    (0x1_403b_5780, is_closed_cell as *const c_void),
    (0x1_403b_6420, remove_from as *const c_void),
    (0x1_40e0_f600, get_off as *const c_void),
    (0x1_40d6_ddb0, sheath as *const c_void),
    (0x1_40f9_25f0, animations as *const c_void),
    (0x1_40f0_9e60, bring_followers as *const c_void),
    (0x1_40db_5ec0, put_mount_at_marker as *const c_void),
    (0x1_40d7_7c50, warp as *const c_void),
    (0x1_40da_dbf0, mover as *const c_void),
    (0x1_40f2_8da0, is_driven as *const c_void),
    (0x1_40d9_9110, to_safe_point as *const c_void),
    (0x1_40f0_edf0, decide as *const c_void),
    (0x1_40f0_5220, show_changes as *const c_void),
    (0x1_40ef_be80, end_fights as *const c_void),
    (0x1_40e4_6a30, detection as *const c_void),
    // Being put somewhere.
    (0x1_40f4_35a0, nothing as *const c_void),
    (0x1_40f4_3620, release_buttons as *const c_void),
    (0x1_40e0_1170, stop_attack as *const c_void),
    (0x1_427a_e1a0, yes as *const c_void),
    (0x1_40c6_b820, end_effects as *const c_void),
    (0x1_40f0_efd0, forget_sounds as *const c_void),
    (0x1_424d_7f40, nothing as *const c_void),
    (0x1_4012_8cb0, sky as *const c_void),
    (0x1_4049_36d0, on_map as *const c_void),
    (0x1_403b_3400, itself as *const c_void),
    (0x1_4049_3450, itself as *const c_void),
    (0x1_40ec_4e50, enter_zone as *const c_void),
    (0x1_4248_5570, nothing as *const c_void),
    (0x1_40da_8ba0, turn as *const c_void),
    (0x1_41ac_9a70, nothing as *const c_void),
    (0x1_41ac_ce10, listen_from as *const c_void),
    (0x1_41ac_ce40, listen_to as *const c_void),
    (0x1_40d6_9b30, nothing as *const c_void),
    (0x1_40e4_9230, forget_triangle as *const c_void),
    (0x1_4040_f310, set_cell as *const c_void),
    (0x1_400f_7d50, load_room as *const c_void),
    (0x1_400f_7a90, nothing as *const c_void),
    (0x1_400f_8250, load_outside as *const c_void),
    (0x1_4064_d540, reset_weather as *const c_void),
    (0x1_403d_f920, add_to as *const c_void),
    (0x1_400f_9460, nothing as *const c_void),
    (0x1_400f_9360, nothing as *const c_void),
    (0x1_4041_0b80, water_height as *const c_void),
    (0x1_403b_4d90, has_no_water as *const c_void),
    (0x1_4281_01e0, nothing as *const c_void),
    (0x1_403b_4b60, land_height as *const c_void),
    (0x1_40d7_d980, settle as *const c_void),
    (0x1_40d7_b020, update as *const c_void),
    (0x1_40e9_e4d0, camera as *const c_void),
    (0x1_407c_2e00, nothing as *const c_void),
    (0x1_4281_1650, nothing as *const c_void),
    (0x1_40eb_12e0, add_lights as *const c_void),
    (0x1_403b_5280, nothing as *const c_void),
    (0x1_427d_aa70, nothing as *const c_void),
    (0x1_4124_d000, nothing as *const c_void),
    (0x1_400f_d980, nothing as *const c_void),
    (0x1_40d8_52d0, gather_followers as *const c_void),
    // Somewhere outside.
    (0x1_400f_9310, nothing as *const c_void),
    (0x1_400f_9340, nothing as *const c_void),
    (0x1_4006_6950, cell_by_key as *const c_void),
    (0x1_4037_f750, nothing as *const c_void),
    (0x1_4037_f900, nothing as *const c_void),
    (0x1_4049_2560, load_cell as *const c_void),
    (0x1_4011_2a80, new_cell as *const c_void),
    (0x1_403b_30f0, is_shown as *const c_void),
    (0x1_400f_6f50, nothing as *const c_void),
    (0x1_40d5_4490, nothing as *const c_void),
    (0x1_40d5_4510, nothing as *const c_void),
];

unsafe extern "win64" fn sky() -> Address {
    address(state(|state| state.sky))
}

/// Cuts off the player from the rest of the game, until the result is dropped.
pub fn prepare(game: &mut Game) -> Restored {
    Restored::replace(game, STAND_INS)
}

/// How many bytes the game's functions lose at most when they are replaced.
const START: usize = 16;

/// Puts the starts of replaced functions back once a test is over.
pub struct Restored(Vec<(usize, [u8; START])>);

impl Restored {
    pub fn replace(game: &mut Game, functions: &[(usize, *const c_void)]) -> Self {
        // SAFETY: there is code. The stand-ins take the first arguments of the originals, and give a number that fits
        // where the result is used.
        let replace = |&(address, function): &(usize, _)| unsafe {
            let start = (address as *const [u8; START]).read_unaligned();
            game.replace(address, function);
            (address, start)
        };
        Self(functions.iter().map(replace).collect())
    }
}

impl Drop for Restored {
    fn drop(&mut self) {
        for (address, start) in &self.0 {
            // SAFETY: the image is writable, and nothing runs in it.
            unsafe { (*address as *mut [u8; START]).write_unaligned(*start) };
        }
    }
}

/// Lets the game have a world, and makes its player.
pub fn make(game: &Game, made_up: &Scene, waits: u32) -> Address {
    let me = memory(0x1000);
    let (model_object, sky, cells) = (memory(0x200), memory(0x800), memory(0x200));
    state(|state| {
        *state = State {
            scene: made_up.clone(),
            player: me.expose_provenance(),
            model: model_object.expose_provenance(),
            sky: sky.expose_provenance(),
            position: made_up.position.to_array().map(f32::to_bits),
            waits,
            ..State::default()
        };
    });
    set_functions(
        me,
        0,
        &[
            (0x420 / 8, nothing as *const c_void),
            (0x458 / 8, nothing as *const c_void),
            (0x460 / 8, model as *const c_void),
            (0x638 / 8, heading as *const c_void),
            (0x648 / 8, hands as *const c_void),
            (0x650 / 8, stand_at as *const c_void),
            (0x668 / 8, sit as *const c_void),
            (0x950 / 8, show_player as *const c_void),
        ],
    );
    set_functions(me, 0x48, &[(0x20 / 8, nothing as *const c_void)]);
    set_functions(me, 0x110, &[(0x38 / 8, effects as *const c_void)]);
    set_functions(me, 0x128, &[(0x110 / 8, put_weapon_away as *const c_void), (0x120 / 8, sits as *const c_void)]);
    put(me, 0x28, MANY_USERS);
    put(me, place::POSITION, made_up.position.to_array());
    put(me, place::CELL, made_up.place.map_or(ptr::null_mut(), cell_object));
    put(me, 0x300, memory(0x200));
    put(me, 0xb78, u64::from(made_up.has_body));
    put(me, 0xb90, made_up.eye_height);
    put(me, 0xf0, memory(0x40));
    put(me, place::SENTENCE, u32::from(made_up.jail == Some(Jail::Inside)) * 3);
    set_flag(me, place::IS_JAILED, made_up.jail.is_some());
    set_flag(me, place::SAVES_AT_DOOR, made_up.saves_at_door);
    set_flag(me, place::SLEEPS, true);
    set_flag(me, place::CHATTERS, true);
    put(me, place::REST, 77_u32);
    put(me, place::LAST_MOUNT, handle(made_up.last_mount));
    put(me, place::COMMANDED, handle(made_up.commands.then_some(1).map(|_| living(made_up))));
    put(me, 0xc70, 0_usize);
    put_request(part(me, place::QUEUED), made_up.queued.as_ref());
    put_request(part(me, place::AFTER_START), made_up.after_start.as_ref());
    put(cells, 0x98, sky);

    let saves = memory(0x400);
    put(saves, 0x360, u32::from(made_up.is_loading_save) << 1);
    let people = memory(0x400);
    let handles = memory(0x40);
    for (place, &(who, _)) in made_up.people.iter().enumerate() {
        put(handles, 4 * place, handle(Some(who)));
    }
    put(people, 0x40, handles);
    put(people, 0x50, made_up.people.len() as u32);
    // SAFETY: these are variables of the game with these types, and nobody else uses it.
    unsafe {
        game.global::<Address>(global::PLAYER).write(me);
        game.global::<u32>(global::PLAYER_HANDLE).write(handle(Some(900)));
        game.global::<Address>(global::CELLS).write(cells);
        game.global::<Address>(global::SAVES).write(saves);
        game.global::<Address>(global::PEOPLE).write(people);
        game.global::<Address>(global::FIGHTS).write(memory(0x40));
        game.global::<Address>(global::HINDERING_EFFECTS).write(memory(0x40));
        game.global::<usize>(global::SKIPS_LOAD).write(0_usize);
        game.global::<usize>(global::LANDING_KEYWORD).write(0_usize);
        game.global::<bool>(global::SAVES_ON_TRAVEL).write(made_up.saves);
        game.global::<bool>(global::LANDS).write(made_up.lands);
        game.global::<f32>(global::SPEED).write(made_up.speed);
        game.global::<bool>(global::NO_SCREEN).write(false);
    }
    me
}

/// Somebody who is there.
fn living(made_up: &Scene) -> u32 {
    (10..).find(|&number| made_up.is_there(number)).unwrap_or(10)
}

/// Everything that the game did, and how it tilted the model.
pub fn done() -> (Vec<Did>, Vec<[f32; 2]>) {
    note_part("end");
    state(|state| {
        state.did.pop();
        (std::mem::take(&mut state.did), std::mem::take(&mut state.tilts))
    })
}
