//! Somebody who walks, as the game's helpers ask about them, and what surrounds them.

use std::{cell::RefCell, ffi::c_void};

use f4_core::maths;
use f4_navigation::{
    avoid::{Mover, Size},
    walk::Body,
};
use f4_oracle::game::Game;
use glam::Vec3;

use super::original::{Address, Choices, answer, body, get, object, part, put, set_body, state_with};

/// What a [`Mover`] borrows, and what the game asks beside that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Person {
    pub body: Body,
    pub direction: Vec3,
    pub size: Size,
    pub dodges: bool,
    /// `PathingCell` around them.
    pub cell: usize,
    /// The number of the mesh below them.
    pub mesh: usize,
}

impl Person {
    pub fn any(choices: &mut Choices) -> Self {
        let mut body = choices.body();
        // Nobody can go that fast, and it only matters that there are speeds.
        body.speeds[2] = [0.0, choices.between(40.0, 120.0), choices.between(150.0, 350.0), 500.0];
        body.motion.speed = body.motion.speed.min(400.0);
        let radius = choices.between(8.0, 60.0);
        let size = Size {
            radius,
            path_radius: radius + choices.between(0.0, 10.0),
            width: radius * 2.0,
            length: choices.between(16.0, 120.0),
            height: choices.between(60.0, 200.0),
        };
        let direction = maths::direction(Vec3::new(choices.between(-1.0, 1.0), choices.between(-1.0, 1.0), 0.0));
        Self { body, direction, size, dodges: choices.one_in(2), cell: 0, mesh: 0 }
    }

    pub fn mover(&self, seconds: f32) -> Mover<'_> {
        Mover { body: &self.body, direction: self.direction, size: self.size, seconds }
    }

    /// Answers for them from now on.
    pub fn show(&self) {
        set_body(&self.body);
        PERSON.replace(*self);
    }
}

thread_local! {
    static PERSON: RefCell<Person> = RefCell::default();
}

fn person<R>(ask: impl FnOnce(&Person) -> R) -> R {
    PERSON.with_borrow(ask)
}

/// The cell around the person.
pub fn cell() -> usize {
    person(|person| person.cell)
}

/// The number of the one whose helpers run.
pub const ME: u32 = 7;
/// Where a `BSPathingLocation` has its mesh and its cell.
const MESH: usize = 0x10;
pub const CELL: usize = 0x20;

mod state {
    use super::*;

    pub unsafe extern "win64" fn number(_: Address) -> u32 {
        ME
    }

    pub unsafe extern "win64" fn location(_: Address, place: Address) {
        put(place, 0, body(|body| body.position));
        put(place, MESH, person(|person| person.mesh));
        put(place, CELL, person(|person| person.cell));
    }

    pub unsafe extern "win64" fn radius(_: Address) -> f32 {
        person(|person| person.size.radius)
    }

    pub unsafe extern "win64" fn width(_: Address) -> f32 {
        person(|person| person.size.width)
    }

    pub unsafe extern "win64" fn length(_: Address) -> f32 {
        person(|person| person.size.length)
    }

    pub unsafe extern "win64" fn height(_: Address) -> f32 {
        person(|person| person.size.height)
    }

    pub unsafe extern "win64" fn path_radius(_: Address) -> f32 {
        person(|person| person.size.path_radius)
    }

    pub unsafe extern "win64" fn kind(_: Address) -> u32 {
        0
    }

    pub unsafe extern "win64" fn dodges(_: Address) -> bool {
        person(|person| person.dodges)
    }
}

/// `IMovementState` of the person.
pub fn state() -> Address {
    object(&state_with(&[
        (1, state::number as *const c_void),
        (2, state::location as *const c_void),
        (11, state::radius as *const c_void),
        (12, state::width as *const c_void),
        (13, state::length as *const c_void),
        (14, state::height as *const c_void),
        (17, state::path_radius as *const c_void),
        (21, state::kind as *const c_void),
        (22, state::dodges as *const c_void),
    ]))
}

/// Takes the place of the game's `IMovementState::GetDirectionVector`, whose sines are a little different.
pub unsafe extern "win64" fn direction(_: Address, place: Address, _: bool) {
    // SAFETY: the game passes a place for a vector that is aligned in memory.
    unsafe { answer(place, person(|person| person.direction).to_array()) };
}

/// Takes the place of `BSPathingLocation` from a position and a place close to it, which asks for cells and meshes.
pub unsafe extern "win64" fn location(place: Address, position: *const Vec3, near: Address) -> Address {
    (0..0x30).step_by(8).for_each(|offset| put(place, offset, get::<usize>(near, offset)));
    // SAFETY: the game passes a position.
    put(place, 0, unsafe { position.read() });
    place
}

/// Stand-ins that the game calls instead of its own functions, as long as this lives: other tests need the originals.
pub struct StandIns {
    /// The start of each function, which a jump to the stand-in covers.
    originals: Vec<(usize, [u8; Self::JUMP])>,
}

impl StandIns {
    /// The size of such a jump.
    const JUMP: usize = 12;

    /// Takes the addresses of the originals and what stands in for them, with the same signatures.
    pub fn new(game: &mut Game, functions: &[&[(usize, *const c_void)]]) -> Self {
        let replace = |&(address, function): &(usize, *const c_void)| {
            // SAFETY: the game has a function there.
            let start = unsafe { *game.global::<[u8; Self::JUMP]>(address) };
            // SAFETY: the signatures are the same, as far as the stand-ins look at their arguments.
            unsafe { game.replace(address, function) };
            (address, start)
        };
        Self { originals: functions.iter().copied().flatten().map(replace).collect() }
    }
}

impl Drop for StandIns {
    fn drop(&mut self) {
        for (address, start) in &self.originals {
            // SAFETY: the test that made this still has the game for itself.
            unsafe { (*address as *mut [u8; Self::JUMP]).write(*start) };
        }
    }
}

/// Where the game has the names of what a controller can have.
pub mod names {
    pub const PATH: usize = 0x1_4659_48e0;
    pub const PATH_STATE: usize = 0x1_4659_4838;
    pub const MOVEMENT: usize = 0x1_4659_4b18;
    pub const PLANNER: usize = 0x1_4659_4c48;
    pub const MESSAGES: usize = 0x1_4659_46a0;
}

/// An empty `BSTObjectArena`.
pub fn arena(arena: Address) {
    /// Where it has its first page, and the place where the next one will be noted.
    const FIRST: usize = 8;
    const TAIL: usize = 0x10;
    put(arena, FIRST, 0_usize);
    put(arena, TAIL, part(arena, FIRST));
}

/// The items of an arena, in pages that have room for this many bytes of them.
pub fn in_arena(arena: Address, size: usize, page: usize) -> Vec<Address> {
    const FIRST: usize = 8;
    const COUNT: usize = 0x38;
    let count = get::<u32>(arena, COUNT) as usize;
    let mut current = get::<Address>(arena, FIRST);
    let in_page = page / size;
    let mut items = Vec::new();
    while items.len() < count {
        let left = (count - items.len()).min(in_page);
        items.extend((0..left).map(|number| part(current, number * size)));
        current = get(current, page);
    }
    items
}
