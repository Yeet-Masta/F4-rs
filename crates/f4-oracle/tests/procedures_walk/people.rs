//! Actors, and how the game reads them.

use std::{cell::RefCell, ffi::c_void};

use glam::Vec3;

use crate::{
    HOLDERS, THINGS, handle_of,
    memory::{Address, class, get, object, put},
};

/// Where the game has the player, twice.
const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
/// Where an actor has these things.
const TYPE: usize = 0x1a;
const CELL: usize = 0xb8;
pub const POSITION: usize = 0xd0;
const MOVEMENT: usize = 0x128;
const STATE: usize = 0x130;
const PROCESS: usize = 0x300;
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
    pub swims_only: bool,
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
    /// What is left of their way.
    pub way_left: f32,
    /// At which point of it they are.
    pub way_place: f32,
    /// The `BSPathingSolution` that they follow, if any.
    pub way: Address,
}

thread_local! {
    static PEOPLE: RefCell<Vec<Person>> = const { RefCell::new(Vec::new()) };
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

/// Makes the actors of these people, who get the handles from 1.
pub fn build(people: &[Person]) {
    let movement = class(&[(0x20, angles as _), (0x28, speed as _), (0x58, width as _)]);
    let controller = class(&[(0x18, interface as _)]);
    let functions = class(&[(0x7c8, crate::ways::get_up as _)]);
    let things: Vec<_> = people
        .iter()
        .map(|person| {
            let actor = object(SIZE);
            put(actor, 0, functions);
            put(actor, TYPE, 0x41_u8);
            put(actor, HOLDERS, 0x100_u32);
            put(actor, POSITION, person.position.to_array());
            put(actor, SURFACE, person.surface.to_array());
            let cell = object(0x200);
            put(cell, CLOSED, person.cell_is_closed);
            put(cell, 0x10, person.space);
            put(actor, CELL, cell);
            put(actor, MOVEMENT, movement);
            put(actor, STATE, u32::from(person.is_flying) * 2 << 14);
            put(actor, PROCESS, object(0x200));
            let mover = object(0x20);
            put(mover, 0, controller);
            put(mover, 8, 0x100_u32);
            put(mover, 0x10, actor);
            put(actor, CONTROLLER, mover);
            Some(actor)
        })
        .collect();
    THINGS.set(things);
    PEOPLE.set(people.to_vec());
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
    (0x1_40da_dfb0, same as _),
    (0x1_40d7_0650, rotation as _),
    (0x1_4040_f290, world as _),
    (0x1_4049_31d0, is_world_closed as _),
    (0x1_403b_5780, is_cell_closed as _),
    (0x1_40d7_9b00, is_sitting as _),
    (0x1_40d7_19a0, swims_only as _),
    (0x1_40d7_1b30, avoids_roads as _),
    (0x1_40d7_a580, energy as _),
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

unsafe extern "win64" fn same(address: Address) -> Address {
    address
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
    thread_local! {
        /// Objects that only have a table of functions, and whom they belong to.
        static CLASSES: [Address; 2] = {
            let keep = |address: Address, size: usize| {
                let copy = Box::leak(vec![0_u64; size / 8].into_boxed_slice()).as_mut_ptr().expose_provenance();
                for offset in (0..size).step_by(8) {
                    put(copy, offset, get::<u64>(address, offset));
                }
                copy
            };
            [
                keep(class(&[(0x8, crate::warp::put_somewhere as _)]), 0x800),
                keep(
                    class(&[
                        (0x38, follower_way as _),
                        (0x18, follower_place as _),
                        (0x48, follower_left as _),
                        (0xe0, crate::warp::go_on_at as _),
                    ]),
                    0x800,
                ),
            ]
        };
    }
    let index = match name {
        MESSAGES => 0,
        FOLLOWS => 1,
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
fn owner(part: Address) -> Address {
    get(part, 0x10)
}

unsafe extern "win64" fn follower_way(part: Address, found: *mut Address) {
    give_way(of(owner(part), 0, |person| person.way), found);
}

unsafe extern "win64" fn follower_place(part: Address) -> f32 {
    of(owner(part), 0, |person| person.way_place)
}

unsafe extern "win64" fn follower_left(part: Address, left: *mut f32) -> bool {
    // SAFETY: the game passes room for a number.
    unsafe { left.write(of(owner(part), 0, |person| person.way_left)) };
    true
}
