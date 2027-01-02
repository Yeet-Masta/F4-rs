//! Meshes that the game itself has loaded, whose bodies are in a world of its own physics engine.
//!
//! Lengths are in units of the game, if nothing else is said.

use std::{ffi::c_void, sync::Once};

use f4_core::maths::Transform;
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_oracle::{data, game::Game, scenes::SceneObject, shading::Memory};
use f4_physics::{METER, Motion};
use glam::{Mat3, Vec3, Vec4};

use super::havok::{self, Body, Columns, Number, half, vector};

/// Meshes of an archive with bodies, for which a test is `wanted`.
pub fn meshes(every: usize, wanted: impl Fn(&Nif) -> bool) -> Vec<(String, Vec<u8>, Nif)> {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let is_mesh = |entry: &&f4_formats::archive::Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    let mut meshes = Vec::new();
    for entry in archive.entries().iter().filter(is_mesh).step_by(every) {
        let data = archive.read(entry).unwrap();
        // Some are of newer versions, which the game does not read either.
        let Ok(mesh) = Nif::read(&data) else { continue };
        let has_bodies = mesh.blocks.iter().any(|block| matches!(block, Block::BhkNPCollisionObject(_)));
        if has_bodies && wanted(&mesh) {
            meshes.push((data::path_of(entry).to_owned(), data, mesh));
        }
    }
    meshes
}

/// Whether the test lets the game load blocks of a class.
fn is_loaded(class: &str) -> bool {
    const BODIES: [&str; 3] = ["bhkNPCollisionObject", "bhkPhysicsSystem", "bhkRagdollSystem"];
    matches!(class, "NiNode" | "BSFadeNode" | "BSXFlags") || BODIES.contains(&class)
}

/// A `bhkWorld` as far as bodies need it, with a `hknpWorld`.
pub struct Stage<'a> {
    pub physics: havok::World<'a>,
    world: Box<Memory>,
}

impl<'a> Stage<'a> {
    const SECONDS: usize = 0x1_4654_2c2c;
    const AHEAD: usize = 0x1_4654_2c24;

    pub fn new(game: &'a Game) -> Self {
        const PHYSICS: usize = 0x60;
        const MODE: usize = 0x15c;
        const OWNER: usize = 0x6d0;
        const ADD_NOW: i32 = 1;
        const LIBRARY: usize = 0x5d0;
        const ITEMS: usize = 0x28;
        const FLAGS: usize = 1;
        const IS_NEVER_WEIGHED: u32 = 2;
        const FIXED: usize = 0;
        const KEYFRAMED: usize = 2;
        let (mut physics, mut world) = (havok::World::new(game), Memory::new());
        world.set(PHYSICS, physics.memory.address());
        world.set(MODE, ADD_NOW);
        physics.memory.set(OWNER, world.address());
        // SAFETY: the library of `hknpMotionProperties`, which has its list here. `bhkWorld` marks these two, so that nobody
        // weighs what never moves or is moved by the game.
        unsafe {
            let all = *physics.memory.get::<*const *mut [u32; 16]>(LIBRARY).byte_add(ITEMS);
            for index in [FIXED, KEYFRAMED] {
                (*all.add(index))[FLAGS] |= IS_NEVER_WEIGHED;
            }
        }
        Self { physics, world }
    }

    /// How long a step is, and how much later than the last one the frame is shown.
    pub fn set_times(&self, seconds: f32, ahead: f32) {
        // SAFETY: `bhkWorld::fPhysicsUpdateTimeS` and `fPhysicsUpdateRemainderS`.
        unsafe {
            self.physics.game.global::<f32>(Self::SECONDS).write(seconds);
            self.physics.game.global::<f32>(Self::AHEAD).write(ahead);
        }
    }

    /// `bhkWorld::AddObjects` with all that is below an object.
    pub fn add(&self, object: SceneObject) {
        // SAFETY: its signature. Nobody else wants to see what is added.
        unsafe {
            type Add = unsafe extern "win64" fn(usize, usize, bool, bool, u32, bool, *const c_void) -> bool;
            let add: Add = self.physics.game.function(0x1_41d7_0a50);
            add(self.world.address(), object.address(), true, false, 0, true, std::ptr::null());
        }
    }

    /// `AddObjectsAndMoveController`, for meshes that say that they have bodies: the object goes along with its first body.
    pub fn add_and_go_along(&self, object: SceneObject) {
        // SAFETY: its signature.
        unsafe {
            let add: unsafe extern "win64" fn(usize, usize, usize) -> bool = self.physics.game.function(0x1_41d7_0b30);
            add(self.world.address(), object.address(), object.address());
        }
    }

    /// Calls a function that takes an object.
    pub fn with_object(&self, address: usize, object: SceneObject) {
        // SAFETY: the callers name functions with this signature, some of which do not look at the last arguments.
        unsafe {
            let call: unsafe extern "win64" fn(usize, usize, usize, usize) = self.physics.game.function(address);
            call(object.address(), 0, 0, 0);
        }
    }

    /// Calls a function that takes an object and two numbers.
    pub fn with_numbers(&self, address: usize, object: SceneObject, first: u32, second: u32) {
        // SAFETY: as above.
        unsafe {
            let call: unsafe extern "win64" fn(usize, u32, u32) = self.physics.game.function(address);
            call(object.address(), first, second);
        }
    }

    /// Calls a function that takes an object and a float.
    pub fn with_real(&self, address: usize, object: SceneObject, number: f32) {
        // SAFETY: as above.
        unsafe {
            let call: unsafe extern "win64" fn(usize, f32) = self.physics.game.function(address);
            call(object.address(), number);
        }
    }

    /// Calls a function that takes an object, a vector of Havok and whether that replaces the old one.
    pub fn with_vector(&self, address: usize, object: SceneObject, way: Vec3, replaces: bool) {
        let way = vector(way);
        // SAFETY: as above.
        unsafe {
            let call: unsafe extern "win64" fn(usize, *const Columns<1>, bool) = self.physics.game.function(address);
            call(object.address(), &raw const way, replaces);
        }
    }

    /// `bhkUtilFunctions::UpdateBodyVelocities`, with a mark for a world that is not locked.
    pub fn lead(&self, object: SceneObject) {
        let mut mark = Memory::new();
        // SAFETY: its signature. A `bhkAutoWorldMark` has the world first, and how it is locked.
        unsafe {
            let lead: unsafe extern "win64" fn(usize, *mut Memory) = self.physics.game.function(0x1_41d8_c620);
            lead(object.address(), &raw mut *mark);
        }
    }

    /// `bhkUtilFunctions::SyncInstanceTo3d`
    pub fn put(&self, object: SceneObject) {
        // SAFETY: its signature.
        unsafe {
            let put: unsafe extern "win64" fn(usize, usize) = self.physics.game.function(0x1_41d8_c540);
            put(object.address(), self.world.address());
        }
    }

    /// `bhkUtilFunctions::CalculateTotalCenterOfMass`, in meters.
    pub fn center_of_mass(&self, object: SceneObject) -> (Vec3, f32) {
        let (mut center, mut mass) = (vector(Vec3::ZERO), 0.0);
        // SAFETY: its signature.
        unsafe {
            let sum: unsafe extern "win64" fn(usize, *mut Columns<1>, *mut f32) =
                self.physics.game.function(0x1_41d8_ce00);
            sum(object.address(), &raw mut center, &raw mut mass);
        }
        (center.vector(), mass)
    }

    /// `bhkUtilFunctions::AttachBodies`
    pub fn attach(&mut self, target: Number, others: &[Number]) {
        #[repr(C)]
        struct List(*const Number, i32, i32);
        let list = List(others.as_ptr(), others.len() as i32, others.len() as i32);
        // SAFETY: its signature, with a `hkArray` of bodies.
        unsafe {
            let attach: unsafe extern "win64" fn(*mut Memory, Number, *const List) =
                self.physics.game.function(0x1_41d8_dae0);
            attach(&raw mut *self.physics.memory, target, &raw const list);
        }
    }

    /// `bhkUtilFunctions::GatherAttachedAndConstrainedSystemBodies`
    pub fn connected(&self, body: Number) -> Vec<Number> {
        const NOT_OWNED: u32 = 1 << 31;
        let mut list = Memory::new();
        list.set(0xc, NOT_OWNED);
        // SAFETY: its signature. Havok fills the array, which is never freed.
        unsafe {
            let gather: unsafe extern "win64" fn(*const Memory, Number, *mut Memory) =
                self.physics.game.function(0x1_41d8_eae0);
            gather(&raw const *self.physics.memory, body, &raw mut *list);
            havok::list((&raw const *list).cast(), 0).to_vec()
        }
    }
}

/// A mesh that the game has loaded.
pub struct Thing<'a> {
    pub game: &'a Game,
    pub root: SceneObject<'a>,
    /// All its objects, each directly before all that is below it.
    pub objects: Vec<SceneObject<'a>>,
}

/// A `bhkNPCollisionObject`.
#[derive(Clone, Copy)]
pub struct Tie<'a> {
    game: &'a Game,
    object: SceneObject<'a>,
}

impl<'a> Thing<'a> {
    /// Lets the game load a mesh with its objects and bodies.
    pub fn load(game: &'a Game, file: &[u8]) -> Self {
        static READY: Once = Once::new();
        game.havok();
        READY.call_once(|| {
            // The first scene lets the game know the classes that all meshes have.
            game.load_scene(file.to_vec(), |class| matches!(class, "NiNode" | "BSFadeNode"));
            // SAFETY: the signature of `NiStream::RegisterLoader`, with the functions that make these objects.
            unsafe {
                let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
                register(c"BSXFlags".as_ptr(), 0x1_41ca_dd80);
                register(c"bhkNPCollisionObject".as_ptr(), 0x1_41d7_eb20);
                register(c"bhkPhysicsSystem".as_ptr(), 0x1_41d8_3830);
                register(c"bhkRagdollSystem".as_ptr(), 0x1_41d8_5020);
            }
        });
        let root = game.load_scene(file.to_vec(), is_loaded);
        Self { game, root, objects: root.all() }
    }

    /// The objects with a body, each with its own place in the list of all.
    pub fn ties(&self) -> Vec<(usize, Tie<'a>)> {
        let ties = self.objects.iter().enumerate().map(|(index, object)| (index, tie(self.game, *object)));
        ties.filter_map(|(index, tie)| Some((index, tie?))).collect()
    }

    /// Gives all bodies another size, as cloning a mesh does.
    pub fn scale(&self, size: f32) {
        let mut done = Vec::new();
        for (_, tie) in self.ties() {
            if !done.contains(&tie.system()) {
                done.push(tie.system());
                tie.scale_system(size);
            }
        }
    }
}

impl<'a> Thing<'a> {
    /// Takes an object off with all that is below it, so that it stays where it is in the world.
    pub fn split_off(&mut self, index: usize) -> Self {
        const PARENT: usize = 0x28;
        const CHILDREN: usize = 0x128;
        const COUNT: usize = 0x132;
        let (game, root) = (self.game, self.objects[index]);
        // SAFETY: the signatures of `RemovePhysicsSubSystemFromWorld` and `CreateUniquePhysicsSystem`. An object has its
        // parent here, and a node a list of its children, in which some can be missing.
        unsafe {
            for address in [0x1_41d8_bcd0, 0x1_41d8_bbd0] {
                game.function::<unsafe extern "win64" fn(usize) -> bool>(address)(root.address());
            }
            let parent = root.at(PARENT);
            let children: *mut usize = parent.get(CHILDREN);
            for child in 0..usize::from(parent.get::<u16>(COUNT)) {
                if *children.add(child) == root.address() {
                    *children.add(child) = 0;
                }
            }
            root.set(PARENT, 0_usize);
        }
        root.place(&place(root, WORLD));
        self.objects = self.root.all();
        Self { game, root, objects: root.all() }
    }

    /// `bhkUtilFunctions::MoveFirstCollisionObjectToRoot`
    pub fn tie_first_to_root(&self) {
        // SAFETY: its signature. Without an object to begin at, it takes the root.
        unsafe {
            let tie: unsafe extern "win64" fn(usize, usize) = self.game.function(0x1_41d8_e900);
            tie(self.root.address(), 0);
        }
    }

    /// `bhkUtilFunctions::MoveCollisionToNewObject`
    pub fn hand_over(&self, to: &Self) {
        // SAFETY: its signature.
        unsafe {
            let hand_over: unsafe extern "win64" fn(usize, usize) = self.game.function(0x1_41d8_d080);
            hand_over(self.root.address(), to.root.address());
        }
    }

    /// The first object with a body from one down, and the highest one from there up to the root.
    pub fn outer_ties(&self, index: usize) -> [Option<usize>; 2] {
        const OBJECT: usize = 0x10;
        let place = |address: usize| self.objects.iter().position(|object| object.address() == address);
        let object = self.objects[index].address();
        // SAFETY: the signatures of `FindFirstCollisionObject` and `FindRootCollisionObject`. What the first one finds has its
        // object here.
        unsafe {
            let first: unsafe extern "win64" fn(usize) -> usize = self.game.function(0x1_41d8_ce70);
            let highest: unsafe extern "win64" fn(usize, usize) -> usize = self.game.function(0x1_41d8_d040);
            let first = first(object);
            let first = (first != 0).then(|| *((first + OBJECT) as *const usize));
            [first.and_then(place), place(highest(object, self.root.address()))]
        }
    }
}

/// The `bhkNPCollisionObject` of an object, if it has one.
pub fn tie<'a>(game: &'a Game, object: SceneObject<'a>) -> Option<Tie<'a>> {
    const COLLISION: usize = 0x100;
    // SAFETY: everything that has a place has the address of its collision here.
    let collision = unsafe { object.at(COLLISION) };
    (collision.address() != 0 && collision.is("bhkNPCollisionObject")).then_some(Tie { game, object: collision })
}

/// Where an object is: `LOCAL` or `WORLD`.
pub fn place(object: SceneObject, offset: usize) -> Transform {
    // SAFETY: everything that has a place has two `NiTransform` at these offsets.
    let [x, y, z, last]: [Vec4; 4] = unsafe { object.get(offset) };
    let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
    Transform { rotation, translation: last.truncate(), scale: last.w }
}

pub const LOCAL: usize = 0x30;
pub const WORLD: usize = 0x70;

/// `bhkUtilFunctions::GetFaceUp` and `GetLeftUp` of an object itself.
pub fn sides_up(game: &Game, object: SceneObject) -> [bool; 2] {
    [0x1_41d8_f4a0, 0x1_41d8_f480].map(|address| {
        // SAFETY: their signature, without the name of a bone.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(address)(object.address(), 0) }
    })
}

impl Tie<'_> {
    const FLAGS: usize = 0x18;
    const SYSTEM: usize = 0x20;
    /// Where a `bhkPhysicsSystem` has its `hknpPhysicsSystemData`.
    const DATA: usize = 0x10;

    pub fn flags(self) -> u16 {
        // SAFETY: a `NiCollisionObject` of Bethesda's has its flags here.
        unsafe { self.object.get(Self::FLAGS) }
    }

    pub fn add_flag(self, flag: u16) {
        // SAFETY: as above.
        unsafe { self.object.set(Self::FLAGS, self.flags() | flag) };
    }

    /// The address of its `bhkPhysicsSystem`.
    fn system(self) -> usize {
        // SAFETY: a `bhkNPCollisionObject` has it here.
        unsafe { self.object.get(Self::SYSTEM) }
    }

    /// The number of its body in the world.
    pub fn body(self) -> Option<Number> {
        let mut body = havok::NONE;
        // SAFETY: the signature of `bhkNPCollisionObject::GetBodyId`, with the place for its result second.
        unsafe {
            let find: unsafe extern "win64" fn(usize, *mut Number) -> *const Number = self.game.function(0x1_41d7_f7c0);
            find(self.object.address(), &raw mut body);
        }
        (body != havok::NONE).then_some(body)
    }

    /// Asks one of its functions that only take the object.
    pub fn is(self, address: usize) -> bool {
        // SAFETY: the callers name functions with this signature.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize) -> bool>(address)(self.object.address()) }
    }

    /// Asks one that answers with a float.
    pub fn number(self, address: usize) -> f32 {
        // SAFETY: as above.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize) -> f32>(address)(self.object.address()) }
    }

    /// `SetMotionType`
    pub fn set_motion(self, motion: Motion) {
        let number = match motion {
            Motion::Fixed => 0,
            Motion::Dynamic => 1,
            Motion::Keyframed => 2,
        };
        // SAFETY: its signature.
        unsafe {
            let set: unsafe extern "win64" fn(usize, i32) = self.game.function(0x1_41d7_ebe0);
            set(self.object.address(), number);
        }
    }

    /// `ForceNoSync`
    pub fn put_apart(self) {
        // SAFETY: its signature.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize)>(0x1_41d7_ef70)(self.object.address()) };
    }

    /// Gives the whole system another size with the game's `ScaleSystem`.
    fn scale_system(self, size: f32) {
        // SAFETY: a `bhkPhysicsSystem` has its data here.
        unsafe { self.object.at(Self::SYSTEM).set(Self::DATA, scaled(self.game, self.data(), size)) };
    }

    /// Its `hknpPhysicsSystemData`.
    pub fn data(self) -> *const c_void {
        // SAFETY: as above.
        unsafe { self.object.at(Self::SYSTEM).get(Self::DATA) }
    }
}

/// A `hknpPhysicsSystemData` in another size. It stays as long as the process.
pub fn scaled(game: &Game, data: *const c_void, size: f32) -> *const c_void {
    #[repr(C, align(16))]
    struct Number([f32; 4]);
    let size = Number([size; 4]);
    let new = Box::leak(Memory::new());
    // SAFETY: the signatures of the constructor of `hknpPhysicsSystemData` and of `ScaleSystem`.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory) -> usize>(0x1_4005_de80)(new);
        let scale: unsafe extern "win64" fn(*mut Memory, *const c_void, *const Number) -> *const c_void =
            game.function(0x1_41d8_5e50);
        scale(new, data, &raw const size)
    }
}

/// `bhkUtilFunctions::CanAddToCombinedShape`, for all bodies of a `hknpPhysicsSystemData`.
pub fn can_be_joined(game: &Game, data: *const c_void) -> bool {
    const BODIES: usize = 0x40;
    const SIZE_OF_BODY: usize = 0x60;
    // SAFETY: its signature. The data has a list of `hknpBodyCinfo` here, which begin with their shapes.
    unsafe {
        let can_be: unsafe extern "win64" fn(*const c_void) -> bool = game.function(0x1_41d8_c7c0);
        let bodies: &[[u8; SIZE_OF_BODY]] = havok::list(data, BODIES);
        bodies.iter().all(|body| can_be(body.as_ptr().cast::<*const c_void>().read_unaligned()))
    }
}

/// One body with all shapes of some others, by the game's `TGenerateCombinedShape`. They are those of a
/// `hknpPhysicsSystemData`, and so is what comes out.
pub fn joined(game: &Game, data: *const c_void) -> Option<*const c_void> {
    /// Where the data has its `hkArray` of `hknpBodyCinfo`.
    const BODIES: usize = 0x40;
    const CONSTRAINTS: usize = 0x50;
    const SIZE_OF_DATA: usize = 0x78;
    const SIZE_OF_BODY: usize = 0x60;
    const SHAPE: usize = 0x00;
    const MOTION: usize = 0x0c;
    const POSITION: usize = 0x30;
    const ORIENTATION: usize = 0x40;

    let mut middle = vector(Vec3::ZERO);
    let [new, body] = [(); 2].map(|()| Box::leak(Memory::new()));
    // SAFETY: the signature of `TGenerateCombinedShape`, for a list with the layout of a `hkLocalArray`. The new data is a
    // copy with one body, which is that of the first in all but its shape and place.
    unsafe {
        let bodies = data.byte_add(BODIES);
        let join: unsafe extern "win64" fn(*const c_void, *mut Columns<1>) -> *const c_void =
            game.function(0x1_41d9_1a30);
        let shape = join(bodies, &raw mut middle);
        if shape.is_null() {
            return None;
        }
        std::ptr::from_mut(new).cast::<u8>().copy_from(data.cast(), SIZE_OF_DATA);
        std::ptr::from_mut(body).cast::<u8>().copy_from(*bodies.cast::<*const u8>(), SIZE_OF_BODY);
        body.set(SHAPE, shape);
        body.set(MOTION, havok::NONE);
        body.set(POSITION, middle);
        body.set(ORIENTATION, [0.0_f32, 0.0, 0.0, 1.0]);
    }
    new.set(BODIES, body.address());
    new.set(BODIES + 8, 1_i32);
    new.set(CONSTRAINTS + 8, 0_i32);
    Some(std::ptr::from_ref(new).cast())
}

/// What a body of the game is like, in units of the game.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub place: Transform,
    pub motion: Motion,
    pub kilograms: f32,
    pub center: Vec3,
    pub inertia: Mat3,
    pub velocity: Vec3,
    pub spin: Vec3,
    /// How fast it was before the last step.
    pub last_velocity: Vec3,
    pub filter: u32,
    pub is_awake: bool,
}

impl Stage<'_> {
    pub fn state(&mut self, number: Number) -> State {
        let body = self.physics.body(number);
        let motion = self.physics.motion(body.motion);
        let [velocity, spin] = self.physics.speed(number);
        let place = body.place.transform();
        let [x, y, z, mass] = motion.inverse.map(half);
        let axes = Mat3::from_quat(motion.axes.rotation());
        let mover = match body.flags {
            flags if flags & Body::STATIC != 0 => Motion::Fixed,
            flags if flags & Body::KEYFRAMED != 0 => Motion::Keyframed,
            _ => Motion::Dynamic,
        };
        let rests = body.index != havok::NONE && body.flags & (Body::ACTIVE | Body::STATIC) == 0;
        let is_waking = rests && self.physics.island(body.index).is_marked;
        State {
            place: Transform { translation: place.translation * METER, ..place },
            motion: mover,
            kilograms: if mover == Motion::Dynamic { mass.recip() } else { 0.0 },
            center: motion.center.vector() * METER,
            inertia: axes * Mat3::from_diagonal(Vec3::new(x, y, z)) * axes.transpose(),
            velocity: velocity * METER,
            spin,
            last_velocity: motion.last_velocity.vector() * METER,
            filter: body.filter,
            is_awake: body.flags & Body::ACTIVE != 0 || is_waking,
        }
    }

    /// The bodies that are held together with one, from the first one on.
    pub fn ring(&self, number: Number) -> Vec<Number> {
        let body = self.physics.body(number);
        if body.flags & Body::STATIC != 0 {
            return vec![number];
        }
        let mut ring = vec![self.physics.motion(body.motion).first];
        loop {
            let next = self.physics.body(ring[ring.len() - 1]).next;
            if next == ring[0] {
                return ring;
            }
            ring.push(next);
        }
    }
}
