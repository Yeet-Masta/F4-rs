//! Actors, and how the game reads them.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_forms::movement::Speeds;
use f4_navigation::walk::{Body, Motion};
use glam::Vec3;

use crate::{
    HOLDERS, THINGS, handle_of,
    memory::{Address, class, get, object, put},
};

/// Where the game has the player, twice.
const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
/// Where an actor has these things.
const FLAGS: usize = 0x10;
const NUMBER: usize = 0x14;
const TYPE: usize = 0x1a;
const CELL: usize = 0xb8;
const ANGLES: usize = 0xc0;
pub const POSITION: usize = 0xd0;
const EXTRA: usize = 0x100;
pub const MOVEMENT: usize = 0x128;
pub const STATE: usize = 0x130;
const MORE_FLAGS: usize = 0x2d0;
pub const PROCESS: usize = 0x300;
/// Where a cell has the flags of its record.
const CELL_FLAGS: usize = 0x40;
const CONTROLLER: usize = 0x318;
/// What follows an actor here. The game has nothing of its own there.
const SURFACE: usize = 0x4a0;
const SIZE: usize = 0x4c0;
/// Where a cell has a flag here.
const CLOSED: usize = 0x1f0;

/// Somebody, as far as the game and our code ask about them.
#[derive(Clone, Debug, Default)]
pub struct Person {
    pub position: Vec3,
    /// The number of the [space](crate::places::space) that they are in.
    pub space: i32,
    /// Whether they are on furniture, or on the way to it.
    pub is_sitting: bool,
    /// How far they are with furniture, as the game numbers it. 0 is not at all.
    pub sitting: u32,
    pub swims_only: bool,
    pub floats: bool,
    pub has_model: bool,
    pub avoids_roads: bool,
    pub energy: u8,
    /// The position at the surface of the water.
    pub surface: Vec3,
    pub angles: Vec3,
    /// How fast they want to go.
    pub speed: f32,
    pub radius: f32,
    pub width: f32,
    pub float_height: f32,
    pub water: Option<f32>,
    pub is_in_air: bool,
    pub is_flying: bool,
    pub is_indoors: bool,
    /// Whether companions are not put into their cell, or their world.
    pub cell_is_closed: bool,
    pub world_is_closed: bool,
    /// Whether this is a thing, and nobody at all.
    pub is_thing: bool,
    /// Whether they are not in the world any more.
    pub is_gone: bool,
    /// Which way they move, seen from the body, and how fast they turn.
    pub direction: f32,
    pub turn: Vec3,
    pub speeds: Speeds,
    /// Whether they really get ahead, and whether they stop.
    pub is_moving: bool,
    pub is_stopping: bool,
    pub is_sprinting: bool,
    /// The bits for how they move.
    pub movement: u16,
    pub can_run: bool,
    pub sneaks: bool,
    pub scale: f32,
    pub height: f32,
    /// How much room there is around them, and how much they need on a way.
    pub room: f32,
    pub path_radius: f32,
    pub acceleration: f32,
    pub stop_distance: f32,
    pub swims: bool,
    pub is_under_water: bool,
    pub is_dead: bool,
    pub is_disabled: bool,
    pub is_deleted: bool,
    pub is_carried: bool,
    /// Whether others have to leave their cell.
    pub cell_is_private: bool,
    /// Whether they have the other one among those who follow them.
    pub leads: bool,
    /// Where their way ends, if they have one.
    pub way_end: Option<Vec3>,
    /// What is left of their way.
    pub way_left: f32,
    /// At which point of it they are.
    pub way_place: f32,
    /// The `BSPathingSolution` that they follow, if any.
    pub way: Address,
}

thread_local! {
    static PEOPLE: RefCell<Vec<Person>> = const { RefCell::new(Vec::new()) };
    pub static IS_NEAR: Cell<bool> = const { Cell::new(true) };
    /// How closely the game looks at somebody, if that is not only one of two.
    pub static LEVEL: Cell<Option<u32>> = const { Cell::new(None) };
}

/// The one whose actor, movement or other part is at an address.
fn of<R>(address: Address, offset: usize, answer: impl FnOnce(&Person) -> R) -> R {
    let handle = handle_of(address - offset);
    PEOPLE.with_borrow(|people| match people.get((handle as usize).wrapping_sub(1)) {
        Some(person) => answer(person),
        None => {
            eprintln!("the game asks about nobody at {address:#x}");
            std::process::abort()
        }
    })
}

impl Person {
    /// How they stand and move, as our code sees it.
    pub fn body(&self) -> Body {
        let turned = if self.speed >= 5.0 { self.direction } else { 0.0 };
        Body {
            position: self.position,
            angles: self.angles,
            motion: Motion { direction: Vec3::new(0.0, 0.0, self.angles.z + turned), speed: self.speed },
            turn: self.turn,
            speeds: self.speeds,
            is_sprinting: self.is_sprinting,
            ..Body::default()
        }
    }
}

/// Makes the actors of these people, who get the handles from 1.
pub fn build(people: &[Person]) {
    let movement = class(&[
        (0x20, angles as _),
        (0x28, speed as _),
        (0x40, turn as _),
        (0x48, direction as _),
        (0x50, speeds as _),
        (0x58, width as _),
        (0x118, set_sitting as _),
        (0x120, sitting as _),
        (0xe0, stop_distance as _),
        (0xf8, is_sprinting as _),
    ]);
    let controller = class(&[(0x18, interface as _)]);
    let functions = class(&[
        (0x338, room as _),
        (0x600, is_dead as _),
        (0x638, heading as _),
        (0x7c8, crate::ways::get_up as _),
        (0x7f0, is_player as _),
        (0x2d0, floats as _),
        (0x460, model as _),
        (0x668, crate::start::sit_at_once as _),
    ]);
    let mut cells = Vec::new();
    let things: Vec<_> = people
        .iter()
        .zip(1_u32..)
        .map(|(person, number)| {
            let actor = object(SIZE);
            put(actor, 0, functions);
            put(actor, TYPE, if person.is_thing { 0x31_u8 } else { 0x41 });
            put(actor, FLAGS, u32::from(person.is_deleted) << 5 | u32::from(person.is_disabled) << 11);
            put(actor, MORE_FLAGS, u32::from(person.is_under_water) << 18);
            put(actor, EXTRA, actor);
            put(actor, NUMBER, number);
            put(actor, HOLDERS, 0x100_u32);
            put(actor, ANGLES, person.angles.to_array());
            put(actor, POSITION, person.position.to_array());
            put(actor, SURFACE, person.surface.to_array());
            let cell = match cells.iter().find(|&&(space, _)| space == person.space) {
                Some(&(_, cell)) => cell,
                None => {
                    let cell = object(0x200);
                    cells.push((person.space, cell));
                    cell
                }
            };
            put(cell, CLOSED, person.cell_is_closed);
            put(cell, 0x10, person.space);
            put(cell, CELL_FLAGS, u16::from(person.space > 0) | u16::from(person.cell_is_private) << 9);
            put(actor, CELL, cell);
            put(actor, MOVEMENT, movement);
            put(actor, STATE, (u32::from(person.is_flying) * 2) << 14 | u32::from(person.movement));
            put(actor, PROCESS, object(0x200));
            let mover = object(0x20);
            put(mover, 0, controller);
            put(mover, 8, 0x100_u32);
            put(mover, 0x10, actor);
            put(actor, CONTROLLER, mover);
            (!person.is_gone).then_some(actor)
        })
        .collect();
    THINGS.set(things);
    PEOPLE.set(people.to_vec());
}

/// What is true of somebody.
pub fn get_person(actor: Address) -> Person {
    of(actor, 0, Person::clone)
}

/// Makes somebody the player.
pub fn set_player(game: &f4_oracle::game::Game, actor: Address) {
    for player in PLAYERS {
        // SAFETY: the game has the player there.
        unsafe { *game.global(player) = actor };
    }
}

/// What replaces functions of the game.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40d7_04e0, surface as _),
    (0x1_4041_0b80, water as _),
    (0x1_4040_f230, is_indoors as _),
    (0x1_40da_8ad0, is_in_air as _),
    (0x1_40d8_64d0, radius as _),
    (0x1_40d8_6820, float_height as _),
    (0x1_40da_e910, way as _),
    (0x1_4002_4370, no as _),
    (0x1_40e0_f2c0, no_mount as _),
    (0x1_40d7_0650, rotation as _),
    (0x1_4040_f290, world as _),
    (0x1_4049_31d0, is_world_closed as _),
    (0x1_403b_5780, is_cell_closed as _),
    (0x1_40d7_9b00, is_sitting as _),
    (0x1_40d7_19a0, swims_only as _),
    (0x1_40d7_1b30, avoids_roads as _),
    (0x1_40d7_a580, energy as _),
    (0x1_40d7_19e0, swims as _),
    (0x1_40d7_2600, swims as _),
    (0x1_40db_86e0, is_moving as _),
    (0x1_40da_f820, is_stopping as _),
    (0x1_40d7_2380, can_run as _),
    (0x1_4002_43e0, sneaks as _),
    (0x1_403f_8540, scale as _),
    (0x1_40d8_66a0, height as _),
    (0x1_40d8_6500, path_radius as _),
    (0x1_40d8_7570, acceleration as _),
    (0x1_40d8_75a0, one as _),
    (0x1_40d8_75d0, one as _),
    (0x1_40db_8920, level as _),
    (0x1_4008_b660, holder as _),
];

/// A world has no object here, see [`crate::places::space_of_game`].
unsafe extern "win64" fn world(actor: Address) -> Address {
    of(actor, 0, |person| match person.space {
        ..0 => person.space.unsigned_abs() as usize * 2 + usize::from(person.world_is_closed),
        _ => 0,
    })
}

/// The number of the space that somebody is in.
pub fn space(actor: Address) -> i32 {
    of(actor, 0, |person| person.space)
}

unsafe extern "win64" fn is_world_closed(world: Address) -> bool {
    world % 2 == 1
}

unsafe extern "win64" fn is_cell_closed(cell: Address) -> bool {
    get(cell, CLOSED)
}

unsafe extern "win64" fn no(_: Address) -> bool {
    false
}

unsafe extern "win64" fn no_mount(_: Address, mount: *mut Address) -> bool {
    // SAFETY: the game passes room for a pointer.
    unsafe { mount.write(0) };
    false
}

unsafe extern "win64" fn angles(movement: Address, angles: *mut [f32; 3]) {
    // SAFETY: the game passes room for them.
    unsafe { angles.write(of(movement, MOVEMENT, |person| person.angles.to_array())) };
}

unsafe extern "win64" fn rotation(actor: Address, angles: *mut [f32; 3]) {
    // SAFETY: as above.
    unsafe { angles.write(of(actor, 0, |person| person.angles.to_array())) };
}

unsafe extern "win64" fn speed(movement: Address) -> f32 {
    of(movement, MOVEMENT, |person| person.speed)
}

unsafe extern "win64" fn width(movement: Address) -> f32 {
    of(movement, MOVEMENT, |person| person.width)
}

unsafe extern "win64" fn surface(actor: Address) -> Address {
    actor + SURFACE
}

unsafe extern "win64" fn water(actor: Address) -> f32 {
    of(actor, 0, |person| person.water.unwrap_or(f32::MIN))
}

unsafe extern "win64" fn is_indoors(actor: Address) -> bool {
    of(actor, 0, |person| person.is_indoors)
}

unsafe extern "win64" fn is_in_air(actor: Address) -> bool {
    of(actor, 0, |person| person.is_in_air)
}

macro_rules! of_actor {
    ($($name:ident -> $type:ty;)*) => {$(
        unsafe extern "win64" fn $name(actor: Address) -> $type {
            of(actor, 0, |person| person.$name)
        }
    )*};
}
of_actor! {
    room -> f32;
    swims -> bool;
    is_moving -> bool;
    is_stopping -> bool;
    can_run -> bool;
    sneaks -> bool;
    scale -> f32;
    height -> f32;
    path_radius -> f32;
    acceleration -> f32;
}

unsafe extern "win64" fn one(_: Address) -> f32 {
    1.0
}

unsafe extern "win64" fn is_dead(actor: Address, _: bool) -> bool {
    of(actor, 0, |person| person.is_dead)
}

unsafe extern "win64" fn floats(actor: Address) -> bool {
    of(actor, 0, |person| person.floats)
}

unsafe extern "win64" fn model(actor: Address) -> Address {
    of(actor, 0, |person| person.has_model.into())
}

unsafe extern "win64" fn heading(actor: Address) -> f32 {
    of(actor, 0, |person| person.angles.z)
}

unsafe extern "win64" fn is_player(actor: Address) -> bool {
    get::<Address>(PLAYERS[0], 0) == actor
}

/// Whether somebody is near the player: 0, or somewhere else: 2.
unsafe extern "win64" fn level(_: Address) -> u32 {
    LEVEL.get().unwrap_or(if IS_NEAR.get() { 0 } else { 2 })
}

/// Stands for `ExtraDataList::GetContainerReferenceHandle`. Everybody is carried by the first person.
unsafe extern "win64" fn holder(extra: Address, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { handle.write(u32::from(of(extra, 0, |person| person.is_carried))) };
    handle
}

unsafe extern "win64" fn turn(movement: Address, turn: *mut [f32; 3]) {
    // SAFETY: the game passes room for it.
    unsafe { turn.write(of(movement, MOVEMENT, |person| person.turn.to_array())) };
}

unsafe extern "win64" fn direction(movement: Address, angles: *mut [f32; 3]) {
    // SAFETY: as above.
    unsafe { angles.write([0.0, 0.0, of(movement, MOVEMENT, |person| person.direction)]) };
}

unsafe extern "win64" fn speeds(movement: Address, speeds: *mut Speeds) -> bool {
    // SAFETY: as above.
    unsafe { speeds.write(of(movement, MOVEMENT, |person| person.speeds)) };
    true
}

unsafe extern "win64" fn stop_distance(movement: Address, _: f32, distance: *mut f32) {
    // SAFETY: as above.
    unsafe { distance.write(of(movement, MOVEMENT, |person| person.stop_distance)) };
}

unsafe extern "win64" fn sitting(movement: Address) -> u32 {
    of(movement, MOVEMENT, |person| person.sitting)
}

unsafe extern "win64" fn set_sitting(_: Address, state: u32) {
    crate::events::did("sits", [state as f32]);
}

unsafe extern "win64" fn is_sprinting(movement: Address) -> bool {
    of(movement, MOVEMENT, |person| person.is_sprinting)
}

unsafe extern "win64" fn is_sitting(actor: Address, _: bool) -> bool {
    of(actor, 0, |person| person.is_sitting)
}

unsafe extern "win64" fn swims_only(actor: Address) -> bool {
    of(actor, 0, |person| person.swims_only)
}

unsafe extern "win64" fn avoids_roads(actor: Address) -> bool {
    of(actor, 0, |person| person.avoids_roads)
}

unsafe extern "win64" fn energy(actor: Address) -> u32 {
    of(actor, 0, |person| person.energy.into())
}

unsafe extern "win64" fn radius(actor: Address) -> f32 {
    of(actor, 0, |person| person.radius)
}

unsafe extern "win64" fn float_height(actor: Address) -> f32 {
    of(actor, 0, |person| person.float_height)
}

fn give_way(way: Address, found: *mut Address) {
    if way != 0 {
        put(way, 0, 0x100_u32);
    }
    // SAFETY: the game passes room for a pointer.
    unsafe { found.write(way) };
}

unsafe extern "win64" fn way(actor: Address, found: *mut Address) {
    give_way(of(actor, 0, |person| person.way), found);
}

/// Stands for the function of a controller that gives what moves somebody.
unsafe extern "win64" fn interface(controller: Address, name: Address) -> Address {
    /// The names of what takes messages, and of what follows a way.
    const MESSAGES: usize = 0x1_4659_46a0;
    const FOLLOWS: usize = 0x1_4659_48e0;
    const GOALS: usize = 0x1_4659_4830;
    thread_local! {
        /// Objects that only have a table of functions, and whom they belong to.
        static CLASSES: [Address; 3] = {
            let keep = |address: Address, size: usize| {
                let copy = Box::leak(vec![0_u64; size / 8].into_boxed_slice()).as_mut_ptr().expose_provenance();
                for offset in (0..size).step_by(8) {
                    put(copy, offset, get::<u64>(address, offset));
                }
                copy
            };
            [
                keep(class(&[(0x8, crate::warp::put_somewhere as _)]), 0x800),
                keep(class(&[(0x18, crate::ways::change_to as _)]), 0x900),
                keep(
                    class(&[
                        (0x38, follower_way as _),
                        (0x18, follower_place as _),
                        (0x48, follower_left as _),
                        (0xe0, crate::warp::go_on_at as _),
                        (0x40, follower_end as _),
                        (0x70, crate::follow::after as _),
                        (0x80, crate::follow::closest as _),
                    ]),
                    0x800,
                ),
            ]
        };
    }
    let index = match name {
        MESSAGES => 0,
        GOALS => 1,
        FOLLOWS => 2,
        _ => {
            eprintln!("the game asks for the part {name:#x} of a controller");
            std::process::abort()
        }
    };
    let part = object(0x20);
    put(part, 0, CLASSES.with(|classes| classes[index]));
    put(part, 0x10, get::<Address>(controller, 0x10));
    part
}

/// The actor to which a part of a controller belongs.
pub fn owner(part: Address) -> Address {
    get(part, 0x10)
}

unsafe extern "win64" fn follower_way(part: Address, found: *mut Address) {
    give_way(of(owner(part), 0, |person| person.way), found);
}

unsafe extern "win64" fn follower_place(part: Address) -> f32 {
    of(owner(part), 0, |person| person.way_place)
}

/// Nobody has a way with a length that is below 0.
unsafe extern "win64" fn follower_left(part: Address, left: *mut f32) -> bool {
    let length = of(owner(part), 0, |person| person.way_left);
    if length >= 0.0 {
        // SAFETY: the game passes room for a number.
        unsafe { left.write(length) };
    }
    length >= 0.0
}

unsafe extern "win64" fn follower_end(part: Address, end: *mut [f32; 3], radius: *mut f32) -> bool {
    let Some(way_end) = of(owner(part), 0, |person| person.way_end) else { return false };
    // SAFETY: the game passes room for both.
    unsafe {
        end.write(way_end.to_array());
        radius.write(1.0);
    }
    true
}
