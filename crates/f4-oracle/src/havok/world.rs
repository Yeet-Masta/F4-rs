//! Worlds in which bodies fall and hit each other.

use std::{ffi::c_void, mem::MaybeUninit, ptr};

use f4_core::maths::Transform;
use glam::{Quat, Vec3};

use super::{
    Array, Collision, Havok, Place, Shape, Vector, call,
    shape::{self, Hit},
};
use crate::shading::Memory;

/// A world of Havok, a `hknpWorld`.
pub struct World<'a> {
    havok: Havok<'a>,
    memory: Box<Memory>,
}

/// A body of a [`World`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Body(u32);

/// Where a body is and how it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Its place.
    pub place: Transform,
    /// How far its centre moves in a second.
    pub velocity: Vec3,
    /// The axis around which it turns, as long as the angle in a second.
    pub spin: Vec3,
}

/// A `hknpBodyCinfo`, from which a body is made.
#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct NewBody {
    pub shape: *const c_void,
    id: Body,
    motion: u32,
    quality: u8,
    material: u16,
    filter: u32,
    flags: u32,
    look_ahead: f32,
    name: usize,
    user_data: u64,
    position: Vector,
    orientation: Vector,
    spu_flags: u8,
    local_frame: usize,
}

const _: () = assert!(size_of::<NewBody>() == 0x60);

impl Body {
    /// Stands for no body.
    const NONE: Self = Self(0x7fff_ffff);
}

/// The values of `hknpWorld::AdditionMode` that are used here.
const DO_NOT_ADD: i32 = 0;
const ADD_NOW: i32 = 1;

impl NewBody {
    /// A body as Havok would make it, with the material that every world has first.
    fn new(shape: Shape, place: &Transform) -> Self {
        /// The motion of everything that never moves.
        const FIXED: u32 = 0;

        let Place { position, .. } = Place::new(place);
        let mut body = MaybeUninit::<Self>::zeroed();
        // SAFETY: the signature of the constructor of `hknpBodyCinfo`, and any bits are valid in this type.
        let body = unsafe {
            shape.game().function::<unsafe extern "win64" fn(*mut Self)>(0x1_414d_b1e0)(body.as_mut_ptr());
            body.assume_init()
        };
        Self {
            shape: shape.address(),
            motion: FIXED,
            position,
            orientation: Vector(Quat::from_mat3(&place.rotation).to_array()),
            ..body
        }
    }
}

impl<'a> Havok<'a> {
    /// An empty world with the gravity of the game, which is stepped on one thread.
    pub fn world(self) -> World<'a> {
        /// The field of `hknpWorldCinfo` that says where the world keeps its contacts.
        const ALLOCATOR: usize = 0x30;
        const IS_MULTITHREADED: usize = 0x50;
        const GRAVITY: usize = 0x60;
        const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;

        let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of `hknpWorldCinfo` and `hknpWorld`, and the allocator that the game
        // made when it started Havok. Both objects are smaller than their places.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
            settings.set(ALLOCATOR, *self.game.global::<usize>(PERSISTENT_ALLOCATOR));
            settings.set(IS_MULTITHREADED, false);
            settings.set(GRAVITY, Vector::from(self.gravity()));
            call(
                0x1_414b_a770,
                [(&raw mut *memory).expose_provenance(), (&raw mut *settings).expose_provenance(), 0, 0],
            );
        }
        World { havok: self, memory }
    }

    /// How much faster everything falls after a second.
    pub fn gravity(self) -> Vec3 {
        // SAFETY: `fGravitySC`, a number that the game gives its worlds.
        Vec3::new(0.0, 0.0, unsafe { *self.game.global(0x1_4385_1f04) })
    }
}

impl World<'_> {
    fn address(&self) -> usize {
        self.memory.address()
    }

    /// Adds something that never moves.
    ///
    /// # Panics
    ///
    /// If the place has a size. Bodies cannot be scaled.
    pub fn add_fixed(&mut self, shape: Shape, place: &Transform) -> Body {
        self.add(&NewBody::new(shape, place))
    }

    /// Adds something that moves, with a mass in kilograms.
    ///
    /// # Panics
    ///
    /// If the place has a size. Bodies cannot be scaled.
    pub fn add_moving(&mut self, shape: Shape, mass: f32, motion: &Motion) -> Body {
        let mut body = NewBody::new(shape, &motion.place);
        let mut settings = Memory::new();
        // SAFETY: the signatures of the constructor of `hknpMotionCinfo`, of its `initializeWithMass` and of
        // `hknpWorld::createMotion`, with the place for its result second.
        unsafe {
            let game = self.havok.game;
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4172_25a0)(&raw mut *settings);
            let set_mass: unsafe extern "win64" fn(*mut Memory, *const NewBody, i32, f32) =
                game.function(0x1_4172_2940);
            set_mass(&raw mut *settings, &raw const body, 1, mass);
            let create: unsafe extern "win64" fn(usize, *mut u32, *const Memory) = game.function(0x1_414b_fd30);
            create(self.address(), &raw mut body.motion, &raw const *settings);
        }
        let body = self.add(&body);
        let [velocity, spin] = [motion.velocity, motion.spin].map(Vector::from);
        // SAFETY: the signature of `hknpWorld::setBodyVelocity`, and the body was just made.
        unsafe {
            let set: unsafe extern "win64" fn(usize, Body, *const Vector, *const Vector) =
                self.havok.game.function(0x1_414b_3b40);
            set(self.address(), body, &raw const velocity, &raw const spin);
        }
        body
    }

    fn add(&mut self, body: &NewBody) -> Body {
        let mut id = Body::NONE;
        // SAFETY: the signature of `hknpWorld::createBody`, with the place for its result second.
        unsafe {
            let create: unsafe extern "win64" fn(usize, *mut Body, *const NewBody, i32, u8) =
                self.havok.game.function(0x1_414b_d9d0);
            create(self.address(), &raw mut id, body, ADD_NOW, 0);
        }
        id
    }

    /// Adds the bodies of a mesh at a place, in the order of the file.
    ///
    /// # Panics
    ///
    /// If the place has a size. Bodies cannot be scaled.
    pub fn add_collision(&mut self, collision: Collision, place: &Transform) -> Vec<Body> {
        /// What `bhkWorld` asks for: to make the constraints between the bodies too.
        const DEFAULT: i32 = 5;
        const BODIES: usize = 0x20;

        /// `hknpActivationMode::ACTIVATE`
        const ACTIVATE: i32 = 1;

        let place = Place::new(place);
        let system = Box::leak(Memory::new());
        // SAFETY: the signatures of the constructor of `hknpPhysicsSystem`, which has a list of its bodies here, and of its
        // `addToWorld`. The object is smaller than its place, which stays for as long as the process, as the system refers
        // to the world. Like the game, this adds the bodies when they are in their places: rays would miss them otherwise
        // until the next step.
        unsafe {
            type Create =
                unsafe extern "win64" fn(*mut Memory, *const c_void, usize, *const Place, i32, u8, i32) -> usize;
            let create: Create = self.havok.game.function(0x1_414d_e1f0);
            create(system, collision.data, self.address(), &raw const place, DO_NOT_ADD, 0, DEFAULT);
            let add: unsafe extern "win64" fn(*mut Memory, i32, u8, i32) = self.havok.game.function(0x1_414d_eb80);
            add(system, ADD_NOW, 0, ACTIVATE);
            system.get::<Array<Body>>(BODIES).items().to_vec()
        }
    }

    /// Lets time pass.
    pub fn step(&mut self, seconds: f32) {
        #[repr(C)]
        struct Step {
            seconds: f32,
            allocator: usize,
            threads: i32,
            other_threads: i32,
        }
        const STEP_ALLOCATOR: usize = 0x1_4654_2bf0;

        // SAFETY: the allocator that the game made when it started Havok.
        let allocator = unsafe { *self.havok.game.global(STEP_ALLOCATOR) };
        let step = Step { seconds, allocator, threads: 1, other_threads: 0 };
        let mut solver_data = ptr::null::<c_void>();
        let solver_data = (&raw mut solver_data).expose_provenance();
        // SAFETY: the signatures of `hknpWorld::stepCollide` and `stepSolve`. They do without a queue for threads if the
        // world is for one.
        unsafe {
            call(0x1_414b_d2b0, [self.address(), (&raw const step).expose_provenance(), 0, solver_data]);
            call(0x1_414b_d500, [self.address(), solver_data, 0, 0]);
        }
    }

    /// Where a body is and how it moves.
    ///
    /// # Panics
    ///
    /// If it is no body of this world.
    pub fn motion(&self, body: Body) -> Motion {
        let game = self.havok.game;
        let [mut velocity, mut spin] = [Vector::default(); 2];
        // SAFETY: the signatures of `hknpWorld::isBodyValid`, `getBodyTransform` and `getBodyVelocity`.
        let place = unsafe {
            let is_valid: unsafe extern "win64" fn(usize, Body) -> u32 = game.function(0x1_4005_b5c0);
            assert_ne!(is_valid(self.address(), body), 0, "{body:?} is not in this world");
            let place: unsafe extern "win64" fn(usize, Body) -> *const Place = game.function(0x1_4063_acc0);
            let velocities: unsafe extern "win64" fn(usize, Body, *mut Vector, *mut Vector) =
                game.function(0x1_414b_3710);
            velocities(self.address(), body, &raw mut velocity, &raw mut spin);
            *place(self.address(), body)
        };
        Motion { place: Transform::from(place), velocity: velocity.into(), spin: spin.into() }
    }

    /// Where a ray between two points first hits a body.
    pub fn cast_ray(&self, from: Vec3, to: Vec3) -> Option<Hit> {
        shape::cast(self.havok.game, from, to, |query, collector| {
            // SAFETY: the signature of `hknpWorld::castRay`.
            unsafe { call(0x1_4151_fc50, [self.address(), query, collector, 0]) }
        })
    }
}

impl Drop for World<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of the destructor of `hknpWorld`, which leaves its own memory alone.
        unsafe { call(0x1_414b_bf50, [self.address(), 0, 0, 0]) };
    }
}
