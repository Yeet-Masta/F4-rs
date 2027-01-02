//! The two kinds of walkers of the game's own Havok.

use std::{ffi::c_void, ptr};

use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{Shape, engine::walker};
use glam::{Quat, Vec3, Vec4};

use crate::{
    original::{Columns, Number, World, rotation, vector},
    theirs,
};

/// A `hknpAllHitsCollector` without hits.
fn collector(game: &Game) -> Box<Memory> {
    const FUNCTIONS: usize = 0x1_42c4_cec8;
    const LIMIT: usize = 0x10;
    const HITS: usize = 0x20;
    const CAPACITY: usize = 0x2c;
    const FIRST: usize = 0x30;
    /// Ten items that are in the object itself, and are not freed.
    const TEN_INSIDE: u32 = 1 << 31 | 10;

    game.havok();
    let mut memory = Memory::new();
    memory.set(0, FUNCTIONS);
    memory.set(LIMIT, [f32::MAX; 4]);
    memory.set(HITS, memory.address() + FIRST);
    memory.set(CAPACITY, TEN_INSIDE);
    memory
}

/// A `hkStepInfo`.
#[repr(C)]
struct StepInfo {
    start: f32,
    end: f32,
    seconds: f32,
    steps_a_second: f32,
}

static STEP: StepInfo =
    StepInfo { start: 0.0, end: theirs::SECONDS, seconds: theirs::SECONDS, steps_a_second: 1.0 / theirs::SECONDS };

/// What the game says about what somebody stands on, a `hknpCharacterSurfaceInfo`.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(16))]
pub struct Ground {
    pub is_loose: u8,
    /// 0 in the air, 1 if it slides, and 2 if it stands.
    pub hold: u8,
    pub gap: f32,
    pub normal: Vec4,
    pub velocity: Vec4,
}

impl From<Ground> for walker::Ground {
    fn from(ground: Ground) -> Self {
        Self {
            hold: [walker::Hold::None, walker::Hold::Slides, walker::Hold::Stands][usize::from(ground.hold)],
            normal: ground.normal.truncate(),
            velocity: ground.velocity.truncate(),
            gap: ground.gap,
            is_loose: ground.is_loose != 0,
        }
    }
}

/// The number of the quality of people with real bodies.
pub const OF_PEOPLE: u8 = 16;

/// Lets contacts of people with real bodies be smoothed, as `bhkWorld::Init` does: their quality is that of fast things that
/// look for their neighbors, and smoothing by their motion on top of it.
pub fn with_quality_of_people(world: &mut World) {
    const LIBRARY: usize = 0x5d8;
    const QUALITIES: usize = 0x20;
    /// The size of a `hknpBodyQuality`, and where it has what it asks for.
    const SIZE: usize = 0x10;
    const REQUESTED: usize = 0x08;
    const OF_FAST_THINGS: usize = 9;
    const SMOOTH: u32 = 0x180;
    let library: *mut u8 = world.memory.get(LIBRARY);
    // SAFETY: the library is a list of 32 qualities. Nothing else uses it while the world is borrowed.
    unsafe {
        let qualities = library.add(QUALITIES);
        let people = qualities.add(usize::from(OF_PEOPLE) * SIZE);
        ptr::copy_nonoverlapping(qualities.add(OF_FAST_THINGS * SIZE), people, SIZE);
        *people.add(REQUESTED).cast::<u32>() |= SMOOTH;
    }
}

/// A `hknpCharacterProxy::Contact`.
#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
pub struct Contact {
    pub point: Vec4,
    pub normal: Vec4,
    pub distance: f32,
    pub fraction: f32,
    pub body: Number,
    pub piece: u32,
    pub own_piece: u32,
    pub filter: u32,
}

const _: () = assert!(size_of::<Ground>() == 48 && size_of::<Contact>() == 64);

/// Makes a shape as the game has it: balls, capsules and blocks around the origin. Lengths are in meters.
pub fn shape(game: &Game, shape: &Shape) -> *const c_void {
    let scale = game.havok().scale();
    // SAFETY: the signatures of `createSphereShape` and `createCapsuleShape`, whose shapes are never freed.
    unsafe {
        match *shape {
            Shape::Sphere { center, radius } => {
                let center = vector(center * scale);
                let create: unsafe extern "win64" fn(*const Columns<1>, f32) -> *const c_void =
                    game.function(0x1_4157_8260);
                create(&raw const center, radius * scale)
            }
            Shape::Capsule { ends, radius } => {
                let ends = ends.map(|end| vector(end * scale));
                let create: unsafe extern "win64" fn(*const Columns<1>, *const Columns<1>, f32) -> *const c_void =
                    game.function(0x1_4165_83f0);
                create(&raw const ends[0], &raw const ends[1], radius * scale)
            }
            _ => unimplemented!("only balls and capsules walk in these tests"),
        }
    }
}

/// How a pushed shape begins.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub position: Vec3,
    pub rotation: Quat,
    pub filter: u32,
    pub sticking: f32,
    pub sliding: f32,
    pub steepest: f32,
    pub strength: f32,
    pub mass: f32,
}

/// A `hknpCharacterProxy`.
pub struct ShapeWalker<'a> {
    game: &'a Game,
    memory: Box<Memory>,
}

impl<'a> ShapeWalker<'a> {
    const TOUCHES: usize = 0x10;
    const POSITION: usize = 0x70;
    const VELOCITY: usize = 0xa0;

    /// Puts somebody into a world, who has no body there.
    pub fn new(world: &mut World<'a>, shape: *const c_void, settings: &Settings) -> Self {
        let game = world.game;
        let [mut info, mut memory] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of `hknpCharacterProxyCinfo`, whose fields are set at their places, and
        // of `hknpCharacterProxy`. Both objects are smaller than their places.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41dc_6ce0)(&raw mut *info);
            info.set(0x10, vector(settings.position));
            info.set(0x20, rotation(settings.rotation));
            info.set(0x40, settings.sliding);
            info.set(0x44, settings.sticking);
            info.set(0x50, vector(Vec3::Z));
            info.set(0x60, shape);
            info.set(0x70, &raw mut *world.memory);
            info.set(0x78, settings.filter);
            info.set(0x8c, settings.strength);
            info.set(0x90, settings.mass);
            info.set(0x94, settings.steepest);
            let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_41a6_c310);
            create(&raw mut *memory, &raw const *info);
        }
        Self { game, memory }
    }

    pub fn position(&self) -> Vec3 {
        self.memory.get::<Vec4>(Self::POSITION).truncate()
    }

    pub fn velocity(&self) -> Vec3 {
        self.memory.get::<Vec4>(Self::VELOCITY).truncate()
    }

    pub fn set_velocity(&mut self, velocity: Vec3) {
        self.memory.set(Self::VELOCITY, vector(velocity));
    }

    pub fn touches(&self) -> Vec<Contact> {
        // SAFETY: it has a list of its contacts here.
        unsafe { crate::original::list((&raw const *self.memory).cast(), Self::TOUCHES).to_vec() }
    }

    /// The triggers that it is in, each as a body, a piece and a mark.
    pub fn triggers(&self) -> Vec<[u32; 3]> {
        const TRIGGERS: usize = 0x110;
        // SAFETY: it has a list of them here.
        unsafe { crate::original::list((&raw const *self.memory).cast(), TRIGGERS).to_vec() }
    }

    /// `integrateWithCollectors`, which pushes at once what is in the way.
    pub fn step(&mut self) {
        self.integrate(std::ptr::null_mut());
    }

    /// The same, but what is in the way is only pushed at the end, by `applyDeferredUpdates`. In a frame, the game does it
    /// like that.
    pub fn step_and_push_later(&mut self) {
        /// A list of Havok without room, which it allocates and nobody frees.
        const EMPTY: (usize, u32, u32) = (0, 0, 1 << 31);
        let mut pushes = EMPTY;
        self.integrate((&raw mut pushes).cast());
        // SAFETY: its signature, with the list that was just filled.
        unsafe {
            let apply: unsafe extern "win64" fn(*mut Memory, *const c_void) = self.game.function(0x1_41a6_dfc0);
            apply(&raw mut *self.memory, (&raw const pushes).cast());
        }
    }

    fn integrate(&mut self, pushes: *mut c_void) {
        let gravity = vector(self.game.havok().gravity());
        let [mut ahead, mut around] = [(); 2].map(|()| collector(self.game));
        type Integrate = unsafe extern "win64" fn(
            *mut Memory,
            *const StepInfo,
            *const Columns<1>,
            *mut Memory,
            *mut Memory,
            *mut c_void,
        );
        // SAFETY: its signature.
        unsafe {
            let integrate: Integrate = self.game.function(0x1_41a6_d0f0);
            integrate(
                &raw mut *self.memory,
                &raw const STEP,
                &raw const gravity,
                &raw mut *ahead,
                &raw mut *around,
                pushes,
            );
        }
    }

    /// `checkSupportWithCollector`
    pub fn ground(&mut self, down: Vec3) -> Ground {
        let (down, mut ground) = (vector(down), Ground::default());
        let mut around = collector(self.game);
        // SAFETY: its signature.
        unsafe {
            let check: unsafe extern "win64" fn(*mut Memory, *const Columns<1>, *mut Ground, *mut Memory) =
                self.game.function(0x1_41a6_c890);
            check(&raw mut *self.memory, &raw const down, &raw mut ground, &raw mut *around);
        }
        ground
    }
}

impl Drop for ShapeWalker<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of its destructor, which leaves its own memory alone.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41a6_c670)(&raw mut *self.memory) };
    }
}

/// How a real body begins.
#[derive(Clone, Copy, Debug)]
pub struct BodySettings {
    pub position: Vec3,
    pub filter: u32,
    pub friction: f32,
    pub mass: f32,
    pub steepest: f32,
}

/// A `hknpCharacterRigidBody::ContactPointInfo`.
#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
pub struct Footfall {
    pub point: Vec4,
    /// With the distance behind it.
    pub normal: Vec4,
    pub body: Number,
    pub carries: f32,
    pub own_piece: u32,
    pub piece: u32,
    /// 1 is the wall in front of a slope.
    pub kind: u8,
}

const _: () = assert!(size_of::<Footfall>() == 64);

/// A `hknpCharacterRigidBody`. It gets what it touches from its world by itself.
pub struct BodyWalker<'a> {
    game: &'a Game,
    memory: Box<Memory>,
}

impl<'a> BodyWalker<'a> {
    const BODY: usize = 0x10;
    const FOOTFALLS: usize = 0x68;

    /// Puts the body of somebody into a world.
    pub fn new(world: &mut World<'a>, shape: *const c_void, settings: &BodySettings) -> Self {
        const ADD_NOW: u8 = 1;
        let game = world.game;
        let [mut info, mut memory] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of `hknpCharacterRigidBodyCinfo`, whose fields are set at their places,
        // and of `hknpCharacterRigidBody`. Both objects are smaller than their places.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41a7_12f0)(&raw mut *info);
            info.set(0x10, settings.filter);
            info.set(0x18, shape);
            info.set(0x20, &raw mut *world.memory);
            info.set(0x30, vector(settings.position));
            info.set(0x50, settings.mass);
            info.set(0x54, [settings.friction; 2]);
            info.set(0x64, ADD_NOW);
            info.set(0x70, vector(Vec3::Z));
            info.set(0x80, settings.steepest);
            info.set(0x8c, [0.05_f32, 1e-6]);
            let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_41a7_1380);
            create(&raw mut *memory, &raw const *info);
        }
        Self { game, memory }
    }

    pub fn body(&self) -> Number {
        self.memory.get(Self::BODY)
    }

    pub fn footfalls(&self) -> Vec<Footfall> {
        // SAFETY: it has a list of them here.
        unsafe { crate::original::list((&raw const *self.memory).cast(), Self::FOOTFALLS).to_vec() }
    }

    /// `checkSupport`, for what it touches since contacts were found.
    pub fn ground(&self) -> Ground {
        let mut ground = Ground::default();
        // SAFETY: its signature.
        unsafe {
            let check: unsafe extern "win64" fn(*const Memory, *const StepInfo, *mut Ground) =
                self.game.function(0x1_41a7_2020);
            check(&raw const *self.memory, &raw const STEP, &raw mut ground);
        }
        ground
    }
}

impl Drop for BodyWalker<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of its destructor, which leaves its own memory alone.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41a7_1a40)(&raw mut *self.memory) };
    }
}
