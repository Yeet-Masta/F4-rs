//! A world of the game that finds contacts, but moves its bodies without solving them.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_oracle::{game::Game, shading::Memory};
use glam::{Quat, Vec3};

use crate::original::{Body, Columns, Motion, Number, World, half, lists, vector};

/// How long a step is, in seconds.
pub const SECONDS: f32 = 1.0 / 60.0;

/// A contact that the game gives to its solver.
#[derive(Clone, Debug)]
pub struct Contact {
    pub bodies: [Number; 2],
    pub pieces: [u32; 2],
    pub normal: Vec3,
    pub plate_normal: Vec3,
    pub plate_corners: u32,
    pub positions: Vec<Vec3>,
    pub distances: Vec<f32>,
    pub is_new_side: bool,
    pub is_new: bool,
    pub friction: f32,
    pub bounce: f32,
    /// What was remembered of each point: how hard it pushed, what is added to its distance, and the last distance.
    pub memory: Vec<[f32; 3]>,
}

/// A `hknpManifold`.
#[repr(C, align(16))]
struct Manifold {
    count: i32,
    distance: f32,
    normal: Columns<1>,
    plate_normal: Columns<1>,
    distances: [f32; 4],
    positions: Columns<4>,
    nearest: Columns<1>,
    kind: u8,
    more_steps: u8,
    is_new_side: u8,
    is_new: u8,
    plate_corners: i32,
    material: *const c_void,
    pieces: [u32; 2],
    memory: *const u8,
}

thread_local! {
    /// What was given to the solver since it was last asked for.
    static FOUND: RefCell<Vec<Contact>> = const { RefCell::new(Vec::new()) };
}

type Inject = unsafe extern "win64" fn(
    *mut c_void,
    *mut c_void,
    i32,
    *const c_void,
    *const c_void,
    *mut c_void,
    *const Manifold,
    *const *const Body,
    *const *const Body,
);

/// What is remembered of a point, as the test says in place of a solver: something that is different at each place.
pub fn memory_at(position: Vec3) -> [f32; 3] {
    let wave = |strength: f32| (position * Vec3::new(3.0, 5.0, 7.0) * strength).element_sum().sin();
    // Some points do not push at all.
    [(wave(1.0) + 0.5).max(0.0), wave(0.7) * 0.01, wave(1.3) * 0.1]
}

/// `injectJacobian` of the solver, which remembers the contact and then does what the original does.
unsafe extern "win64" fn inject(
    solver: *mut c_void,
    injector: *mut c_void,
    count: i32,
    thread: *const c_void,
    info: *const c_void,
    memory: *mut c_void,
    manifold: *const Manifold,
    one: *const *const Body,
    other: *const *const Body,
) {
    // SAFETY: the game calls this with a manifold, its memory, and two `hknpCdBody`, which begin with the address of their
    // body. The address is that of the original function with this signature.
    unsafe {
        let found = &*manifold;
        let count_of = found.count.clamp(0, 4) as usize;
        let hold = |offset: usize| half(memory.byte_add(offset).cast::<u16>().read());
        // It ends with three numbers for each of up to four points.
        let points = memory.byte_add(usize::from(memory.byte_add(9).cast::<u8>().read()) * 16).cast::<f32>().sub(12);
        let contact = Contact {
            bodies: [(**one).number, (**other).number],
            pieces: found.pieces,
            normal: found.normal.vector(),
            plate_normal: found.plate_normal.vector(),
            plate_corners: found.plate_corners as u32,
            positions: found.positions.0[..count_of].iter().map(|place| place.truncate()).collect(),
            distances: found.distances[..count_of].to_vec(),
            is_new_side: found.is_new_side != 0,
            is_new: found.is_new != 0,
            friction: hold(0x32),
            bounce: hold(0x36),
            memory: (0..count_of).map(|point| [0, 1, 2].map(|kind| *points.add(kind * 4 + point))).collect(),
        };
        let new: Vec<_> = contact.positions.iter().map(|&position| memory_at(position)).collect();
        FOUND.with_borrow_mut(|all| all.push(contact));
        let original: Inject = std::mem::transmute(0x1_416b_88f0_usize);
        original(solver, injector, count, thread, info, memory, manifold, one, other);
        for (point, numbers) in new.into_iter().enumerate() {
            for (kind, number) in numbers.into_iter().enumerate() {
                points.add(kind * 4 + point).write(number);
            }
        }
    }
}

/// Takes the place of `hknpSolverUtil::solveSt`: nothing is solved, and all motions go on as they move now.
unsafe extern "win64" fn go(_: *mut c_void, thread: *const *mut c_void) {
    // SAFETY: a `hknpSimulationThreadContext` begins with the address of its world, which has these lists.
    unsafe {
        let world = (*thread).cast_const();
        let active = crate::original::list::<Number>(world, lists::ACTIVE);
        let bodies = *world.byte_add(lists::BODIES).cast::<*const Body>();
        let motions = *world.byte_add(lists::MOTIONS).cast::<*mut Motion>();
        let mut moved: Vec<_> = active.iter().map(|&body| (*bodies.add(body as usize)).motion).collect();
        moved.sort_unstable();
        moved.dedup();
        for motion in moved {
            let motion = &mut *motions.add(motion as usize);
            let (velocity, spin) = (motion.velocity.vector(), motion.spin.vector());
            let density = motion.center.0[0].w;
            motion.center = Columns([(motion.center.vector() + velocity * SECONDS).extend(density)]);
            let turn = Quat::from_vec4((spin * (SECONDS * 0.5)).extend(1.0));
            motion.axes = crate::original::rotation((motion.axes.rotation() * turn).normalize());
            motion.last_velocity = vector(velocity);
            motion.last_spin = vector(spin);
        }
    }
}

/// An empty world for one thread, whose contacts are remembered.
pub fn world(game: &Game) -> World<'_> {
    const ALLOCATOR: usize = 0x30;
    const IS_MULTITHREADED: usize = 0x50;
    const GRAVITY: usize = 0x60;
    const BROAD_PHASE: usize = 0xa0;
    const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;
    const MODIFIERS: usize = 0x150;
    const SOLVERS: usize = 0x568;
    /// The place of `injectJacobian` among the virtual functions of a solver, and how many there are.
    const INJECT: usize = 13;
    const COUNT: usize = 24;

    let gravity = game.havok().gravity();
    let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
    // SAFETY: as in `World::new`. The solver of contacts is the first one of the `hknpModifierManager` in the world, and it
    // begins with the address of its virtual functions, of which it gets a copy with another function.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
        settings.set(ALLOCATOR, *game.global::<usize>(PERSISTENT_ALLOCATOR));
        settings.set(IS_MULTITHREADED, false);
        settings.set(GRAVITY, vector(gravity));
        let layers = Box::leak(Memory::new());
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41dc_daf0)(layers);
        settings.set(BROAD_PHASE, &raw const *layers);
        let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_414b_a770);
        create(&raw mut *memory, &raw const *settings);
        let solver = *memory.get::<*const c_void>(MODIFIERS).byte_add(SOLVERS).cast::<*mut *const usize>();
        let mut functions = Box::new([0_usize; COUNT]);
        ptr::copy_nonoverlapping(*solver, functions.as_mut_ptr(), COUNT);
        assert_eq!(functions[INJECT], 0x1_416b_88f0, "this is no solver of contacts");
        functions[INJECT] = inject as Inject as usize;
        *solver = Box::leak(functions).as_ptr();
    }
    World { game, memory }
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

/// Lets a game go on as it does, but without a solver. `action` gets it.
pub fn without_solver<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    // SAFETY: `hknpSolverUtil::solveSt` has more arguments, which the caller cleans up itself.
    unsafe { game.with_replaced(0x1_4189_4c10, go as *const c_void, action) }
}

/// Lets time pass, and returns the contacts that were found.
pub fn step(world: &mut World) -> Vec<Contact> {
    FOUND.with_borrow_mut(Vec::clear);
    let found = collide(world);
    solve(world, found);
    FOUND.take()
}

/// Forgets the contacts that were found since the last time.
pub fn forget() {
    FOUND.with_borrow_mut(Vec::clear);
}

/// What `stepCollide` gives to `stepSolve`.
pub struct Collided(pub *mut c_void);

/// The first half of a step, which finds contacts.
pub fn collide(world: &mut World) -> Collided {
    #[repr(C)]
    struct Step {
        seconds: f32,
        allocator: usize,
        threads: i32,
        other_threads: i32,
    }
    const STEP_ALLOCATOR: usize = 0x1_4654_2bf0;

    type Collide = unsafe extern "win64" fn(*mut Memory, *const Step, *mut c_void, *mut *mut c_void);
    let mut data = ptr::null_mut::<c_void>();
    // SAFETY: the allocator that the game made when it started Havok, and the signature of `hknpWorld::stepCollide`, which
    // needs no queue for threads here.
    unsafe {
        let step =
            Step { seconds: SECONDS, allocator: *world.game.global(STEP_ALLOCATOR), threads: 1, other_threads: 0 };
        let collide: Collide = world.game.function(0x1_414b_d2b0);
        collide(&raw mut *world.memory, &raw const step, ptr::null_mut(), &raw mut data);
    }
    Collided(data)
}

/// The second half.
pub fn solve(world: &mut World, Collided(mut data): Collided) {
    type Solve = unsafe extern "win64" fn(*mut Memory, *mut *mut c_void, *mut c_void);
    // SAFETY: the signature of `hknpWorld::stepSolve`, with what the first half of the same step made.
    unsafe {
        let solve: Solve = world.game.function(0x1_414b_d500);
        solve(&raw mut *world.memory, &raw mut data, ptr::null_mut());
    }
}

/// The pairs that the game remembers after a step.
pub fn pairs(world: &World) -> Vec<[Number; 2]> {
    const MANAGER: usize = 0x1f0;
    const BLOCKS: usize = 0x20;
    const DATA: usize = 0x20;
    const SIZE: usize = 9;

    let mut pairs = Vec::new();
    // SAFETY: a `hknpCollisionCacheManager` begins with a stream of `hknpCollisionCache`. A stream has a list of blocks, and
    // each of these says how many it has. Each cache begins with its bodies, and has its size in 16 bytes.
    unsafe {
        let manager = world.memory.get::<*const c_void>(MANAGER);
        for &block in crate::original::list::<*const c_void>(manager, BLOCKS) {
            let mut cache = block.byte_add(DATA);
            for _ in 0..block.cast::<u16>().read() {
                pairs.push(cache.cast::<[Number; 2]>().read());
                cache = cache.byte_add(usize::from(cache.byte_add(SIZE).cast::<u8>().read()) * 16);
            }
        }
    }
    pairs
}

/// What is said about a trigger: its body and the other one in any order, their pieces, and whether they touch from now on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    pub bodies: [Number; 2],
    pub enters: bool,
}

thread_local! {
    static NOTICES: RefCell<Vec<Notice>> = const { RefCell::new(Vec::new()) };
}

/// Takes the place of `hknpEventMergeAndDispatcher::exec`, and remembers what is said about triggers.
unsafe extern "win64" fn notice(_: *mut c_void, event: *const [u32; 8]) {
    // SAFETY: after its size and kind, a `hknpTriggerEvent` has two bodies, and then whether it was left. These worlds have
    // no other events.
    let [_, _, one, other, status, ..] = unsafe { *event };
    NOTICES.with_borrow_mut(|all| all.push(Notice { bodies: [one, other], enters: status >> 8 & 0xff == 0 }));
}

/// Lets a game tell this test what touches triggers, and nobody else. It stays so.
pub fn notice_triggers(game: &mut Game) {
    // SAFETY: the signature of `hknpEventMergeAndDispatcher::exec`. No test in this program needs what it did.
    unsafe { game.replace(0x1_4177_45f0, notice as *const c_void) };
}

/// What was said since the last time.
pub fn notices() -> Vec<Notice> {
    NOTICES.take()
}
