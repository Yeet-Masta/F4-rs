//! The game's own world of a cell, on a single thread.
//!
//! `TESObjectCELL::CreateWorld` makes it with all that belongs to one. Only these are not the game's: threads, whose jobs run
//! as soon as they are handed out, and who looks for bodies that are in the way of people.

use std::{
    cell::RefCell,
    ffi::c_void,
    mem::ManuallyDrop,
    ptr,
    sync::Once,
};

use f4_oracle::{
    game::Game,
    shading::{Memory, nothing},
};
use glam::Vec3;

use crate::havok::World;

type Job = unsafe extern "win64" fn(*mut c_void);

thread_local! {
    static JOBS: RefCell<Vec<(Job, *mut c_void)>> = const { RefCell::new(Vec::new()) };
}

/// Stands for `BSJobs::JobList::AddJob`.
unsafe extern "win64" fn add_job(_: *mut c_void, job: Job, data: *mut c_void) {
    JOBS.with_borrow_mut(|jobs| jobs.push((job, data)));
}

/// Stands for `BSJobs::JobList::Submit`, and does all jobs.
unsafe extern "win64" fn submit() {
    for (job, data) in JOBS.take() {
        // SAFETY: the game wants them to be called like this.
        unsafe { job(data) };
    }
}

/// Stands for the numbers of threads that the game and Havok may use.
extern "win64" fn one() -> usize {
    1
}

/// Stands for `WaitForSingleObject`. Who only asks is told that it would have to wait, and who waits gets what it waits for.
extern "win64" fn wait(_: usize, milliseconds: u32) -> u32 {
    const TIMEOUT: u32 = 0x102;
    if milliseconds == 0 { TIMEOUT } else { 0 }
}

/// A `bhkWorld`.
pub struct Stage<'a> {
    pub game: &'a Game,
    /// The world itself.
    pub address: usize,
    /// The `hknpBSWorld` in it, which stays as long as the process.
    pub physics: ManuallyDrop<World<'a>>,
}

impl<'a> Stage<'a> {
    const PHYSICS: usize = 0x60;

    /// The world of a room, or the one outside, around a point.
    pub fn new(game: &'a mut Game, is_room: bool, center: Vec3) -> Self {
        static PREPARED: Once = Once::new();
        PREPARED.call_once(|| prepare(game));
        let game = &*game;

        const FLAGS: usize = 0x40;
        const IS_ROOM: u32 = 1;
        // Somebody may look at the cell as long as the world is there.
        let cell = Box::leak(Memory::new());
        cell.set(FLAGS, IS_ROOM);
        let cell = if is_room { ptr::from_ref(&*cell) } else { ptr::null() };
        // SAFETY: the signature of `CreateWorld`, which only asks a cell whether it is a room. The world of Havok in the new one
        // is never freed.
        unsafe {
            type Create = unsafe extern "win64" fn(*const [f32; 3], *const Memory) -> usize;
            let address = game.function::<Create>(0x1_403c_5280)(&center.to_array(), cell);
            let physics = *((address + Self::PHYSICS) as *const *mut Memory);
            let physics = ManuallyDrop::new(World { game, memory: Box::from_raw(physics) });
            Self { game, address, physics }
        }
    }

    /// `bhkWorld::SetDeltaTime`, with how much faster than usual time passes.
    pub fn set_time(&self, seconds: f32, speed: f32) {
        // SAFETY: `BSTimer::fGlobalTimeMultiplier`, and the signature of the function.
        unsafe {
            self.game.global::<f32>(0x1_4384_57d0).write(speed);
            self.game.function::<unsafe extern "win64" fn(f32, bool, bool)>(0x1_41d6_ea00)(seconds, false, false);
        }
    }

    /// `bhkWorld::Update`.
    pub fn update(&self) {
        // SAFETY: its signature.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, u32) -> bool>(0x1_41d6_ec00)(self.address, 0) };
    }

    /// A field of the world.
    pub fn field<T>(&self, offset: usize) -> *mut T {
        (self.address + offset) as *mut T
    }
}

/// Lets the game make worlds.
fn prepare(game: &mut Game) {
    const JOBS_OF_HAVOK: [(usize, *const c_void); 7] = [
        (0x1_41b5_03d0, add_job as *const c_void),
        (0x1_41b5_0500, submit as *const c_void),
        (0x1_41b5_0520, nothing as *const c_void),
        (0x1_41b5_0740, one as *const c_void),
        // `bhkMultithreadedSystem::AcquireMTResources` and `QMaxNumHavokJobThreads`.
        (0x1_41db_9050, nothing as *const c_void),
        (0x1_41db_90a0, one as *const c_void),
        // `NavMeshObstacleManager::SubscribeToBodyRemoval`.
        (0x1_4075_8c40, nothing as *const c_void),
    ];
    const WAIT: usize = 0x1_42c1_72a8;
    const FURNITURE_RULE: (usize, usize) = (0x1_459d_6df8, 0x1_42cb_ea28);

    let _ = game.havok();
    let rule = Box::leak(Memory::new());
    rule.set(0, FURNITURE_RULE.1);
    // SAFETY: the signatures of these functions, as far as their stand-ins look at the arguments. The place of an import has
    // the address of a function with the signature of `wait`. A `RagdollFurnitureModifier` has nothing but its virtual
    // functions.
    unsafe {
        for (address, function) in JOBS_OF_HAVOK {
            game.replace(address, function);
        }
        game.global::<*const c_void>(WAIT).write(wait as *const c_void);
        game.global::<*const Memory>(FURNITURE_RULE.0).write(rule);
    }
}
