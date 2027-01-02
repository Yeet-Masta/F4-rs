//! The two kinds of walkers of the game's own Havok.

use std::ffi::c_void;

use f4_oracle::{game::Game, shading::Memory};
use f4_physics::Shape;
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

    /// `integrateWithCollectors`, which pushes at once what is in the way.
    pub fn step(&mut self) {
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
                std::ptr::null_mut(),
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
