//! A world of the game's own Havok that takes commands for its bodies, and shows all that it knows of them.
//!
//! Lengths are in meters.

use std::{ffi::c_void, slice};

use f4_core::maths::Transform;
use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{Filter, METER, Pose};
use glam::{Mat3, Quat, Vec3, Vec4};

/// Havok's number of a body or a motion.
pub type Number = u32;

/// Stands for no body and no motion.
pub const NONE: Number = 0x7fff_ffff;

/// A `hkVector4f`, `hkQuaternionf` or `hkTransformf`.
#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
pub struct Columns<const N: usize>(pub [Vec4; N]);

/// A `hknpBody`.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Body {
    /// Its place. The last numbers of the first three columns are its center of mass, and that of the fourth is how far
    /// it looks ahead.
    pub place: Columns<4>,
    pub flags: u32,
    pub filter: u32,
    shape: *const c_void,
    /// The box around it, on the grid: the lowest corner and the highest one.
    pub bounds: [[u16; 4]; 2],
    pub number: Number,
    /// The next body with the same motion, in a ring.
    pub next: Number,
    pub motion: Number,
    broad: u32,
    pub material: u16,
    pub quality: u8,
    /// How far it may have turned since its contacts were found.
    pub turned: u8,
    /// How far it may have moved since then.
    pub moved: u16,
    /// How far it can come in a step.
    pub reach: u16,
    /// Where it is in the list of those that are awake, or its island.
    pub index: u32,
    pub radius: u16,
    spu: u16,
    /// How the axes of its mass are turned in it.
    pub axes: [u16; 4],
    user_data: u64,
}

/// A `hknpMotion`.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Motion {
    /// The center of mass, and how much heavier it is than its shape says.
    pub center: Columns<1>,
    pub axes: Columns<1>,
    /// One divided by the inertia around each axis, and by the mass.
    pub inverse: [u16; 4],
    pub first: Number,
    /// Its place in the list of its cell.
    pub index: u32,
    pub expected: [u16; 3],
    pub integrated: u16,
    pub properties: u16,
    pub longest_way: u16,
    pub largest_turn: u16,
    pub cell: u8,
    weight: u8,
    pub velocity: Columns<1>,
    /// In its own axes.
    pub spin: Columns<1>,
    pub last_velocity: Columns<1>,
    pub last_spin: Columns<1>,
}

/// A `hknpMaterial`. Most numbers have only the upper half of their bits.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Material {
    name: usize,
    is_exclusive: u32,
    flags: u32,
    trigger: u8,
    trigger_tolerance: u8,
    pub friction: u16,
    pub static_friction: u16,
    pub bounce: u16,
    policies: [u8; 2],
    welding: u16,
    pub strongest: f32,
    /// Which part is left of a push that is harder.
    pub left: f32,
    /// 1 for debris, and 2 for what is heavy.
    pub heft: u8,
    pub heaviness: u16,
    pub soft_force: u16,
    pub soft_damping: u16,
    pub soft_way_out: u8,
    /// A `hknpSurfaceVelocity`.
    pub belt: *const c_void,
    distance: u16,
    user_data: u64,
    is_shared: bool,
}

const _: () = assert!(size_of::<Material>() == 0x50);
const _: () = assert!(size_of::<Body>() == 0x90 && size_of::<Motion>() == 0x80);

impl Body {
    pub const STATIC: u32 = 1;
    pub const DYNAMIC: u32 = 2;
    pub const KEYFRAMED: u32 = 4;
    pub const ACTIVE: u32 = 8;
    pub const NEEDS_CONTACTS: u32 = 0x400;
    pub const NEW_BOUNDS: u32 = 0x1000;
    pub const DROPS_CONTACTS: u32 = 0x2000;
}

/// The upper half of a number, which is all that Havok keeps of some.
pub fn half(half: u16) -> f32 {
    f32::from_bits(u32::from(half) << 16)
}

pub fn vector(vector: Vec3) -> Columns<1> {
    Columns([vector.extend(0.0)])
}

pub fn rotation(rotation: Quat) -> Columns<1> {
    Columns([rotation.into()])
}

impl Columns<1> {
    pub fn vector(self) -> Vec3 {
        self.0[0].truncate()
    }

    pub fn rotation(self) -> Quat {
        Quat::from_vec4(self.0[0])
    }
}

impl Columns<4> {
    /// A pose in units of the game.
    pub fn place(pose: Pose) -> Self {
        let Mat3 { x_axis, y_axis, z_axis } = Mat3::from_quat(pose.rotation);
        let position = (pose.position / METER).extend(1.0);
        Self([x_axis.extend(0.0), y_axis.extend(0.0), z_axis.extend(0.0), position])
    }

    pub fn transform(&self) -> Transform {
        let [x, y, z, place] = self.0.map(Vec4::truncate);
        Transform { rotation: Mat3::from_cols(x, y, z), translation: place, scale: 1.0 }
    }

    /// The last numbers of the first three columns, where a body has its center of mass.
    pub fn center(&self) -> Vec3 {
        Vec3::new(self.0[0].w, self.0[1].w, self.0[2].w)
    }
}

/// The bits of a filter, as files and the game have them.
pub fn bits(filter: Filter) -> u32 {
    let Filter { layer, part, group, is_linked, is_off } = filter;
    u32::from(layer)
        | u32::from(part) << 8
        | u32::from(is_off) << 14
        | u32::from(is_linked) << 15
        | u32::from(group) << 16
}

/// A `hknpWorld`.
pub struct World<'a> {
    pub game: &'a Game,
    pub memory: Box<Memory>,
}

/// A `hknpPhysicsSystem`.
pub struct System(*mut Memory);

/// The offsets of lists in a `hknpWorld`.
pub mod lists {
    pub const BODIES: usize = 0x20;
    pub const LAST_BOUNDS: usize = 0x38;
    pub const ACTIVE: usize = 0x78;
    pub const SCHEDULED: usize = 0x98;
    pub const MOTIONS: usize = 0xe0;
    pub const CELLS: usize = 0x108;
}

/// The data of a `bhkPhysicsSystem`.
#[derive(Clone, Copy, Debug)]
pub struct Collision(*const c_void);

impl Collision {
    /// Where its `hknpPhysicsSystemData` is.
    pub fn address(self) -> *const c_void {
        self.0
    }

    /// Lets the game read such data. What it makes stays as long as the process.
    pub fn load(game: &Game, file: &[u8]) -> Self {
        const SOURCE: usize = 0x398;
        const DATA: usize = 0x10;
        game.havok();
        let mut bytes = [&(file.len() as u32).to_le_bytes(), file].concat();
        let source = Memory::new();
        let mut stream = Memory::new();
        stream.set(SOURCE, source.address());
        // SAFETY: the signatures of the constructor of `NiMemStream`, and of `CreateObject` and `LoadBinary` of
        // `bhkPhysicsSystem`, which reads from the source that a `NiStream` has here, and uses nothing else of it.
        let data = unsafe {
            let open: unsafe extern "win64" fn(*const Memory, *mut u8, usize) = game.function(0x1_41b4_0260);
            open(&raw const *source, bytes.as_mut_ptr(), bytes.len());
            let system = game.function::<unsafe extern "win64" fn() -> *const u8>(0x1_41d8_3830)();
            let load: unsafe extern "win64" fn(*const u8, *const Memory) = game.function(0x1_41d8_3730);
            load(system, &raw const *stream);
            system.add(DATA).cast::<*const c_void>().read()
        };
        assert!(!data.is_null(), "the game cannot load the collision");
        Self(data)
    }
}

/// An island of bodies that rest.
#[derive(Clone, Debug)]
pub struct Island {
    pub bodies: Vec<Number>,
    pub first: u16,
    pub is_marked: bool,
}

/// What has to be done for a body: its number, and bits.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Scheduled {
    pub body: Number,
    pub bits: u16,
    _pending: i32,
}

impl Scheduled {
    pub const WEIGHT: u16 = 8;
    pub const GONE: u16 = 0x10;
    pub const CONTACTS: u16 = 0x20;
}

impl<'a> World<'a> {
    /// Where the list of new pairs is in a `hknpCollisionCacheManager`.
    const NEW_PAIRS: usize = 0xc00;

    /// An empty world as the game makes them, but with Havok's own size. It is for several threads, and has 16 cells.
    pub fn new(game: &'a Game) -> Self {
        const ALLOCATOR: usize = 0x30;
        const GRAVITY: usize = 0x60;
        const BROAD_PHASE: usize = 0xa0;
        const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;

        let gravity = game.havok().gravity();
        let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of `hknpWorldCinfo`, `hknpBSBroadPhaseConfig` and `hknpWorld`, with the
        // allocator that the game made when it started Havok. The world keeps the configuration.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
            settings.set(ALLOCATOR, *game.global::<usize>(PERSISTENT_ALLOCATOR));
            settings.set(GRAVITY, vector(gravity));
            let layers = Box::leak(Memory::new());
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41dc_daf0)(layers);
            settings.set(BROAD_PHASE, &raw const *layers);
            let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_414b_a770);
            create(&raw mut *memory, &raw const *settings);
        }
        Self { game, memory }
    }

    /// A list of the world, by its offset.
    pub fn list<T>(&self, offset: usize) -> &[T] {
        // SAFETY: the callers name lists of this type, and nothing changes them while the world is borrowed.
        unsafe { list((&raw const *self.memory).cast(), offset) }
    }

    pub fn body(&self, body: Number) -> Body {
        // SAFETY: the list of bodies is as long as its room, of which only the first part counts as used.
        unsafe { self.memory.get::<*const Body>(lists::BODIES).add(body as usize).read() }
    }

    pub fn motion(&self, motion: Number) -> Motion {
        // SAFETY: as in `body`.
        unsafe { self.memory.get::<*const Motion>(lists::MOTIONS).add(motion as usize).read() }
    }

    /// The boxes of the last step.
    pub fn last_bounds(&self, body: Number) -> [[u16; 4]; 2] {
        // SAFETY: as in `body`.
        unsafe { self.memory.get::<*const [[u16; 4]; 2]>(lists::LAST_BOUNDS).add(body as usize).read() }
    }

    /// What a motion does by itself: part of gravity, highest speeds, damping, and below which speed it is calmed by how
    /// much.
    pub fn properties(&self, motion: &Motion) -> [f32; 7] {
        const LIBRARY: usize = 0x5d0;
        const ITEMS: usize = 0x28;
        const SIZE: usize = 16;
        // SAFETY: a `hknpMotionPropertiesLibrary` has a list of `hknpMotionProperties` here.
        let all: &[[f32; SIZE]] = unsafe { list(self.memory.get(LIBRARY), ITEMS) };
        let [_, _, gravity, _, linear_speed, angular_speed, linear, angular, calm_speed, calming, ..] =
            all[usize::from(motion.properties)];
        [gravity, linear_speed, angular_speed, linear, angular, calm_speed, calming]
    }

    /// Its `hknpDeactivationManager`.
    fn rest(&self) -> *mut c_void {
        self.memory.get(0x4a0)
    }

    /// How many steps a motion was looked at, and how often it stood still.
    pub fn rest_of(&self, motion: Number) -> [u8; 2] {
        const STATES: usize = 0x08;
        const SIZE: usize = 0x10;
        const STEPS: usize = 0x0a;
        // SAFETY: it has a list of `hknpDeactivationState` here, with one for each motion.
        unsafe {
            let states: &[[u8; SIZE]] = list(self.rest(), STATES);
            let state = states[motion as usize];
            [state[STEPS], state[STEPS + 1]]
        }
    }

    /// The islands of bodies that rest, by their numbers.
    pub fn island(&self, number: u32) -> Island {
        const ISLANDS: usize = 0x18;
        const BODIES: usize = 0x20;
        const FIRST: usize = 0x54;
        const IS_MARKED: usize = 0x59;
        // SAFETY: it has a list of addresses of `hknpDeactivatedIsland` here, which has these fields.
        unsafe {
            let island = list::<*const c_void>(self.rest(), ISLANDS)[number as usize];
            Island {
                bodies: list(island, BODIES).to_vec(),
                first: island.byte_add(FIRST).cast::<u16>().read(),
                is_marked: island.byte_add(IS_MARKED).cast::<u8>().read() != 0,
            }
        }
    }

    /// `forceIslandOfBodyToDeactivate`, which the next step does.
    pub fn let_rest(&mut self, body: Number) {
        // SAFETY: its signature.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut c_void, Number)>(0x1_4175_5c00)(self.rest(), body);
        }
    }

    /// Lets `listener` hear of each event of a kind. It gets a `hknpEventHandlerInput` and the event, whose bodies come after
    /// its first two numbers.
    pub fn listen<const N: usize>(
        &mut self,
        kind: i32,
        listener: unsafe extern "win64" fn(*const c_void, *const [u32; N]),
    ) {
        // SAFETY: the signatures of `getEventSignal`, and of the function that adds a listener to a signal.
        unsafe {
            let signal: unsafe extern "win64" fn(*mut Memory, i32) -> *mut c_void = self.game.function(0x1_414c_1b50);
            let signal = signal(self.address(), kind);
            type Listener<const N: usize> = unsafe extern "win64" fn(*const c_void, *const [u32; N]);
            let add: unsafe extern "win64" fn(*mut c_void, Listener<N>) = self.game.function(0x1_4042_4750);
            add(signal, listener);
        }
    }

    /// The pairs of bodies for which contacts are asked.
    pub fn new_pairs(&self) -> &[[Number; 2]] {
        // SAFETY: a `hknpCollisionCacheManager` has the list here.
        unsafe { list(self.memory.get(0x1f0), Self::NEW_PAIRS) }
    }

    /// The motions in a cell of the solver. The first one stands for all that never moves.
    pub fn cell(&self, cell: usize) -> &[Number] {
        // SAFETY: each cell is a list of numbers.
        unsafe { list((&raw const self.list::<[usize; 2]>(lists::CELLS)[cell]).cast(), 0) }
    }

    fn address(&mut self) -> *mut Memory {
        &raw mut *self.memory
    }

    /// Adds the bodies of a mesh at a place, in the order of the file.
    ///
    /// They get a group before they are in the world, as `bhkWorld::AddObject` gives it to them. Which one that is has
    /// its test in `havok`.
    pub fn add(&mut self, collision: Collision, pose: Pose, group: u16, is_resting: bool) -> System {
        const DO_NOT_ADD: i32 = 0;
        let place = Columns::place(pose);
        let system = Box::leak(Memory::new());
        // SAFETY: the signature of the constructor of `hknpPhysicsSystem`. The object stays as long as the process, as it
        // refers to the world.
        unsafe {
            type Create =
                unsafe extern "win64" fn(*mut Memory, *const c_void, *mut Memory, *const Columns<4>, i32, u8, i32);
            let create: Create = self.game.function(0x1_414d_e1f0);
            create(system, collision.address(), self.address(), &raw const place, DO_NOT_ADD, 0, 0);
        }
        let system = System(system);
        for &body in system.bodies() {
            let filter = self.body(body).filter & 0xffff | u32::from(group) << 16;
            self.set_filter(body, filter);
        }
        self.show(&system, is_resting);
        system
    }

    /// Lets the bodies of a system into the world.
    pub fn show(&mut self, system: &System, is_resting: bool) {
        const ADD_NOW: i32 = 1;
        // SAFETY: the signature of its `addToWorld`.
        unsafe {
            let add: unsafe extern "win64" fn(*mut Memory, i32, u8, i32) = self.game.function(0x1_414d_eb80);
            add(system.0, ADD_NOW, is_resting.into(), 1);
        }
    }

    /// Takes the bodies of a system out of the world.
    pub fn hide(&mut self, system: &System) {
        // SAFETY: the signature of its `removeFromWorld`.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_414d_ee10)(system.0) };
    }

    /// Lets the bodies of a system be gone for good.
    pub fn remove(&mut self, system: &System) {
        let bodies = system.bodies().to_vec();
        // SAFETY: the signature of `hknpWorld::destroyBodies`.
        unsafe {
            let destroy: unsafe extern "win64" fn(*mut Memory, *const Number, i32, i32) =
                self.game.function(0x1_414b_e860);
            destroy(self.address(), bodies.as_ptr(), bodies.len() as i32, 1);
        }
    }

    /// `setBodyTransform`. What rests beside it wakes by `waking`: 0 is nothing, 1 is all, and 2 is what is new or left.
    pub fn put(&mut self, body: Number, pose: Pose, waking: i32) {
        let place = Columns::place(pose);
        // SAFETY: its signature.
        unsafe {
            let put: unsafe extern "win64" fn(*mut Memory, Number, *const Columns<4>, i32) =
                self.game.function(0x1_414b_31f0);
            put(self.address(), body, &raw const place, waking);
        }
    }

    /// `setBodyOrientation`, around its origin or its center of mass.
    pub fn turn_to(&mut self, body: Number, to: Quat, is_around_center: bool, waking: i32) {
        let to = rotation(to);
        // SAFETY: its signature.
        unsafe {
            let turn: unsafe extern "win64" fn(*mut Memory, Number, *const Columns<1>, i32, i32) =
                self.game.function(0x1_414b_2f90);
            turn(self.address(), body, &raw const to, is_around_center.into(), waking);
        }
    }

    /// Calls a function that takes a body and some vectors.
    fn with_vectors<const N: usize>(&mut self, address: usize, body: Number, vectors: [Vec3; N]) {
        let vectors = vectors.map(vector);
        let at = |index: usize| vectors.get(index).map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: the callers name functions with this signature, of which some have only one vector.
        unsafe {
            type Call = unsafe extern "win64" fn(*mut Memory, Number, *const Columns<1>, *const Columns<1>);
            self.game.function::<Call>(address)(self.address(), body, at(0), at(1));
        }
    }

    pub fn set_speed(&mut self, body: Number, velocity: Vec3, spin: Vec3) {
        self.with_vectors(0x1_414b_3b40, body, [velocity, spin]);
    }

    /// `setBodyLinearVelocity`
    pub fn set_velocity(&mut self, body: Number, velocity: Vec3) {
        self.with_vectors(0x1_414b_3820, body, [velocity]);
    }

    /// `setBodyAngularVelocity`
    pub fn set_spin(&mut self, body: Number, spin: Vec3) {
        self.with_vectors(0x1_414b_3940, body, [spin]);
    }

    /// `getBodyVelocity`: how fast a body is, and how it turns.
    pub fn speed(&mut self, body: Number) -> [Vec3; 2] {
        let mut speed = [vector(Vec3::ZERO); 2];
        let [velocity, spin] = speed.each_mut().map(std::ptr::from_mut);
        // SAFETY: its signature.
        unsafe {
            let get: unsafe extern "win64" fn(*mut Memory, Number, *mut Columns<1>, *mut Columns<1>) =
                self.game.function(0x1_414b_3710);
            get(self.address(), body, velocity, spin);
        }
        speed.map(Columns::vector)
    }

    /// `getPointVelocity` of `hknpMotion`
    pub fn velocity_at(&self, motion: &Motion, point: Vec3) -> Vec3 {
        let (point, mut velocity) = (vector(point), vector(Vec3::ZERO));
        // SAFETY: its signature.
        unsafe {
            let get: unsafe extern "win64" fn(*const Motion, *const Columns<1>, *mut Columns<1>) =
                self.game.function(0x1_4174_ed00);
            get(motion, &raw const point, &raw mut velocity);
        }
        velocity.vector()
    }

    /// `setBodyPosition`
    pub fn set_position(&mut self, body: Number, position: Vec3, waking: i32) {
        let position = vector(position);
        // SAFETY: its signature.
        unsafe {
            let put: unsafe extern "win64" fn(*mut Memory, Number, *const Columns<1>, i32) =
                self.game.function(0x1_414b_2dd0);
            put(self.address(), body, &raw const position, waking);
        }
    }

    /// `setBodyShape` with the shape that a body has, which the game does not notice.
    pub fn set_same_shape(&mut self, body: Number) {
        let shape = self.body(body).shape;
        // SAFETY: its signature.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, Number, *const c_void) = self.game.function(0x1_414b_4880);
            set(self.address(), body, shape);
        }
    }

    /// `setBodyMaterial`, by the number of one that the world knows.
    pub fn set_material(&mut self, body: Number, material: u16) {
        // SAFETY: its signature.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, Number, u16, i32) = self.game.function(0x1_414b_4bd0);
            set(self.address(), body, material, 0);
        }
    }

    /// Gives a body a material of its own, which is the one that it has but for what `change` does to it. Its name is not
    /// there, so that each is another one.
    pub fn change_material(&mut self, body: Number, change: impl FnOnce(&Game, &mut Material)) {
        const LIBRARY: usize = 0x5c8;
        const ITEMS: usize = 0x28;
        let library: *mut c_void = self.memory.get(LIBRARY);
        // SAFETY: a `hknpMaterialLibrary` has a list of `hknpMaterial` here, and its `addEntry` has the place for its result
        // second.
        let number = unsafe {
            let mut material = list::<Material>(library, ITEMS)[usize::from(self.body(body).material)];
            material.name = 0;
            change(self.game, &mut material);
            let add: unsafe extern "win64" fn(*mut c_void, *mut u16, *const Material) =
                self.game.function(0x1_414b_1450);
            let mut number = 0;
            add(library, &raw mut number, &raw const material);
            number
        };
        self.set_material(body, number);
    }

    /// Lets what is behind a triangle go through it, as in each cell of the game: `TESObjectCELL::CreateWorld` gives a
    /// `hknpBackfaceCollisionModifier` to its world.
    pub fn open_backs(&mut self) {
        /// The virtual functions of a `hknpBackfaceCollisionModifier`, which has nothing else.
        const FUNCTIONS: usize = 0x1_42e3_d6c8;
        /// It looks at all contacts of what can be moved, after everything else that does.
        const MOVING: u32 = Body::DYNAMIC;
        const AFTER_ALL: i32 = 1;
        const MODIFIERS: usize = 0x150;

        let modifier = Box::leak(Memory::new());
        modifier.set(0, FUNCTIONS);
        // SAFETY: the signature of `addModifier` of the `hknpModifierManager` in the world.
        unsafe {
            let add: unsafe extern "win64" fn(*mut c_void, u32, *mut Memory, i32) = self.game.function(0x1_416a_4d30);
            add(self.memory.get(MODIFIERS), MOVING, modifier, AFTER_ALL);
        }
    }

    /// `setBodyMotionProperties`, by the number of some that the world knows.
    pub fn set_properties(&mut self, body: Number, properties: u16) {
        // SAFETY: its signature.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, Number, u16) = self.game.function(0x1_414b_4f00);
            set(self.address(), body, properties);
        }
    }

    pub fn push(&mut self, body: Number, impulse: Vec3) {
        self.with_vectors(0x1_414b_3e60, body, [impulse]);
    }

    pub fn turn(&mut self, body: Number, impulse: Vec3) {
        self.with_vectors(0x1_414b_3f60, body, [impulse]);
    }

    pub fn push_at(&mut self, body: Number, impulse: Vec3, point: Vec3) {
        self.with_vectors(0x1_414b_40e0, body, [impulse, point]);
    }

    pub fn set_velocity_at(&mut self, body: Number, velocity: Vec3, point: Vec3) {
        self.with_vectors(0x1_414b_3d70, body, [velocity, point]);
    }

    pub fn set_center(&mut self, body: Number, center: Vec3) {
        self.with_vectors(0x1_414b_4fb0, body, [center]);
    }

    /// Calls a function that takes a body and a number.
    fn with_number(&mut self, address: usize, body: Number, number: f32) {
        // SAFETY: the callers name functions with this signature.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory, Number, f32)>(address)(
                self.address(),
                body,
                number,
            );
        }
    }

    /// `setBodyMass`, and then what it forgets: to tell the bodies how the axes of their mass are turned, which are others
    /// if only the game moved it before. Without that, it would jump when it is moved next.
    pub fn set_mass(&mut self, body: Number, kilograms: f32) {
        let is_held = self.body(body).flags & Body::KEYFRAMED != 0;
        self.with_number(0x1_414b_5250, body, kilograms);
        if !is_held || kilograms <= 0.0 {
            return;
        }
        self.renew_axes(body);
    }

    /// Tells all bodies that are held together with one how the axes of their mass are turned.
    pub fn renew_axes(&mut self, body: Number) {
        let mut member = body;
        loop {
            let Body { motion, next, .. } = self.body(member);
            // SAFETY: the signatures of `updateMotionToBodyTransform` and `updateComCenteredBoundingRadius` of `hknpBody`, a
            // body of this world and its motion.
            unsafe {
                let body = self.memory.get::<*mut Body>(lists::BODIES).add(member as usize);
                let motion = self.memory.get::<*const Motion>(lists::MOTIONS).add(motion as usize);
                let turn: unsafe extern "win64" fn(*mut Body, *const Motion, *const c_void) =
                    self.game.function(0x1_414d_ae40);
                turn(body, motion, std::ptr::null());
                let measure: unsafe extern "win64" fn(*mut Body, *const Motion) = self.game.function(0x1_414d_afa0);
                measure(body, motion);
            }
            member = next;
            if member == body {
                break;
            }
        }
    }

    /// `reintegrateBody`
    pub fn take_back(&mut self, body: Number, part: f32) {
        self.with_number(0x1_414b_5f60, body, part);
    }

    pub fn look_ahead(&mut self, body: Number, margin: f32, velocity: Vec3) {
        let velocity = vector(velocity);
        // SAFETY: the signature of `setBodyCollisionLookAheadDistance`.
        unsafe {
            let look: unsafe extern "win64" fn(*mut Memory, Number, f32, *const Columns<1>) =
                self.game.function(0x1_414b_4d30);
            look(self.address(), body, margin, &raw const velocity);
        }
    }

    /// Gives a body the speed that `computeHardKeyFrame` says, which brings it somewhere.
    pub fn move_to(&mut self, body: Number, pose: Pose, seconds: f32) {
        let (place, turn) = (vector(pose.position / METER), rotation(pose.rotation));
        let [mut velocity, mut spin] = [vector(Vec3::ZERO); 2];
        // SAFETY: its signature.
        unsafe {
            type Compute = unsafe extern "win64" fn(
                *mut Memory,
                Number,
                *const Columns<1>,
                *const Columns<1>,
                f32,
                *mut Columns<1>,
                *mut Columns<1>,
            );
            let compute: Compute = self.game.function(0x1_414b_42b0);
            let (place, turn) = (&raw const place, &raw const turn);
            compute(self.address(), body, place, turn, seconds, &raw mut velocity, &raw mut spin);
        }
        self.set_speed(body, velocity.vector(), spin.vector());
    }

    /// `predictBodyTransform`
    pub fn predicted(&mut self, body: Number, seconds: f32) -> Transform {
        let mut place = Columns([Vec4::ZERO; 4]);
        // SAFETY: its signature.
        unsafe {
            let predict: unsafe extern "win64" fn(*mut Memory, Number, f32, *mut Columns<4>) =
                self.game.function(0x1_414b_eb80);
            predict(self.address(), body, seconds, &raw mut place);
        }
        place.transform()
    }

    /// Lets nothing move a body, by the motion 0.
    pub fn hold_still(&mut self, body: Number) {
        self.set_motion(body, 0);
    }

    /// Gives a body that nothing moved a motion with a mass, as `bhkNPCollisionObject::ForceNewDynamicMotion`. Without a
    /// mass, only the game moves it.
    pub fn let_move(&mut self, body: Number, kilograms: f32) {
        const SHAPE: usize = 0x00;
        const POSITION: usize = 0x30;
        const ORIENTATION: usize = 0x40;
        let known = self.body(body);
        let place = known.place.transform();
        let [mut description, mut settings] = [(); 2].map(|()| Memory::new());
        let mut motion = NONE;
        // SAFETY: the signatures of the constructors of `hknpBodyCinfo` and `hknpMotionCinfo`, of two functions of the
        // latter, and of `hknpWorld::createMotion`, with the place for its result second.
        unsafe {
            let game = self.game;
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_414d_b1e0)(&raw mut *description);
            description.set(SHAPE, known.shape);
            description.set(POSITION, vector(place.translation));
            description.set(ORIENTATION, rotation(Quat::from_mat3(&place.rotation)));
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4172_25a0)(&raw mut *settings);
            if kilograms > 0.0 {
                let weigh: unsafe extern "win64" fn(*mut Memory, *const Memory, i32, f32) =
                    game.function(0x1_4172_2940);
                weigh(&raw mut *settings, &raw const *description, 1, kilograms);
            } else {
                let hold: unsafe extern "win64" fn(*mut Memory, *const Memory, i32) = game.function(0x1_4172_3070);
                hold(&raw mut *settings, &raw const *description, 1);
            }
            let create: unsafe extern "win64" fn(*mut Memory, *mut Number, *const Memory) =
                game.function(0x1_414b_fd30);
            create(self.address(), &raw mut motion, &raw const *settings);
        }
        self.set_motion(body, motion);
    }

    fn set_motion(&mut self, body: Number, motion: Number) {
        /// Contacts are made anew at once.
        const NOW: i32 = 0;
        // SAFETY: the signature of `setBodyMotion`.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, Number, Number, i32) = self.game.function(0x1_414b_56f0);
            set(self.address(), body, motion, NOW);
        }
    }

    /// Lets a body collide with other things, by the [`bits`] of a filter.
    pub fn set_filter(&mut self, body: Number, filter: u32) {
        // SAFETY: the signature of `setBodyCollisionFilterInfo`.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, Number, u32, i32) = self.game.function(0x1_414b_4b10);
            set(self.address(), body, filter, 0);
        }
    }

    pub fn set_quality(&mut self, body: Number, quality: u8) {
        // SAFETY: the signature of `setBodyQuality`.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, Number, u8, i32) = self.game.function(0x1_414b_4c80);
            set(self.address(), body, quality, 0);
        }
    }

    pub fn allow_rest(&mut self, body: Number, is_allowed: bool) {
        // SAFETY: the signature of `setBodyDeactivationEnabled`.
        unsafe {
            let set: unsafe extern "win64" fn(*mut Memory, Number, bool) = self.game.function(0x1_414b_6050);
            set(self.address(), body, is_allowed);
        }
    }

    pub fn wake(&mut self, body: Number) {
        // SAFETY: the signature of `activateBody`.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory, Number)>(0x1_414c_08d0)(self.address(), body);
        }
    }

    /// `attachBodies`. `weighing` is 2 to keep the weight, and otherwise the whole is weighed before the next step.
    pub fn attach(&mut self, target: Number, bodies: &[Number], weighing: i32) {
        // SAFETY: its signature.
        unsafe {
            let attach: unsafe extern "win64" fn(*mut Memory, Number, *const Number, i32, i32) =
                self.game.function(0x1_414b_eea0);
            attach(self.address(), target, bodies.as_ptr(), bodies.len() as i32, weighing);
        }
    }

    /// `detachBodies`. `weighing` is 0 to take the weight of the body away, 1 to weigh the others anew, and 2 to keep it.
    pub fn detach(&mut self, body: Number, weighing: i32) {
        // SAFETY: its signature.
        unsafe {
            let detach: unsafe extern "win64" fn(*mut Memory, *const Number, i32, i32) =
                self.game.function(0x1_414b_f2d0);
            detach(self.address(), &raw const body, 1, weighing);
        }
    }

    /// What the start of a step does to bodies: weighs, frees numbers, and wakes what is marked.
    pub fn prepare(&mut self) {
        const BODIES: usize = 0x10;
        const MOTIONS: usize = 0xd8;
        let scheduled = self.list::<Scheduled>(lists::SCHEDULED).to_vec();
        // SAFETY: the signatures of `rebuildMotionMassProperties`, `freeDestroyedBodyIds`, `deleteMarkedMotions` and
        // `activateMarkedIslands`, the last three of parts of the world.
        unsafe {
            let weigh: unsafe extern "win64" fn(*mut Memory, Number, i32) = self.game.function(0x1_414b_ff50);
            for todo in scheduled {
                // The game marks the properties of what is fixed or moved by it, so that nobody weighs that.
                let is_moved = self.body(todo.body).flags & (Body::STATIC | Body::KEYFRAMED) == 0;
                if is_moved && todo.bits & Scheduled::GONE == 0 && todo.bits & Scheduled::WEIGHT != 0 {
                    weigh(self.address(), self.body(todo.body).motion, 0);
                }
            }
            let free: unsafe extern "win64" fn(*mut c_void) -> i32 = self.game.function(0x1_416e_4450);
            free(self.address().byte_add(BODIES).cast());
            let free: unsafe extern "win64" fn(*mut c_void) -> i32 = self.game.function(0x1_4175_f480);
            free(self.address().byte_add(MOTIONS).cast());
            let wake: unsafe extern "win64" fn(*mut c_void, bool) = self.game.function(0x1_4175_60a0);
            wake(self.rest(), true);
        }
    }

    /// Lets the tree of boxes know where bodies of the world are now, by taking them out and putting them in again. The
    /// game only does that in a step, and finds neighbors by old boxes until then.
    pub fn refresh(&mut self, bodies: &[Number]) {
        const TREE: usize = 0x178;
        let tree: *mut c_void = self.memory.get(TREE);
        let all: *mut Body = self.memory.get(lists::BODIES);
        // SAFETY: the signatures of `removeBodies` and `addBodies` of `hknpHybridBroadPhase`.
        unsafe {
            type Change = unsafe extern "win64" fn(*mut c_void, *const Number, i32, *mut Body);
            for change in [0x1_4178_ad70, 0x1_4178_a9f0] {
                self.game.function::<Change>(change)(tree, bodies.as_ptr(), bodies.len() as i32, all);
            }
        }
    }

    /// What is left of a step without time: `updatePreviousAabbsOfActiveBodies` after the contacts were found,
    /// `resetPreviousAabbsAndFlagsOfStaticBodies`, and `clearAllScheduledBodyChanges`. The step also empties the list of new
    /// pairs when it has looked for their contacts.
    pub fn finish(&mut self) {
        const BODIES: usize = 0x10;
        // SAFETY: a `hknpCollisionCacheManager` has the list here, whose second part says how long it is.
        unsafe { self.memory.get::<*mut u32>(0x1f0).byte_add(Self::NEW_PAIRS + size_of::<usize>()).write(0) };
        for address in [0x1_416e_4c60, 0x1_416e_4d20, 0x1_416e_5250] {
            // SAFETY: the signature of all three, which are functions of the `hknpBodyManager` in the world.
            unsafe {
                let change: unsafe extern "win64" fn(*mut c_void) = self.game.function(address);
                change(self.address().byte_add(BODIES).cast());
            }
        }
    }

    /// `shiftBroadPhase`
    pub fn recenter(&mut self, center: Vec3) -> Vec3 {
        let (center, mut real) = (vector(center), vector(Vec3::ZERO));
        // SAFETY: its signature. There need be no list for what is outside then.
        unsafe {
            let shift: unsafe extern "win64" fn(*mut Memory, *const Columns<1>, *mut Columns<1>, *mut c_void) =
                self.game.function(0x1_414c_1d00);
            shift(self.address(), &raw const center, &raw mut real, std::ptr::null_mut());
        }
        real.vector()
    }
}

impl System {
    /// The numbers of its bodies.
    pub fn bodies(&self) -> &[Number] {
        const BODIES: usize = 0x20;
        // SAFETY: a `hknpPhysicsSystem` has the list here.
        unsafe { list(self.0.cast_const().cast(), BODIES) }
    }
}

/// Reads a list of Havok at an offset of an object.
///
/// # Safety
///
/// There must be one with items of this type, and nothing may change it meanwhile.
pub unsafe fn list<'a, T>(object: *const c_void, offset: usize) -> &'a [T] {
    // SAFETY: the caller vouches for it. An array is an address and a count.
    unsafe {
        let list = object.byte_add(offset);
        let count = *list.byte_add(8).cast::<i32>();
        if count <= 0 { &[] } else { slice::from_raw_parts(*list.cast::<*const T>(), count as usize) }
    }
}
