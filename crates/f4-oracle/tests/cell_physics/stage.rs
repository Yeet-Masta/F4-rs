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
use f4_world::weather::Gusts;
use glam::{Vec2, Vec3};

use crate::original::{Columns, World};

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
    ///
    /// The game has to be [prepared](prepare) for it.
    pub fn new(game: &'a Game, is_room: bool, center: Vec3) -> Self {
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

    /// The middle of the world, in meters.
    pub fn middle(&self) -> Vec3 {
        // SAFETY: a `hkVector4f` of the world.
        unsafe { self.field::<Columns<1>>(0x50).read().vector() }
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

    /// Lets time begin anew. The game has one for all of its worlds.
    pub fn forget_time(&self) {
        /// `fStepTime`, and what is left over for physics and for cloth.
        const TIMES: [usize; 3] = [0x1_4654_2c1c, 0x1_4654_2c24, 0x1_4654_2c30];
        const WENT_ON: usize = 0x1_4654_2c14;
        // SAFETY: these are numbers, and a `bool`.
        unsafe {
            TIMES.iter().for_each(|&address| self.game.global::<f32>(address).write(0.0));
            self.game.global::<bool>(WENT_ON).write(false);
        }
    }

    /// Lets the world go on or stand still.
    pub fn switch(&self, is_on: bool) {
        const IS_ON: usize = 0x172;
        // SAFETY: a `bool` of the world.
        unsafe { self.field::<bool>(IS_ON).write(is_on) };
    }

    /// `bhkWorld::AddPhysicsStepListener`, which counts for one frame.
    pub fn listen(&self, listener: &Memory) {
        // SAFETY: its signature, and a listener that has all virtual functions of one.
        unsafe {
            let listen: unsafe extern "win64" fn(usize, usize) = self.game.function(0x1_41d7_2090);
            listen(self.address, listener.address());
        }
    }

    /// Forgets those who listen, as a world that stands still does not do.
    pub fn forget_listeners(&self) {
        const COUNT: usize = 0x28;
        // SAFETY: how many there are in the list, which only has addresses.
        unsafe { self.field::<u32>(COUNT).write(0) };
    }

    /// What `JobListManager::BuildClothJobs` does with the wind: `SetGlobalWindActivated`, and outside
    /// `UpdateGlobalWindValues`.
    pub fn blow(&self, weather: Option<(Vec2, Gusts)>) {
        // SAFETY: the signatures of both.
        unsafe {
            let activate: unsafe extern "win64" fn(usize, bool) = self.game.function(0x1_41d7_29e0);
            activate(self.address, weather.is_some());
            if let Some((direction, gusts)) = weather {
                let values = [direction.x, direction.y, gusts.weakest, gusts.strongest, gusts.frequency];
                let update: unsafe extern "win64" fn(usize, *const [f32; 5]) = self.game.function(0x1_41d7_28a0);
                update(self.address, &raw const values);
            }
        }
    }

    /// `bhkWorld::InitializeClothJobs`. Returns how many steps cloth has, and the bits of what is left over.
    pub fn cloth(&self) -> (u32, u32) {
        // SAFETY: its signature, `uiNumClothSteps` and `fClothUpdateRemainder`.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_41d6_f7b0)(self.address, 1);
            (*self.game.global(0x1_4654_2c38), *self.game.global(0x1_4654_2c30))
        }
    }

    /// A field of the world.
    fn field<T>(&self, offset: usize) -> *mut T {
        (self.address + offset) as *mut T
    }
}

/// Lets the game make worlds.
pub fn prepare(game: &mut Game) {
    static PREPARED: Once = Once::new();
    PREPARED.call_once(|| replace_threads(game));
}

fn replace_threads(game: &mut Game) {
    const REPLACED: [(usize, *const c_void); 8] = [
        (0x1_41b5_03d0, add_job as *const c_void),
        (0x1_41b5_0500, submit as *const c_void),
        (0x1_41b5_0520, nothing as *const c_void),
        (0x1_41b5_0740, one as *const c_void),
        // `bhkMultithreadedSystem::AcquireMTResources` and `QMaxNumHavokJobThreads`.
        (0x1_41db_9050, nothing as *const c_void),
        (0x1_41db_90a0, one as *const c_void),
        // `FOCollisionListener::OnContactImpulseEvent`, which makes sounds.
        (0x1_4063_0c70, nothing as *const c_void),
        // `NavMeshObstacleManager::SubscribeToBodyRemoval`.
        (0x1_4075_8c40, nothing as *const c_void),
    ];
    const WAIT: usize = 0x1_42c1_72a8;
    /// The `bhkCollisionFilter`, and where it has what each layer collides with. The game has not read its plugins here.
    const FILTER: usize = 0x1_458e_0ad8;
    const LAYERS: usize = 0x1a0;
    const FURNITURE_RULE: (usize, usize) = (0x1_459d_6df8, 0x1_42cb_ea28);

    let _ = game.havok();
    let rule = Box::leak(Memory::new());
    rule.set(0, FURNITURE_RULE.1);
    // SAFETY: the signatures of these functions, as far as their stand-ins look at the arguments. The place of an import has
    // the address of a function with the signature of `wait`. A `RagdollFurnitureModifier` has nothing but its virtual
    // functions.
    unsafe {
        for (address, function) in REPLACED {
            game.replace(address, function);
        }
        game.global::<*const c_void>(WAIT).write(wait as *const c_void);
        (*game.global::<*mut u8>(FILTER)).add(LAYERS).cast::<[u64; 64]>().write([u64::MAX; 64]);
        game.global::<*const Memory>(FURNITURE_RULE.0).write(rule);
    }
}
