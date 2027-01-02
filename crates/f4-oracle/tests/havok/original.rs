//! A world of the game's own Havok that says all about what a question finds: [`f4_oracle::havok`] has rays only, and
//! not which body they hit.
//!
//! Lengths are in meters.

use std::{ffi::c_void, ptr, slice};

use f4_core::maths::Transform;
use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{Filter, Layers};
use glam::{Mat3, Quat, Vec3, Vec4};

/// A `hkVector4f`, `hkTransformf` and `hkAabb`.
#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
struct Columns<const N: usize>([Vec4; N]);

/// Something that the game has found.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// The place of the body in the list that [`World::add`] returns. All bodies of a world are counted.
    pub body: usize,
    /// Which piece of its shape it is, as `shapes::keys` explains.
    pub key: u32,
    /// The point on its surface.
    pub point: Vec3,
    /// The direction away from there.
    pub normal: Vec3,
    /// The part of the way until there, or the distance.
    pub distance: f32,
    /// The surface, or 0 if it is that of the whole shape.
    pub surface: u32,
    /// Whether it is the back of a triangle, if the game can say so.
    pub is_back: Option<bool>,
}

/// A `hknpCollisionResult`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Found {
    position: Columns<1>,
    normal: Columns<1>,
    fraction: f32,
    query: Body,
    hit: Body,
    kind: u32,
    result: u32,
}

/// A `hknpCollisionResult::BodyInfo`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Body {
    id: u32,
    material: u16,
    key: u32,
    filter: u32,
    user_data: u64,
}

const _: () = assert!(size_of::<Found>() == 0x60);

/// A `hknpShape` of a mesh, or a ball.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape(pub *const c_void);

/// A world with bodies.
pub struct World<'a> {
    game: &'a Game,
    memory: Box<Memory>,
    /// Havok's numbers of the bodies.
    bodies: Vec<u32>,
}

/// How hard something is to move and to turn, in the world.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    /// The center of its mass.
    pub center: Vec3,
    /// How the axes are turned that [`inverse_inertia`](Self::inverse_inertia) is for.
    pub axes: Quat,
    pub inverse_inertia: Vec3,
    pub inverse_mass: f32,
}

/// A `hknpMotion`.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct RawMotion {
    center: [f32; 4],
    axes: [f32; 4],
    inverse_inertia_and_mass: [u16; 4],
    _rest: [u8; 0x58],
}

const _: () = assert!(size_of::<RawMotion>() == 0x80);

/// The data of a `bhkPhysicsSystem`.
#[derive(Clone, Copy, Debug)]
pub struct Collision(pub *const c_void);

/// How many squares a `hknpHeightFieldShape` has, and how its keys name them.
#[derive(Clone, Copy, Debug)]
pub struct Squares {
    /// From west to east.
    pub columns: u32,
    /// From north to south.
    pub rows: u32,
    bits: u8,
    bits_of_column: u32,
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

impl Squares {
    /// Which triangle a key names, as ours count them.
    pub fn triangle(self, key: u32) -> u32 {
        let Self { columns, rows, bits, bits_of_column } = self;
        let key = key >> (32 - u32::from(bits));
        let (half, column) = (key & 1, key >> 1 & ((1 << bits_of_column) - 1));
        let row = key >> (bits_of_column + 1);
        assert!(column < columns && row < rows, "{key:#x} is no square of {self:?}");
        ((rows - 1 - row) * columns + column) * 2 + half
    }
}

impl Squares {
    /// How many points they have.
    pub fn points(self) -> u32 {
        (self.columns + 1) * (self.rows + 1)
    }
}

impl Shape {
    /// The squares of ground.
    pub fn squares(self) -> Squares {
        const BITS: usize = 0x12;
        const SIZE: usize = 0xa0;
        // SAFETY: a `hknpHeightFieldShape` has the bits of its keys here, its size and the bits for each part of it.
        unsafe {
            let [columns, rows, bits_of_column, _] = self.0.byte_add(SIZE).cast::<[u32; 4]>().read();
            Squares { columns, rows, bits: self.0.byte_add(BITS).cast::<u8>().read(), bits_of_column }
        }
    }
}

impl Columns<4> {
    fn place(place: &Transform) -> Self {
        let Mat3 { x_axis, y_axis, z_axis } = place.rotation;
        Self([x_axis.extend(0.0), y_axis.extend(0.0), z_axis.extend(0.0), place.translation.extend(1.0)])
    }
}

impl Columns<1> {
    fn vector(vector: Vec3) -> Self {
        Self([vector.extend(0.0)])
    }
}

/// Reads an array of Havok at an offset of an object.
///
/// # Safety
///
/// There must be one with items of this type, and nothing may change it meanwhile.
unsafe fn array<'a, T>(object: *const c_void, offset: usize) -> &'a [T] {
    // SAFETY: the caller vouches for it. An array is an address and a count.
    unsafe {
        let array = object.byte_add(offset);
        let count = *array.byte_add(8).cast::<i32>();
        if count <= 0 { &[] } else { slice::from_raw_parts(*array.cast::<*const T>(), count as usize) }
    }
}

impl Collision {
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

    /// The bits of the filters of its bodies.
    pub fn filters(self) -> Vec<u32> {
        const BODIES: usize = 0x40;
        // SAFETY: as in `shapes`. The bits are behind the shape, a number, two halves and a third one.
        unsafe { array::<[[u32; 4]; 6]>(self.0, BODIES) }.iter().map(|body| body[1][1]).collect()
    }

    /// Where its bodies are.
    pub fn places(self) -> Vec<Vec3> {
        const BODIES: usize = 0x40;
        // SAFETY: as in `shapes`. The place is the fourth vector of each.
        unsafe { array::<[Vec4; 6]>(self.0, BODIES) }.iter().map(|body| body[3].truncate()).collect()
    }

    /// The friction that holds and that slows, and the bounce of its first material.
    pub fn material(self) -> [f32; 3] {
        const MATERIALS: usize = 0x10;
        const FRICTION: usize = 0x12;
        // SAFETY: a `hknpPhysicsSystemData` has the address of its materials here, each with three upper halves of numbers.
        let [slows, holds, bounce] = unsafe {
            let first = *self.0.byte_add(MATERIALS).cast::<*const c_void>();
            first.byte_add(FRICTION).cast::<[u16; 3]>().read_unaligned()
        };
        [holds, slows, bounce].map(|half| f32::from_bits(u32::from(half) << 16))
    }

    /// The shapes of its bodies.
    pub fn shapes(self) -> Vec<Shape> {
        /// The size of a `hknpBodyCinfo`, which starts with its shape.
        type NewBody = [*const c_void; 12];
        const BODIES: usize = 0x40;
        // SAFETY: a `hknpPhysicsSystemData` has the list here, and nothing changes it.
        unsafe { array::<NewBody>(self.0, BODIES) }.iter().map(|body| Shape(body[0])).collect()
    }
}

/// A ball around the origin.
pub fn ball(game: &Game, radius: f32) -> Shape {
    let center = Columns::vector(Vec3::ZERO);
    // SAFETY: the signature of `hknpSphereShape::createSphereShape`.
    Shape(unsafe {
        let create: unsafe extern "win64" fn(*const Columns<1>, f32) -> *const c_void = game.function(0x1_4157_8260);
        create(&raw const center, radius)
    })
}

/// Everything that is near a line.
pub fn capsule(game: &Game, ends: [Vec3; 2], radius: f32) -> Shape {
    let [start, end] = ends.map(Columns::vector);
    // SAFETY: the signature of `hknpCapsuleShape::createCapsuleShape`.
    Shape(unsafe {
        type Create = unsafe extern "win64" fn(*const Columns<1>, *const Columns<1>, f32) -> *const c_void;
        let create: Create = game.function(0x1_4165_83f0);
        create(&raw const start, &raw const end, radius)
    })
}

/// Sets what collides with what in the game's `bhkCollisionFilter`.
pub fn set_layers(game: &Game, layers: &Layers) {
    const LAYERS: usize = 0x1a0;
    const TRIGGERS: usize = 0x3a0;
    let filter = collision_filter(game);
    // SAFETY: `iLayerFlagA` and `ulTriggerVolume` are here. Tests have the game to themselves.
    unsafe {
        filter.byte_add(LAYERS).cast::<[u64; 64]>().write(layers.collides);
        filter.byte_add(TRIGGERS).cast::<u64>().write(layers.triggers);
    }
}

/// Sets the layers and the groups in the game's `bhkCollisionFilter` as they are before any plugin is loaded.
pub fn reset_layers(game: &Game) {
    // SAFETY: the signature of `bhkCollisionFilter::InitFlags`.
    unsafe { game.function::<unsafe extern "win64" fn(*mut c_void)>(0x1_41d8_9200)(collision_filter(game)) };
    set_last_group(game, 10);
}

/// Lets the game take the records of layers, one after the other: number, flags, and the places of those that they
/// collide with in this list. Returns what it makes of them.
pub fn take_layers(game: &Game, records: &[(u32, u32, Vec<usize>)]) -> Layers {
    const INDEX: usize = 0x38;
    const FLAGS: usize = 0x40;
    const LAYERS: usize = 0x1a0;
    /// Which layers have been taken, by `bhkCollisionFilter::SetLayerData`.
    const TAKEN: usize = 0x1_459d_b6a0;

    let mut forms: Vec<_> = records.iter().map(|_| Memory::new()).collect();
    let addresses: Vec<_> = forms.iter().map(|form| form.address()).collect();
    let lists: Vec<Vec<usize>> =
        records.iter().map(|(_, _, others)| others.iter().map(|&other| addresses[other]).collect()).collect();
    for ((form, (index, flags, _)), others) in forms.iter_mut().zip(records).zip(&lists) {
        const OTHERS: usize = 0x50;
        const COUNT: usize = 0x60;
        form.set(INDEX, *index);
        form.set(FLAGS, *flags);
        form.set(OTHERS, others.as_ptr());
        form.set(COUNT, others.len() as u32);
    }
    let filter = collision_filter(game);
    // SAFETY: the signature of `ApplyEditorDataFunctor`, which has the bits of triggers and sensors, and a
    // `BGSCollisionLayer` with all that it reads. Tests have the game to themselves.
    unsafe {
        *game.global::<u64>(TAKEN) = 0;
        let mut kinds = [0_u64; 2];
        let take: unsafe extern "win64" fn(*mut [u64; 2], *const Memory) -> i32 = game.function(0x1_4063_4ae0);
        for form in &forms {
            take(&raw mut kinds, &raw const **form);
        }
        Layers { collides: filter.byte_add(LAYERS).cast::<[u64; 64]>().read(), triggers: kinds[0] }
    }
}

/// Sets the last group that the game gave to something.
fn set_last_group(game: &Game, group: u16) {
    const LAST: usize = 0x1c;
    // SAFETY: the filter has it here.
    unsafe { collision_filter(game).byte_add(LAST).cast::<u32>().write(group.into()) };
}

/// Lets `bhkWorld::AddObject` add a thing whose bodies have these filters, and returns the filters that they get. Of the
/// bodies, there is only what has the filter.
pub fn add_thing(game: &mut Game, filters: &[u32]) -> Vec<u32> {
    const FILTER: usize = 0x100;
    const IN_WORLD: usize = 0x60;
    const SET_FILTER: usize = 48;

    extern "win64" fn nothing(_: usize) {}
    /// Stands for `GetCollisionFilterInfo`, which returns an object.
    unsafe extern "win64" fn filter_of(body: *const Memory, place: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a body of ours and a place for the result.
        unsafe { place.write((*body).get(FILTER)) };
        place
    }
    /// Stands for `SetCollisionFilterInfo`.
    unsafe extern "win64" fn set_filter(body: *mut Memory, filter: u32) -> bool {
        // SAFETY: as above.
        unsafe { (*body).set(FILTER, filter) };
        true
    }

    let mut functions = [nothing as *const c_void; 64];
    functions[SET_FILTER] = set_filter as *const c_void;
    let inner = Memory::new();
    let mut world = Memory::new();
    world.set(IN_WORLD, inner.address());
    let mut data = Memory::new();
    data.set(0, world.address());
    let mut bodies: Vec<_> = filters
        .iter()
        .map(|&filter| {
            let mut body = Memory::new();
            body.set(0, functions.as_ptr());
            body.set(FILTER, filter);
            body
        })
        .collect();
    // SAFETY: the signature of `bhkWorld::AddObject`. It locks the world, and calls the functions of the body.
    unsafe {
        game.with_replaced(0x1_41d8_0640, filter_of as *const c_void, |game| {
            let add: unsafe extern "win64" fn(*mut Memory, *mut Memory) = game.function(0x1_41d7_1c50);
            bodies.iter_mut().for_each(|body| add(&raw mut **body, &raw mut *data));
        });
    }
    bodies.iter().map(|body| body.get(FILTER)).collect()
}

fn collision_filter(game: &Game) -> *mut c_void {
    // SAFETY: the address of `bhkCollisionFilter`, which the game made when it started Havok.
    let filter = unsafe { *game.global::<*mut c_void>(0x1_458e_0ad8) };
    assert!(!filter.is_null(), "the game has no filter");
    filter
}

/// Whether two bodies collide, by `bhkCollisionFilter::IsCollisionEnabled`.
pub fn collide(game: &Game, one: Filter, other: Filter) -> bool {
    // SAFETY: its signature.
    unsafe {
        let collide: unsafe extern "win64" fn(*const c_void, u32, u32) -> bool = game.function(0x1_41d8_8e60);
        collide(collision_filter(game), bits(one), bits(other))
    }
}

/// Whether a question that names layers finds a body, by `hknpBSCustomCollisionFilter::IsCollisionEnabled`.
pub fn finds(game: &Game, own: Filter, layers: u64, body: Filter) -> bool {
    /// What the game gives to the question itself.
    const QUESTION: u32 = u32::MAX;
    const LAYERS: usize = 0x18;
    const OWN: usize = 0x20;
    let mut filter = Memory::new();
    filter.set(LAYERS, layers);
    filter.set(OWN, bits(own));
    // SAFETY: its signature. It reads the two fields and a flag after them.
    unsafe {
        let finds: unsafe extern "win64" fn(*const Memory, u32, u32) -> bool = game.function(0x1_41d8_b950);
        finds(&raw const *filter, QUESTION, bits(body))
    }
}

/// A `hknpAllHitsCollector`.
struct Collector<'a> {
    game: &'a Game,
    memory: Box<Memory>,
}

impl<'a> Collector<'a> {
    const LIMIT: usize = 0x10;
    const HITS: usize = 0x20;
    const FIRST: usize = 0x30;

    /// A collector of what is not farther than `limit`.
    fn new(game: &'a Game, limit: f32) -> Self {
        const FUNCTIONS: usize = 0x1_42c4_cec8;
        const CAPACITY: usize = 0x2c;
        /// Ten items that are in the object itself, and are not freed.
        const TEN_INSIDE: u32 = 1 << 31 | 10;
        let mut memory = Memory::new();
        memory.set(0, FUNCTIONS);
        memory.set(Self::LIMIT, [limit; 4]);
        let first = memory.address() + Self::FIRST;
        memory.set(Self::HITS, first);
        memory.set(CAPACITY, TEN_INSIDE);
        Self { game, memory }
    }

    fn address(&mut self) -> *mut c_void {
        (&raw mut *self.memory).cast()
    }

    /// What it has, the nearest first.
    fn hits(&self, bodies: &[u32], is_back: impl Fn(*const c_void) -> Option<bool>) -> Vec<Hit> {
        // SAFETY: the list of a collector, which Havok has filled.
        let found: &[Found] = unsafe { array((&raw const *self.memory).cast(), Self::HITS) };
        let hit = |found: &Found| Hit {
            body: bodies.iter().position(|&body| body == found.hit.id).expect("a body of this world"),
            key: found.hit.key,
            point: found.position.0[0].truncate(),
            normal: found.normal.0[0].truncate(),
            distance: found.fraction,
            surface: found.hit.user_data as u32,
            is_back: is_back(ptr::from_ref(found).cast()),
        };
        let mut hits: Vec<_> = found.iter().map(hit).collect();
        hits.sort_by(|one, other| one.distance.total_cmp(&other.distance));
        hits
    }
}

impl Drop for Collector<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of its destructor, which frees a list that has outgrown the object.
        unsafe {
            let destroy: unsafe extern "win64" fn(*mut c_void) = self.game.function(0x1_4006_5550);
            destroy(self.address());
        }
    }
}

impl<'a> World<'a> {
    /// An empty world with what the game uses for filters and surfaces.
    pub fn new(game: &'a Game) -> Self {
        const ALLOCATOR: usize = 0x30;
        const IS_MULTITHREADED: usize = 0x50;
        const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;
        const CODEC: usize = 0x1_4654_34b8;

        game.havok();
        let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of `hknpWorldCinfo` and `hknpWorld`, and of `setShapeTagCodec`, with
        // the allocator and the `hknpBSShapeCodec` that the game made when it started Havok.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
            settings.set(ALLOCATOR, *game.global::<usize>(PERSISTENT_ALLOCATOR));
            settings.set(IS_MULTITHREADED, false);
            let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_414b_a770);
            create(&raw mut *memory, &raw const *settings);
            let codec = *game.global::<*const c_void>(CODEC);
            assert!(!codec.is_null(), "the game has no codec for surfaces");
            let set: unsafe extern "win64" fn(*mut Memory, *const c_void) = game.function(0x1_4151_f340);
            set(&raw mut *memory, codec);
        }
        Self { game, memory, bodies: Vec::new() }
    }

    /// `bhkUtilFunctions::GetMaterialForShape`: the surface of a piece of a shape, whose number is in a hit.
    pub fn surface(&self, shape: Shape, key: u32) -> u32 {
        // SAFETY: its signature.
        unsafe {
            let surface: unsafe extern "win64" fn(*const c_void, u32) -> u32 = self.game.function(0x1_41d8_c310);
            surface(shape.0, key)
        }
    }

    /// Adds the bodies of a mesh at a place, in the order of the file.
    pub fn add(&mut self, collision: Collision, place: &Transform) {
        const DO_NOT_ADD: i32 = 0;
        const ADD_NOW: i32 = 1;
        const ACTIVATE: i32 = 1;
        /// What `bhkWorld` asks for.
        const DEFAULT: i32 = 5;
        const BODIES: usize = 0x20;

        assert_eq!(place.scale, 1.0, "bodies cannot be scaled");
        let place = Columns::place(place);
        let system = Box::leak(Memory::new());
        // SAFETY: the signatures of the constructor of `hknpPhysicsSystem`, which has a list of its bodies here, and of its
        // `addToWorld`. The object stays as long as the process, as it refers to the world.
        unsafe {
            type Create = unsafe extern "win64" fn(
                *mut Memory,
                *const c_void,
                *mut Memory,
                *const Columns<4>,
                i32,
                u8,
                i32,
            ) -> usize;
            let create: Create = self.game.function(0x1_414d_e1f0);
            create(system, collision.0, &raw mut *self.memory, &raw const place, DO_NOT_ADD, 0, DEFAULT);
            let add: unsafe extern "win64" fn(*mut Memory, i32, u8, i32) = self.game.function(0x1_414d_eb80);
            add(system, ADD_NOW, 0, ACTIVATE);
            self.bodies.extend(array::<u32>((&raw const *system).cast(), BODIES));
        }
    }

    /// Lets `ask` ask the world, and returns what a collector has then that takes nothing beyond `limit`. `is_back` is the
    /// address of the function of the game that knows the backs of triangles.
    fn ask(&self, limit: f32, is_back: Option<usize>, ask: impl FnOnce(*const Memory, *mut c_void)) -> Vec<Hit> {
        const PHYSICS: usize = 0x60;
        let mut collector = Collector::new(self.game, limit);
        ask(&raw const *self.memory, collector.address());
        let mut world = Memory::new();
        world.set(PHYSICS, self.memory.address());
        collector.hits(&self.bodies, |found| {
            // SAFETY: the signature of both functions, which take a hit and the `bhkWorld` that has this world.
            let ask: unsafe extern "win64" fn(*const c_void, *const Memory) -> bool =
                unsafe { self.game.function(is_back?) };
            // SAFETY: as above.
            Some(unsafe { ask(found, &raw const *world) })
        })
    }

    /// All that a ray meets.
    pub fn ray(&self, from: Vec3, to: Vec3) -> Vec<Hit> {
        /// `bhkUtilFunctions::IsRaycastResultBackfaceHit`
        const IS_BACK: usize = 0x1_41d8_d220;
        let [from, to] = [from, to].map(Columns::vector);
        let mut query = Memory::new();
        self.ask(1.0, Some(IS_BACK), |world, collector| {
            // SAFETY: the signatures of the constructor of `hknpRayCastQuery` and of `hknpWorld::castRay`.
            unsafe {
                type Create = unsafe extern "win64" fn(*mut Memory, *const Columns<1>, *const Columns<1>);
                let create: Create = self.game.function(0x1_4023_7980);
                create(&raw mut *query, &raw const from, &raw const to);
                let cast: unsafe extern "win64" fn(*const Memory, *const Memory, *mut c_void) =
                    self.game.function(0x1_4151_fc50);
                cast(world, &raw const *query, collector);
            }
        })
    }

    /// Which part of a ray is before the first thing that it meets, as fast as the game finds it.
    pub fn first(&self, collector: &mut Nearest, from: Vec3, to: Vec3) -> Option<f32> {
        const FRACTION: usize = 0x40;
        const HAS_HIT: usize = 0x80;
        let [from, to] = [from, to].map(Columns::vector);
        let Nearest { query, hit } = collector;
        // SAFETY: as in `ray`, and the signature of the constructor of `hknpClosestHitCollector`.
        unsafe {
            type Create = unsafe extern "win64" fn(*mut Memory, *const Columns<1>, *const Columns<1>);
            let create: Create = self.game.function(0x1_4023_7980);
            create(&raw mut **query, &raw const from, &raw const to);
            self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4001_f8a0)(&raw mut **hit);
            let cast: unsafe extern "win64" fn(*const Memory, *const Memory, *mut Memory) =
                self.game.function(0x1_4151_fc50);
            cast(&raw const *self.memory, &raw const **query, &raw mut **hit);
        }
        (hit.get::<u8>(HAS_HIT) != 0).then(|| hit.get(FRACTION))
    }

    /// All that a solid shape meets on its way.
    pub fn sweep(&self, shape: Shape, place: &Transform, to: Vec3) -> Vec<Hit> {
        /// `bhkUtilFunctions::IsShapecastResultBackfaceHit`
        const IS_BACK: usize = 0x1_41d8_d5e0;
        let [from, to] = [place.translation, to].map(Columns::vector);
        let rotation = Columns::place(place);
        let mut query = Memory::new();
        self.ask(1.0, Some(IS_BACK), |world, collector| {
            // SAFETY: the signatures of the constructor of `hknpShapeCastQuery` and of `hknpWorld::castShape`. A rotation is
            // the start of a transform, and there need be no second collector.
            unsafe {
                type Create =
                    unsafe extern "win64" fn(*mut Memory, *const c_void, *const Columns<1>, *const Columns<1>);
                let create: Create = self.game.function(0x1_4006_5000);
                create(&raw mut *query, shape.0, &raw const from, &raw const to);
                type Cast = unsafe extern "win64" fn(
                    *const Memory,
                    *const Memory,
                    *const Columns<4>,
                    *mut c_void,
                    *const c_void,
                );
                let cast: Cast = self.game.function(0x1_4151_fd40);
                cast(world, &raw const *query, &raw const rotation, collector, ptr::null());
            }
        })
    }

    /// The closest points of all that is within a distance of a solid shape.
    pub fn closest(&self, shape: Shape, place: &Transform, distance: f32) -> Vec<Hit> {
        const MATERIAL: usize = 0x08;
        const SHAPE: usize = 0x20;
        const DISTANCE: usize = 0x28;
        let place = Columns::place(place);
        let mut query = Memory::new();
        query.set(MATERIAL, u16::MAX);
        query.set(SHAPE, shape.0);
        query.set(DISTANCE, distance);
        self.ask(distance, None, |world, collector| {
            // SAFETY: the signature of `hknpWorld::getClosestPoints`, and a `hknpClosestPointsQuery` with these fields.
            unsafe {
                let ask: unsafe extern "win64" fn(*const Memory, *const Memory, *const Columns<4>, *mut c_void) =
                    self.game.function(0x1_4151_ff30);
                ask(world, &raw const *query, &raw const place, collector);
            }
        })
    }

    /// The places of the bodies whose boxes touch the one between two corners, in the order of the list.
    pub fn bodies_in(&self, low: Vec3, high: Vec3) -> Vec<usize> {
        const MATERIAL: usize = 0x08;
        const BOUNDS: usize = 0x20;
        /// Says that the list is not freed by Havok.
        const NOT_OWNED: u32 = 1 << 31;
        const CAPACITY: usize = 0x0c;

        let mut query = Memory::new();
        query.set(MATERIAL, u16::MAX);
        query.set(BOUNDS, Columns([low, high].map(|corner| corner.extend(0.0))));
        let mut found = Memory::new();
        found.set(CAPACITY, NOT_OWNED);
        // SAFETY: the signature of `hknpWorld::queryAabb`, a `hknpAabbQuery` with these fields, and an empty list.
        let found: &[u32] = unsafe {
            let ask: unsafe extern "win64" fn(*const Memory, *const Memory, *mut Memory) =
                self.game.function(0x1_4151_f470);
            ask(&raw const *self.memory, &raw const *query, &raw mut *found);
            array((&raw const *found).cast(), 0)
        };
        (0..self.bodies.len()).filter(|&body| found.contains(&self.bodies[body])).collect()
    }

    /// What moves a body, if something can.
    pub fn motion(&self, body: usize) -> Option<Motion> {
        const BODIES: usize = 0x20;
        const SIZE_OF_BODY: usize = 0x90;
        const MOTION_OF_BODY: usize = 0x68;
        const MOTIONS: usize = 0xe0;

        // SAFETY: a `hknpWorld` has the addresses of its `hknpBody`s and `hknpMotion`s here, and a body the number of its
        // motion. The first motion is for all that is fixed.
        let motion = unsafe {
            let body = self.memory.get::<*const u8>(BODIES).add(self.bodies[body] as usize * SIZE_OF_BODY);
            let motion = body.add(MOTION_OF_BODY).cast::<u32>().read() as usize;
            (motion != 0).then(|| self.memory.get::<*const RawMotion>(MOTIONS).add(motion).read())
        };
        // These are the upper halves of numbers with 32 bits.
        let half = |half: u16| f32::from_bits(u32::from(half) << 16);
        motion.map(|motion| {
            let [x, y, z, inverse_mass] = motion.inverse_inertia_and_mass.map(half);
            Motion {
                center: motion.center[..3].try_into().map(Vec3::from_array).unwrap(),
                axes: Quat::from_array(motion.axes),
                inverse_inertia: Vec3::new(x, y, z),
                inverse_mass,
            }
        })
    }

    /// Where a body is.
    pub fn place(&self, body: usize) -> Transform {
        // SAFETY: the signature of `hknpWorld::getBodyTransform`, for a body of this world.
        let Columns([x, y, z, translation]) = unsafe {
            let place: unsafe extern "win64" fn(*const Memory, u32) -> *const Columns<4> =
                self.game.function(0x1_4063_acc0);
            *place(&raw const *self.memory, self.bodies[body])
        };
        let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
        // Havok's are only almost rotations.
        let rotation = Mat3::from_quat(Quat::from_mat3(&rotation).normalize());
        Transform { rotation, translation: translation.truncate(), scale: 1.0 }
    }
}

/// What [`World::first`] uses again for each ray.
pub struct Nearest {
    query: Box<Memory>,
    hit: Box<Memory>,
}

impl Nearest {
    pub fn new() -> Self {
        Self { query: Memory::new(), hit: Memory::new() }
    }
}

impl Drop for World<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of the destructor of `hknpWorld`, which leaves its own memory alone.
        unsafe {
            let destroy: unsafe extern "win64" fn(*mut Memory) = self.game.function(0x1_414b_bf50);
            destroy(&raw mut *self.memory);
        }
    }
}
