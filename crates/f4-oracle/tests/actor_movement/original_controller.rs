//! Controllers of the game, a `bhkCharacterController`, of which the tests make up as much as a function needs.

use std::ffi::c_void;

use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{METER, Pose, Stance};
use glam::{Quat, Vec3, Vec4};

use crate::original::{Body, Columns, World, vector};

/// Where a controller has its fields.
pub mod at {
    pub const FORWARD: usize = 0x140;
    pub const SECONDS: usize = 0x158;
    pub const VELOCITY: usize = 0x160;
    pub const PUSH: usize = 0x180;
    pub const WISH: usize = 0x190;
    pub const CENTER: usize = 0x1a0;
    pub const REST_START: usize = 0x1c0;
    pub const NORMAL: usize = 0x1e0;
    pub const GROUND: usize = 0x270;
    pub const STATES: usize = 0x2b8;
    pub const STANCE: usize = 0x2c0;
    pub const FLAGS: usize = 0x300;
    pub const WANTED: usize = 0x304;
    pub const PUSH_SECONDS: usize = 0x308;
    pub const ACROBATICS: usize = 0x318;
    pub const WATER: usize = 0x320;
    pub const JUMP_HEIGHT: usize = 0x324;
    pub const FALL_START: usize = 0x328;
    pub const FALL_SECONDS: usize = 0x32c;
    pub const GRAVITY: usize = 0x330;
    pub const FLOAT_HEIGHT: usize = 0x344;
    pub const HEIGHT: usize = 0x348;
    pub const STEEPEST: usize = 0x418;
    pub const HIGHER_STEPS: usize = 0x42c;
    pub const RESTS_IN_AIR: usize = 0x43e;
    /// Not a field of the original, which asks a function.
    pub const GAP: usize = 0xf30;
}

/// The bits of [`at::FLAGS`].
pub mod flag {
    pub const NO_GRAVITY_ON_GROUND: u32 = 1 << 1;
    pub const ABOVE_SLOPE: u32 = 1 << 4;
    pub const LANDED: u32 = 1 << 7;
    pub const SUPPORTED: u32 = 1 << 8;
    pub const TOUCHES_GROUND: u32 = 1 << 9;
    pub const CAN_JUMP: u32 = 1 << 10;
    pub const FOLLOWS_BONES: u32 = 1 << 11;
    pub const FOLLOWS_RAGDOLL: u32 = 1 << 12;
    pub const RISES: u32 = 1 << 13;
    pub const LANDS: u32 = 1 << 15;
    pub const SHOULDERS: u32 = 1 << 23;
    pub const AT_SURFACE: u32 = 1 << 31;
}

/// The game's number of a stance. 11 is none.
pub fn stance_number(stance: Option<Stance>) -> u32 {
    match stance {
        Some(Stance::Ground) => 0,
        Some(Stance::Jump) => 1,
        Some(Stance::Air) => 2,
        Some(Stance::Climb) => 3,
        Some(Stance::Fly) => 4,
        Some(Stance::Swim) => 5,
        Some(Stance::Hover) => 6,
        None => 11,
    }
}

/// The stance with a number of the game.
pub fn stance(number: u32) -> Option<Stance> {
    use Stance::{Air, Climb, Fly, Ground, Hover, Jump, Swim};
    [Ground, Jump, Air, Climb, Fly, Swim, Hover].get(number as usize).copied()
}

/// A `bhkWorld` of which there is only what controllers ask for: the world of Havok.
pub fn bhk_world(world: &mut World) -> Box<Memory> {
    const WORLD: usize = 0x60;
    let mut memory = Memory::new();
    memory.set(WORLD, &raw mut *world.memory);
    memory
}

/// The states of all controllers, a `hknpCharacterStateManager`.
pub fn states(game: &Game) -> *const c_void {
    const STATES: usize = 0x38;
    game.havok();
    let mut info = Memory::new();
    // SAFETY: the signature of the constructor of `bhkCharacterControllerCinfo`, which makes the states if it is the first.
    // Nobody destroys it, so that they stay.
    unsafe {
        let create: unsafe extern "win64" fn(*mut Memory, bool, bool) = game.function(0x1_41d9_6170);
        create(&raw mut *info, true, false);
    }
    info.get(STATES)
}

/// What everybody with two legs shares, the `bhkBipedOrientationController`.
pub fn two_legs(game: &Game) -> usize {
    const MAKE: usize = 0x1_41d7_b880;
    const PLACE: usize = 0x1_4654_34b0;
    game.havok();
    // SAFETY: the signature of its `InitSDM`, which makes it if it is not there yet, and the place where the game has it.
    unsafe {
        game.function::<unsafe extern "win64" fn()>(MAKE)();
        *game.global::<usize>(PLACE)
    }
}

/// What an animal has for itself, a `bhkQuadOrientationController`, with its front, its back, its left and its right seen from
/// itself.
pub fn four_legs(game: &Game, ends: [Vec3; 4]) -> Box<Memory> {
    const FUNCTIONS: usize = 0x1_42e9_a8c8;
    const ENDS: usize = 0x50;
    let mut memory = Memory::new();
    memory.set(0, game.global::<c_void>(FUNCTIONS));
    memory.set(ENDS, ends.map(vector));
    memory
}

/// The body of somebody, of which nothing is asked but its form and that only the game moves it.
pub fn own_body(shape: *const c_void) -> Box<Memory> {
    const FLAGS: usize = 0x40;
    const SHAPE: usize = 0x48;
    let mut memory = Memory::new();
    memory.set(FLAGS, Body::DYNAMIC | Body::KEYFRAMED);
    memory.set(SHAPE, shape);
    memory
}

/// A controller whose functions are made up: it stands at a place, and moves as it is told.
pub struct MadeUp {
    pub memory: Box<Memory>,
    functions: Box<[usize; 0x60]>,
}

/// Where a [`MadeUp`] one keeps what its own functions answer, behind all fields of a controller.
mod own {
    pub const POSITION: usize = 0xf00;
    pub const MOVED: usize = 0xf10;
    pub const WORLD: usize = 0xf20;
    pub const PLACE: usize = 0xf40;
    pub const BODY: usize = 0xf80;
}

/// `GetKeepDistanceImpl`
unsafe extern "win64" fn gap(this: *const Memory) -> f32 {
    // SAFETY: only the game calls it, with one of the controllers that are made here.
    unsafe { (*this).get(at::GAP) }
}

/// `GetPositionImpl`
unsafe extern "win64" fn position(this: *const Memory, to: *mut Columns<1>, is_feet: bool) {
    // SAFETY: only the game calls it, with one of the controllers that are made here.
    unsafe {
        let center = if is_feet { Vec4::ZERO } else { (*this).get(at::CENTER) };
        *to = Columns([(*this).get::<Vec4>(own::POSITION) + center]);
    }
}

/// `GetTransformImpl`
unsafe extern "win64" fn place(this: *const Memory, to: *mut Columns<4>) {
    // SAFETY: as above.
    unsafe { *to = (*this).get(own::PLACE) };
}

/// `GetLinearVelocityImpl`
unsafe extern "win64" fn moved(this: *const Memory, to: *mut Columns<1>) {
    // SAFETY: as above.
    unsafe { *to = Columns([(*this).get(own::MOVED)]) };
}

/// `SetLinearVelocityImpl`
unsafe extern "win64" fn set_moved(this: *mut Memory, to: *const Columns<1>) {
    // SAFETY: as above.
    unsafe { (*this).set(own::MOVED, *to) };
}

/// `GetWorldImpl`
unsafe extern "win64" fn world(this: *const Memory) -> usize {
    // SAFETY: as above.
    unsafe { (*this).get(own::WORLD) }
}

/// `GetBodyImpl`
unsafe extern "win64" fn body(this: *const Memory) -> usize {
    // SAFETY: as above.
    unsafe { (*this).get(own::BODY) }
}

impl MadeUp {
    pub fn new(world_of_it: &Memory) -> Self {
        let mut functions = Box::new([0; 0x60]);
        functions[0x188 / 8] = gap as *const c_void as usize;
        functions[0x198 / 8] = position as *const c_void as usize;
        functions[0x1b8 / 8] = place as *const c_void as usize;
        functions[0x1c8 / 8] = moved as *const c_void as usize;
        functions[0x1d0 / 8] = set_moved as *const c_void as usize;
        functions[0x200 / 8] = world as *const c_void as usize;
        functions[0x210 / 8] = body as *const c_void as usize;
        let mut memory = Memory::new();
        memory.set(0, functions.as_ptr());
        memory.set(own::WORLD, world_of_it.address());
        Self { memory, functions }
    }

    pub fn put(&mut self, feet: Vec3, moved: Vec3) {
        self.memory.set(0, self.functions.as_ptr());
        self.memory.set(own::POSITION, vector(feet));
        self.memory.set(own::MOVED, vector(moved));
    }

    pub fn set_body(&mut self, body: &Memory) {
        self.memory.set(own::BODY, body.address());
    }

    /// Turns somebody who is at a place already.
    pub fn turn(&mut self, rotation: Quat) {
        let position = self.memory.get::<Vec4>(own::POSITION).truncate() * METER;
        self.memory.set(own::PLACE, Columns::place(Pose { position, rotation }));
    }

    pub fn moved(&self) -> Vec3 {
        self.memory.get::<Vec4>(own::MOVED).truncate()
    }
}
