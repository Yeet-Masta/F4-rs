//! Whole controllers of the game: a `bhkCharProxyController` and a `bhkCharRigidBodyController`, in a world of Havok.

use std::ffi::c_void;

use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{METER, character::Kind};
use glam::{Quat, Vec3, Vec4};

use crate::{
    original::{Columns, World, list, vector},
    original_controller::{at, flag},
    original_walker::{Contact, Footfall},
    theirs::{Collided, SECONDS},
};

/// Where the fields are that only whole controllers have.
pub mod field {
    pub const CENTER: usize = 0x1a0;
    pub const RADIUS: usize = 0x370;
    pub const LENGTH: usize = 0x374;
    pub const HEIGHT: usize = 0x348;
    pub const STEP_HEIGHT: usize = 0x424;
    pub const PITCH: usize = 0x334;
    pub const ROLL: usize = 0x338;
    pub const LEAN_PART: usize = 0x33c;
}

/// Where a `bhkCharacterController` has its functions.
mod slot {
    pub const POSITION: usize = 0x198;
    pub const VELOCITY: usize = 0x1c8;
    pub const CHECK: usize = 0x1d8;
}

/// What somebody is like in the game, as `FillCharacterControllerCInfo` says it.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub kind: Kind,
    pub filter: u32,
    pub scale: f32,
    pub acrobatics: f32,
    pub priority: u32,
    pub pitches: bool,
    pub rolls: bool,
    pub feet: Vec3,
    /// The middle and half of the size of a `BSBound`, in units of the game.
    pub bound: Option<[Vec3; 2]>,
}

/// What a frame is asked to do, a `MoveData`.
#[repr(C, align(16))]
struct MoveData {
    angle: Vec4,
    way: Vec4,
    seconds: f32,
    speed: f32,
    is_visible: bool,
    is_deferred: bool,
    goes_up: bool,
}

/// Somebody who walks in the game.
pub struct Actor<'a> {
    game: &'a Game,
    memory: Box<Memory>,
    kind: Kind,
}

/// Says to the game how long its step is, as `bhkWorld::SetDeltaTime` would.
pub fn set_time(game: &Game) {
    const FRAME: usize = 0x1_4654_2c18;
    const STEP: usize = 0x1_4654_2c1c;
    const WHOLE: usize = 0x1_4654_2c2c;
    const STEPS: usize = 0x1_4654_2c34;
    // SAFETY: three numbers and a count.
    unsafe {
        for address in [FRAME, STEP, WHOLE] {
            *game.global::<f32>(address) = SECONDS;
        }
        *game.global::<u32>(STEPS) = 1;
    }
}

/// A `bhkWorld` around a world of Havok, which finds it again through that.
pub fn world_of(world: &mut World) -> Box<Memory> {
    const OWNER: usize = 0x6d0;
    /// How it adds bodies. At once is 1.
    const MODE: usize = 0x15c;
    let mut memory = crate::original_controller::bhk_world(world);
    memory.set(MODE, 1_i32);
    world.memory.set(OWNER, memory.address());
    memory
}

/// Gives each body of a world something that it belongs to, a `bhkNPCollisionObject` of which only the count of those who hold
/// it is ever asked. Controllers do not push what belongs to nothing.
pub fn objects_of(world: &mut World) -> Vec<Box<Memory>> {
    const BODIES: usize = 0x20;
    const BODY: usize = 0x90;
    const OWNER: usize = 0x88;
    const COUNT: usize = 0x08;
    let mut objects = Vec::new();
    // The first body is the world itself.
    while world.body(objects.len() as u32 + 1).flags != 0 {
        let mut object = Memory::new();
        object.set(COUNT, 1_000_000_u32);
        objects.push(object);
        let bodies: *mut u8 = world.memory.get(BODIES);
        // SAFETY: the body is there, as it was just read.
        unsafe { bodies.add(objects.len() * BODY + OWNER).cast::<usize>().write(objects[objects.len() - 1].address()) };
    }
    objects
}

thread_local! {
    /// The `BSBound` that the next controller is made from.
    static BOUND: std::cell::RefCell<Box<Memory>> = std::cell::RefCell::new(Memory::new());
}

/// `BSBound::Find`
pub extern "win64" fn find_bound(_: usize) -> usize {
    BOUND.with_borrow(|bound| bound.address())
}

/// Stands for what looks for collision in a skeleton, and for what nobody has to hear.
pub extern "win64" fn nothing(_: usize, _: usize, _: usize) -> usize {
    0
}

/// Something that a moving shape meets, a `hknpCollisionResult`.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub struct Result {
    _place: [u32; 8],
    fraction: f32,
    _rest: [u32; 15],
}

const _: () = assert!(size_of::<Result>() == 0x60);

/// `hkAlgorithm::quickSortRecursive`, in the same order. The original leaves its list and crashes if something has no number for
/// where it is met, which happens with some meshes that were made badly.
///
/// # Safety
///
/// There has to be a list of results with these places.
pub unsafe extern "win64" fn sort(results: *mut Result, mut first: i32, last: i32, _: i32) {
    // SAFETY: the caller vouches for the list, and places stay between the first and the last one: all comparisons with what is
    // no number are false, so that both ends stop there.
    unsafe {
        let fraction = |place: i32| (*results.offset(place as isize)).fraction;
        loop {
            let (mut low, mut high) = (first, last);
            let middle = fraction((first + last) >> 1);
            loop {
                while fraction(low) < middle {
                    low += 1;
                }
                while middle < fraction(high) {
                    high -= 1;
                }
                if low <= high {
                    results.offset(low as isize).swap(results.offset(high as isize));
                    (low, high) = (low + 1, high - 1);
                }
                if low > high {
                    break;
                }
            }
            if first < high {
                sort(results, first, high, 0);
            }
            if low >= last {
                return;
            }
            first = low;
        }
    }
}

/// Stands for what asks whether somebody walks in this frame, and for what remembers it.
pub extern "win64" fn yes(_: usize, _: usize) -> usize {
    1
}

impl<'a> Actor<'a> {
    /// Where the controller begins. A shape is a listener first.
    fn offset(kind: Kind) -> usize {
        match kind {
            Kind::Shape => 0x10,
            Kind::Body => 0,
        }
    }

    pub fn new(game: &'a Game, world: &Memory, settings: &Settings) -> Self {
        const SHAPE_INFO: usize = 0x1_41dc_27e0;
        const BODY_INFO: usize = 0x1_41dc_98f0;
        const INIT: usize = 0x1_41d9_6830;
        const NEW_SHAPE: usize = 0x1_41dc_2910;
        const NEW_BODY: usize = 0x1_41dc_9a00;
        const ADD: usize = 0x1_41d9_8ca0;
        const CENTER_OF_BOUND: usize = 0x18;
        /// How many hold an object.
        const COUNT: usize = 0x08;

        let (make_info, make, position) = match settings.kind {
            Kind::Shape => (SHAPE_INFO, NEW_SHAPE, 0xb0),
            Kind::Body => (BODY_INFO, NEW_BODY, 0xd0),
        };
        let set = |is_set: bool, flag: u32| if is_set { flag } else { 0 };
        let object = Box::leak(Memory::new());
        let [mut info, mut memory] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of both `Cinfo`, whose fields are set at their places, of their `Init`,
        // and of the constructors of both controllers. All objects are smaller than their places.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(make_info)(&raw mut *info);
            if let Some([center, half_size]) = settings.bound {
                BOUND.with_borrow_mut(|bound| bound.set(CENTER_OF_BOUND, [center, half_size]));
                info.set(0x08, object.address());
            }
            info.set(0x10, settings.filter);
            info.set(0x18, world.address());
            info.set(0x20, settings.acrobatics);
            info.set(0x44, settings.scale);
            info.set(0x4c, settings.priority);
            info.set(0x64, set(settings.pitches, 1 << 25) | set(settings.rolls, 1 << 26));
            info.set(position, vector(Vec3::ZERO));
            game.function::<unsafe extern "win64" fn(*mut Memory)>(INIT)(&raw mut *info);
            let make: unsafe extern "win64" fn(*mut Memory, *mut Memory) = game.function(make);
            make(&raw mut *memory, &raw mut *info);
        }
        // Others count that they hold them, and destroy them when nobody does any more. Here it is the test that has them.
        memory.set(Self::offset(settings.kind) + COUNT, 1_000_000_u32);
        let mut actor = Self { game, memory, kind: settings.kind };
        // SAFETY: the signature of `SetWorld`.
        unsafe {
            let add: unsafe extern "win64" fn(*mut c_void, *const Memory) = game.function(ADD);
            add(actor.controller(), world);
        }
        actor.put(settings.feet);
        actor
    }

    fn controller(&mut self) -> *mut c_void {
        // SAFETY: the object is larger than that.
        unsafe { (&raw mut *self.memory).byte_add(Self::offset(self.kind)).cast() }
    }

    /// One of its virtual functions.
    ///
    /// # Safety
    ///
    /// The type has to be that of the function.
    unsafe fn method<F: Copy>(&self, slot: usize) -> F {
        let functions: usize = self.get(0);
        // SAFETY: the object begins with the address of the table of its functions.
        unsafe { std::ptr::with_exposed_provenance::<F>(functions + slot).read() }
    }

    pub fn get<T: Copy>(&self, field: usize) -> T {
        self.memory.get(Self::offset(self.kind) + field)
    }

    pub fn set<T>(&mut self, field: usize, value: T) {
        self.memory.set(Self::offset(self.kind) + field, value);
    }

    /// Puts their feet somewhere, in meters.
    pub fn put(&mut self, feet: Vec3) {
        const PUT: usize = 0x1_41d9_8640;
        let feet = vector(feet * METER);
        // SAFETY: the signature of `SetPosition`, in units of the game.
        unsafe {
            let put: unsafe extern "win64" fn(*mut c_void, *const Columns<1>) = self.game.function(PUT);
            put(self.controller(), &raw const feet);
        }
    }

    /// Where their feet are, in meters.
    pub fn feet(&mut self) -> Vec3 {
        let mut feet = vector(Vec3::ZERO);
        // SAFETY: the signature of `GetPositionImpl`.
        unsafe {
            let position: unsafe extern "win64" fn(*mut c_void, *mut Columns<1>, bool) = self.method(slot::POSITION);
            position(self.controller(), &raw mut feet, true);
        }
        feet.vector()
    }

    pub fn velocity(&mut self) -> Vec3 {
        let mut velocity = vector(Vec3::ZERO);
        // SAFETY: the signature of `GetLinearVelocityImpl`.
        unsafe {
            let get: unsafe extern "win64" fn(*mut c_void, *mut Columns<1>) = self.method(slot::VELOCITY);
            get(self.controller(), &raw mut velocity);
        }
        velocity.vector()
    }

    /// How deep they are in something, in meters. It is negative if they are, and can only be asked after they walked.
    pub fn room(&self) -> f32 {
        const BODY: usize = 0x470;
        const FOOTFALLS: usize = 0x68;
        let least = |distances: &mut dyn Iterator<Item = f32>| distances.fold(f32::MAX, f32::min);
        match self.kind {
            Kind::Shape => least(&mut self.touches().iter().map(|touch| touch.distance)),
            Kind::Body => {
                // SAFETY: a `hknpCharacterRigidBody` has a list of its contacts here.
                let footfalls: &[Footfall] = unsafe { list(self.get(BODY), FOOTFALLS) };
                least(&mut footfalls.iter().map(|footfall| footfall.normal.w))
            }
        }
    }

    /// What a shape touches, or is about to.
    pub fn touches(&self) -> Vec<Contact> {
        const PROXY: usize = 0x470;
        const TOUCHES: usize = 0x10;
        if self.kind == Kind::Body {
            return Vec::new();
        }
        // SAFETY: a `hknpCharacterProxy` has a list of its contacts here.
        unsafe { list(self.get(PROXY), TOUCHES).to_vec() }
    }

    pub fn flags(&self) -> u32 {
        self.get::<u32>(at::FLAGS) & (flag::SUPPORTED | flag::RISES | flag::LANDED)
    }

    /// `Move`, with a way seen from themselves in units of the game.
    pub fn steer(&mut self, heading: f32, way: Vec3) {
        const STEER: usize = 0x1_41d9_9830;
        let mut data = MoveData {
            angle: Vec4::new(0.0, 0.0, heading, 0.0),
            way: way.extend(0.0),
            seconds: SECONDS,
            speed: if way == Vec3::ZERO { 0.0 } else { 100.0 },
            is_visible: true,
            is_deferred: true,
            goes_up: false,
        };
        // SAFETY: its signature.
        unsafe {
            let steer: unsafe extern "win64" fn(*mut c_void, *mut MoveData) -> i32 = self.game.function(STEER);
            steer(self.controller(), &raw mut data);
        }
    }

    /// `CheckPenetration`: whether they are in something solid.
    pub fn is_stuck(&self) -> bool {
        // SAFETY: the signature of `CheckPenetrationImpl`.
        unsafe {
            let check: unsafe extern "win64" fn(*const c_void) -> bool = self.method(slot::CHECK);
            check(self.address())
        }
    }

    /// `CheckGoodPos`: whether there is room for them elsewhere. `hindrances` are dangers, actors, ground and buildings.
    pub fn has_room(&self, feet: Vec3, hindrances: [bool; 4]) -> bool {
        const CHECK: usize = 0x1_41d9_8730;
        let [dangers, actors, ground, buildings] = hindrances;
        let hindrances = [dangers, actors, ground, buildings, false];
        let feet = (feet * METER).to_array();
        // SAFETY: its signature, with a place in units of the game.
        unsafe {
            let check: unsafe extern "win64" fn(*const c_void, *const [f32; 3], *const [bool; 5], bool) -> bool =
                self.game.function(CHECK);
            check(self.address(), &raw const feet, &raw const hindrances, false)
        }
    }

    fn address(&self) -> *const c_void {
        // SAFETY: the object is larger than that.
        unsafe { (&raw const *self.memory).byte_add(Self::offset(self.kind)).cast() }
    }

    /// `BeforeWholePhysicsUpdate`, in which a shape walks.
    pub fn begin(&mut self, pushes: &mut PushOrders) {
        /// Where a shape has the list for what it does to others.
        const ORDERS: usize = 0x8b8;

        let function = match self.kind {
            Kind::Shape => 0x1_41dc_4350,
            Kind::Body => 0x1_41dc_a010,
        };
        if self.kind == Kind::Shape {
            self.memory.set(ORDERS, &raw mut *pushes.0.memory);
        }
        // SAFETY: the signatures of both, without a list for what should live until the end of the frame.
        unsafe {
            let begin: unsafe extern "win64" fn(*mut Memory, *mut c_void) = self.game.function(function);
            begin(&raw mut *self.memory, std::ptr::null_mut());
        }
        if self.kind == Kind::Shape {
            self.memory.set(ORDERS, 0_usize);
        }
    }

    /// `BetweenPhysicsCollideAndSolve`, in which a real body walks. What it wants to change waits in the orders.
    pub fn walk(&mut self, collided: &Collided, orders: &mut Orders) {
        /// Where a controller has its `hknpBSCharacterRigidBody`, and that has where its orders go.
        const BODY: usize = 0x470;
        const ORDERS: usize = 0xb0;

        if self.kind == Kind::Shape {
            return;
        }
        let body: *mut c_void = self.get(BODY);
        // SAFETY: its signature, with what the first half of this step made.
        unsafe {
            body.byte_add(ORDERS).cast::<*mut Memory>().write(&raw mut *orders.0.memory);
            let walk: unsafe extern "win64" fn(*mut Memory, *mut c_void, *mut c_void) =
                self.game.function(0x1_41dc_a050);
            walk(&raw mut *self.memory, collided.0, std::ptr::null_mut());
            body.byte_add(ORDERS).cast::<*mut Memory>().write(std::ptr::null_mut());
        }
    }

    /// `AfterWholePhysicsUpdate`
    pub fn end(&mut self) {
        let function = match self.kind {
            Kind::Shape => 0x1_41dc_4ae0,
            Kind::Body => 0x1_41dc_a1a0,
        };
        // SAFETY: as in `begin`.
        unsafe {
            let end: unsafe extern "win64" fn(*mut Memory, *mut c_void) = self.game.function(function);
            end(&raw mut *self.memory, std::ptr::null_mut());
        }
    }
}

/// What walking changes only after all have walked: a few lists for the thread that they walk on.
struct Later<const LISTS: usize> {
    memory: Box<Memory>,
    _rooms: [Vec<Memory>; LISTS],
}

impl<const LISTS: usize> Later<LISTS> {
    /// The size of a list, and where it has how many fit in and how many there are.
    const LIST: usize = 0x18;
    const FITS: usize = 0x08;
    const LENGTH: usize = 0x10;

    /// Lists with so much room that the game never has to allocate more, which it cannot do here.
    fn new() -> Self {
        /// A thing in them is smaller than this, in bytes.
        const SIZE: usize = 0x100;
        const MEMORIES: usize = 32;
        const FITS: u32 = (MEMORIES * size_of::<Memory>() / SIZE) as u32;
        let room = || (0..MEMORIES).map(|_| *Memory::new()).collect::<Vec<_>>();
        let (mut memory, rooms) = (Memory::new(), std::array::from_fn(|_| room()));
        for (list, room) in rooms.iter().enumerate() {
            memory.set(list * Self::LIST, room.as_ptr());
            memory.set(list * Self::LIST + Self::FITS, FITS);
        }
        Self { memory, _rooms: rooms }
    }

    /// Lets a function of the game go through the lists. After that, they are empty.
    fn carry_out(&mut self, game: &Game, function: usize) {
        let mut threads = Memory::new();
        threads.set(0, &raw mut *self.memory);
        threads.set(Self::LENGTH, 1_u32);
        // SAFETY: the signature of both functions that carry out something later, with a list that has only this thread.
        unsafe { game.function::<unsafe extern "win64" fn(*const Memory)>(function)(&raw const *threads) };
        for list in 0..LISTS {
            self.memory.set(list * Self::LIST + Self::LENGTH, 0_u32);
        }
    }
}

/// What shapes do to others, a `bhkCharProxyManager::ThreadLocalCharRBDeferredCmds`.
pub struct PushOrders(Later<4>);

impl PushOrders {
    pub fn new() -> Self {
        Self(Later::new())
    }

    /// `bhkCharProxyController::BeforeWholePhysicsUpdate_Finish`
    pub fn carry_out(&mut self, game: &Game) {
        self.0.carry_out(game, 0x1_41dc_4890);
    }
}

/// What real bodies want to change while contacts are solved, a `ThreadLocalCharRBDeferredCmds`.
pub struct Orders(Later<3>);

impl Orders {
    pub fn new() -> Self {
        Self(Later::new())
    }

    /// `hknpBSCharacterRigidBody::BetweenPhysicsCollideAndSolve_Finish`
    pub fn carry_out(&mut self, game: &Game) {
        self.0.carry_out(game, 0x1_41e1_e560);
    }
}

/// Which way somebody goes who looks somewhere, seen from themselves.
pub fn from_self(heading: f32, way: Vec3) -> Vec3 {
    Quat::from_rotation_z(-heading) * way
}
