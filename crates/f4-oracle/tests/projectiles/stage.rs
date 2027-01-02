//! A place for the game's own projectiles to fly in: a cell without anything but walls and people from a table.
//!
//! The game's objects are real ones, made by its constructors. What they ask of Havok, of the scene and of other parts
//! of the game is answered here, and what they do to others is written down. Positions are in game units on both sides
//! of Havok, as its scale is set to 1.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::maths::{AngleOrder, rotation};
use f4_formats::plugin::Tag;
use f4_oracle::game::Game;
use glam::{Mat3, Vec3};

/// Places of the fields of the game's `Projectile`.
pub mod at {
    pub const FLAGS_OF_FORM: usize = 0x10;
    pub const CELL: usize = 0xb8;
    pub const ANGLE: usize = 0xc0;
    pub const PLACE: usize = 0xd0;
    pub const IMPACTS: usize = 0x110;
    pub const IMPACT_COUNT: usize = 0x120;
    pub const BODY: usize = 0x170;
    pub const DIRECTION: usize = 0x180;
    pub const VELOCITY: usize = 0x18c;
    pub const TARGET: usize = 0x1ac;
    pub const EXPLOSION: usize = 0x1c0;
    pub const POWER: usize = 0x218;
    pub const RANGE: usize = 0x220;
    pub const AGE: usize = 0x224;
    pub const DAMAGE: usize = 0x228;
    pub const TIMER: usize = 0x230;
    pub const BLINK: usize = 0x234;
    pub const DISTANCE: usize = 0x254;
    pub const STEP: usize = 0x258;
    pub const SCALE: usize = 0x25c;
    pub const FLAGS: usize = 0x260;
    pub const ON_HIT: usize = 0x2b8;
}

/// Bits of the flags of the game's projectiles.
pub mod bit {
    pub const IS_LINE: u64 = 1;
    pub const PLANTED: u64 = 1 << 10;
    pub const ALWAYS_HITS: u64 = 1 << 12;
    pub const HIDES_TRAIL: u64 = 1 << 18;
    pub const SETTLED: u64 = 1 << 22;
    pub const ENDED: u64 = 1 << 25;
    pub const MISSES: u64 = 1 << 34;
    pub const ONLY_TARGET: u64 = 1 << 35;
    pub const PENETRATES: u64 = 1 << 38;
    pub const WAS_IN_WATER: u64 = 1 << 40;
    pub const IGNORES_NEAR: u64 = 1 << 41;
    pub const IS_LOADED: u64 = 1 << 8;
    pub const IS_TRACER: u64 = 1 << 4;
}

/// What a wall belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Owner {
    #[default]
    World,
    Object(usize),
    Person(usize),
}

/// A plane with a hole for nothing: whatever goes from one side to the other meets it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wall {
    pub point: Vec3,
    pub normal: Vec3,
    pub layer: u32,
    pub owner: Owner,
    pub piece: u32,
    pub is_trigger: bool,
    pub is_weapon: bool,
    pub is_movable: bool,
    /// Whether it only gets there later.
    pub is_away: bool,
    /// Whether it is the shield of somebody.
    pub is_shield: bool,
    /// 0 for no material, 1 for a hard one and 2 for one that holds arrows.
    pub material: u8,
}

/// Where a line meets a wall.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub wall: usize,
    pub part: f32,
    pub point: Vec3,
    pub is_inside: bool,
}

/// Something that the original did, or that ours did.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    Ended,
    Shown { owner: Option<usize>, point: Vec3, normal: Vec3 },
    Pushed { point: Vec3, direction: Vec3 },
    Hurt { owner: usize, distance: f32 },
    Splashed { point: Vec3, size: f32 },
    Triggered { owner: usize },
    Exploded { place: Vec3, scale: f32, struck: Option<usize>, cause: Option<usize> },
    Blinked,
    Stuck,
    Dropped,
    Impaled,
    Thrown { velocity: Vec3 },
    Spun { spin: Vec3 },
    Damped([f32; 2]),
    Parted,
    Noticed,
    Sprayed { point: Vec3, size: f32 },
    Stretched(f32),
}

impl Seen {
    /// What it is, with everything that has to be the same.
    pub fn kind(&self) -> (&'static str, [Option<usize>; 2]) {
        match *self {
            Self::Ended => ("Ended", [None; 2]),
            Self::Shown { owner, .. } => ("Shown", [owner, None]),
            Self::Pushed { .. } => ("Pushed", [None; 2]),
            Self::Hurt { owner, .. } => ("Hurt", [Some(owner), None]),
            Self::Splashed { .. } => ("Splashed", [None; 2]),
            Self::Triggered { owner } => ("Triggered", [Some(owner), None]),
            Self::Exploded { struck, cause, .. } => ("Exploded", [struck, cause]),
            Self::Blinked => ("Blinked", [None; 2]),
            Self::Stuck => ("Stuck", [None; 2]),
            Self::Dropped => ("Dropped", [None; 2]),
            Self::Impaled => ("Impaled", [None; 2]),
            Self::Thrown { .. } => ("Thrown", [None; 2]),
            Self::Spun { .. } => ("Spun", [None; 2]),
            Self::Damped(_) => ("Damped", [None; 2]),
            Self::Parted => ("Parted", [None; 2]),
            Self::Noticed => ("Noticed", [None; 2]),
            Self::Sprayed { .. } => ("Sprayed", [None; 2]),
            Self::Stretched(_) => ("Stretched", [None; 2]),
        }
    }

    /// Where it happened.
    pub fn place(&self) -> Option<Vec3> {
        match *self {
            Self::Shown { point, .. }
            | Self::Pushed { point, .. }
            | Self::Splashed { point, .. }
            | Self::Sprayed { point, .. }
            | Self::Exploded { place: point, .. } => Some(point),
            _ => None,
        }
    }

    /// The other numbers that may differ in their last bits.
    pub fn numbers(&self) -> Vec<f32> {
        match *self {
            Self::Shown { normal: vector, .. } | Self::Pushed { direction: vector, .. } => vector.to_array().to_vec(),
            Self::Splashed { size, .. } | Self::Sprayed { size, .. } | Self::Exploded { scale: size, .. } => vec![size],
            Self::Thrown { velocity: vector } | Self::Spun { spin: vector } => vector.to_array().to_vec(),
            Self::Damped(damping) => damping.to_vec(),
            Self::Stretched(part) | Self::Hurt { distance: part, .. } => vec![part],
            _ => Vec::new(),
        }
    }
}

/// What is special about somebody.
#[derive(Clone, Copy, Debug, Default)]
pub struct Traits {
    pub is_dead: bool,
    pub is_ghost: bool,
    pub carries_shooter: bool,
    pub is_child: bool,
    pub is_of_owner: bool,
    pub is_friend: bool,
    pub is_commanded: bool,
}

/// The table.
#[derive(Default)]
pub struct Stage {
    /// What is special about each of the references, if they are people.
    pub traits: Vec<Traits>,
    /// What perks make of a value: the number of what they are asked about, after how many others the value comes, and
    /// what it is then.
    pub perks: Vec<(u32, usize, f32)>,
    /// How high the water is.
    pub water: Option<f32>,
    /// How much of the way down the ground is.
    pub ground: Option<f32>,
    pub walls: Vec<Wall>,
    /// The game's references: objects and people.
    pub references: Vec<usize>,
    pub seen: Vec<Seen>,
    /// The projectiles that began to stick in this frame.
    pub stuck: Vec<usize>,
    /// The bodies of the walls, as the game's collision objects, and the one of the projectile, which comes last.
    pub bodies: Vec<usize>,
    /// The number that the game has for each of them.
    pub handles: Vec<u32>,
    /// The number of the shooter.
    pub shooter: u32,
    /// Whether a limb is off that was hit.
    pub has_lost_limb: bool,
    /// The line that the last question was about, as the original stores it: where it starts, and its way with a factor.
    pub line: [[f32; 4]; 2],
    /// Where the weapon is: its place, heading and pitch.
    pub muzzle: Option<(Vec3, [f32; 2])>,
    /// The projectile.
    pub flying: usize,
    /// Whether it is a grenade, for which others call the same functions.
    pub has_grenade: bool,
    /// Whether the things that were hit have a model, and so something to stick in.
    pub holds_on: bool,
    /// The projectile, if it has a model.
    pub with_model: usize,
}

thread_local! {
    pub static STAGE: RefCell<Stage> = RefCell::default();
}

thread_local! {
    static WAS_CLOSE: Cell<bool> = const { Cell::new(false) };
}

/// Whether, since the last question, a line met a wall, missed it, or met it before another one by so little that the
/// last bits of its direction decide.
pub fn was_close() -> bool {
    WAS_CLOSE.replace(false)
}

/// Everything that a line meets, the nearest first.
pub fn crossings(walls: &[Wall], [from, to]: [Vec3; 2]) -> Vec<Crossing> {
    /// How many hits the game's list has room for without asking for memory.
    const MOST: usize = 10;
    /// A line at a flatter angle than this, as a cosine, meets nothing. Otherwise the place where it does would hang on
    /// the last bits of its direction.
    const FLATTEST: f32 = 0.05;
    /// What counts as close, as a part of the way and as a cosine.
    const CLOSE: f32 = 2e-5;

    let way = to - from;
    let mut found: Vec<_> = walls
        .iter()
        .enumerate()
        .filter(|(_, wall)| !wall.is_away)
        .filter_map(|(index, wall)| {
            let part = (wall.point - from).dot(wall.normal) / way.dot(wall.normal);
            let is_inside = way.dot(wall.normal) > 0.0;
            let slope = way.dot(wall.normal).abs() / way.length();
            let is_flat = slope < FLATTEST;
            if [slope - FLATTEST, part, part - 1.0].iter().any(|difference| difference.abs() < CLOSE) {
                WAS_CLOSE.set(true);
            }
            (!is_flat && part > 0.0 && part <= 1.0).then(|| Crossing {
                wall: index,
                part,
                point: from + way * part,
                is_inside,
            })
        })
        .collect();
    found.sort_by(|a, b| a.part.total_cmp(&b.part));
    if found.array_windows().any(|[first, second]| second.part - first.part < CLOSE) {
        WAS_CLOSE.set(true);
    }
    found.truncate(MOST);
    found
}

/// Writes into an object of the game.
pub fn put<T>(object: usize, offset: usize, value: T) {
    // SAFETY: the tests only write into objects of the game, or stand-ins for them, at places of fields.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads from an object of the game.
pub fn get<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Memory that is zero, aligned as all objects are, and never freed.
pub fn zeros(size: usize) -> usize {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

fn vector(address: usize) -> Vec3 {
    Vec3::from_array(get(address, 0))
}

pub fn note(seen: Seen) {
    STAGE.with_borrow_mut(|stage| stage.seen.push(seen));
}

/// Which reference of the table this is.
pub fn index_of(reference: usize) -> Option<usize> {
    STAGE.with_borrow(|stage| index_in(stage, reference))
}

fn index_in(stage: &Stage, reference: usize) -> Option<usize> {
    stage.references.iter().position(|&address| address == reference)
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn yes() -> bool {
    true
}

/// Where a world of Havok has its bodies.
const BODIES: usize = 0x20;

/// Says which part of the world is loaded: its lowest and its highest corner. Without them, nothing ends there.
pub fn set_area(area: Option<[Vec3; 2]>) {
    const LOWEST: usize = 0x1459db790;
    const HIGHEST: usize = 0x1459db780;
    let [lowest, highest] = area.unwrap_or_default();
    put(LOWEST, 0, lowest.to_array());
    put(HIGHEST, 0, highest.to_array());
}

/// The stand-in for the game's worlds of physics, in which only the places are right that are asked for.
fn world() -> usize {
    thread_local!(static WORLD: usize = {
        /// Where `bhkWorld` has the world of Havok, and that what it knows about filters.
        const HAVOK: usize = 0x60;
        const MODIFIERS: usize = 0x150;
        const MOTIONS: usize = 0xe0;
        const CAPACITY: usize = 0x2c;
        const LOWEST: usize = 0x1c0;
        const HIGHEST: usize = 0x1d0;
        let (world, havok) = (zeros(0x200), zeros(0x1000));
        put(world, HAVOK, havok);
        put(havok, MODIFIERS, zeros(0x1000));
        put(havok, BODIES, zeros(0x1000));
        put(havok, CAPACITY, 0x1000_u32);
        put(havok, LOWEST, [-1e9_f32; 4]);
        put(havok, HIGHEST, [1e9_f32; 4]);
        put(havok, MOTIONS, zeros(0x1000));
        world
    });
    WORLD.with(|&world| world)
}

extern "win64" fn middle_of_world(_world: usize, middle: usize) {
    put(middle, 0, [0.0_f32; 4]);
}

extern "win64" fn world_of_cell(_cell: usize) -> usize {
    world()
}

/// A collision object of the game: a count of who uses it, and, for this test, its body.
const BODY_OF_OBJECT: usize = 0x100;
const ID_OF_OBJECT: usize = 0xf0;
/// Where a body of Havok has its place.
const PLACE_OF_BODY: usize = 0x30;

fn collision_object(id: u32) -> usize {
    let object = zeros(0x200);
    put(object, 0x8, 1000_u32);
    put(object, ID_OF_OBJECT, id);
    object
}

extern "win64" fn body_of_object(object: usize) -> usize {
    object + BODY_OF_OBJECT
}

extern "win64" fn id_of_object(object: usize, id: *mut u32) -> *mut u32 {
    // SAFETY: the game wants to have the number there.
    unsafe { *id = get(object, ID_OF_OBJECT) };
    id
}

extern "win64" fn object_of_body(_world: usize, id: *const u32) -> usize {
    // SAFETY: the game gives the address of a number.
    let id = unsafe { *id };
    STAGE.with_borrow(|stage| stage.bodies.get(id as usize).copied().unwrap_or(0))
}

extern "win64" fn is_trigger(object: usize) -> bool {
    STAGE.with_borrow(|stage| {
        stage.walls.get(get::<u32>(object, ID_OF_OBJECT) as usize).is_some_and(|wall| wall.is_trigger)
    })
}

extern "win64" fn set_place(_world: usize, id: u32, place: *const [f32; 4]) {
    STAGE.with_borrow(|stage| {
        // SAFETY: the game gives the address of a vector.
        put(stage.bodies[id as usize], BODY_OF_OBJECT + PLACE_OF_BODY, unsafe { *place });
    });
}

extern "win64" fn reference_of_body(_world: usize, id: u32) -> usize {
    STAGE.with_borrow(|stage| match stage.walls[id as usize].owner {
        Owner::World => 0,
        Owner::Object(index) | Owner::Person(index) => stage.references[index],
    })
}

/// Stands in for `hknpWorld::castShape`: fills the list of hits from the table.
extern "win64" fn cast_shape(_world: usize, query: usize, _rotation: usize, collector: usize, _more: usize) {
    const DIRECTION: usize = 0x40;
    const ORIGIN: usize = 0x30;
    const HITS: usize = 0x20;
    const COUNT: usize = 0x28;
    const SIZE: usize = 0x60;
    const IS_SHAPE: u32 = 2;

    let from = vector(query + ORIGIN);
    let way = vector(query + DIRECTION);
    STAGE.with_borrow_mut(|stage| {
        let found = crossings(&stage.walls, [from, from + way]);
        for (index, crossing) in found.iter().enumerate() {
            let hit = get::<usize>(collector, HITS) + index * SIZE;
            let wall = &stage.walls[crossing.wall];
            put(hit, 0, crossing.point.extend(0.0).to_array());
            put(hit, 0x10, wall.normal.extend(0.0).to_array());
            put(hit, 0x20, crossing.part);
            put(hit, 0x40, crossing.wall as u32);
            put(hit, 0x44, 0_u16);
            put(hit, 0x48, wall.piece);
            put(hit, 0x4c, wall.layer | 1 << 16);
            put(hit, 0x58, IS_SHAPE);
        }
        put(collector, COUNT, found.len() as u32);
    });
}

extern "win64" fn group() -> u32 {
    7
}

/// The materials of the table, as far as the game looks at them.
fn material(kind: u8) -> usize {
    const FLAGS: usize = 0x7c;
    const HOLDS_ARROWS: u32 = 1 << 1;
    thread_local!(static KINDS: [usize; 2] = [0, HOLDS_ARROWS].map(|flags| {
        let material = zeros(0x100);
        put(material, FLAGS, flags);
        material
    }));
    KINDS.with(|kinds| if kind == 0 { 0 } else { kinds[usize::from(kind) - 1] })
}

extern "win64" fn material_at(
    _projectile: usize,
    _reference: usize,
    _place: usize,
    _filter: u32,
    body: u32,
    _shape: u32,
    _bone: usize,
    _limb: i32,
) -> usize {
    material(STAGE.with_borrow(|stage| stage.walls[body as usize].material))
}

extern "win64" fn layer_of_body(system: usize, _index: u32) -> usize {
    const FILTER: usize = 0x14;
    put(system, FILTER, 5_u32);
    system
}

fn traits(person: usize) -> Traits {
    let index = index_of(person);
    STAGE.with_borrow(|stage| index.and_then(|index| stage.traits.get(index).copied()).unwrap_or_default())
}

extern "win64" fn is_dead(person: usize) -> bool {
    traits(person).is_dead
}

extern "win64" fn is_ghost(person: usize) -> bool {
    traits(person).is_ghost
}

extern "win64" fn is_child(person: usize) -> bool {
    traits(person).is_child
}

extern "win64" fn is_ridden(person: usize, _rider: usize) -> bool {
    traits(person).carries_shooter
}

extern "win64" fn rank(person: usize) -> i32 {
    if traits(person).is_of_owner { 0 } else { -1 }
}

/// How the one who laid a mine stands to somebody: neutral, an enemy, an ally or a friend.
extern "win64" fn reaction(_shooter: usize, person: usize) -> u32 {
    if traits(person).is_friend { 2 } else { 1 }
}

extern "win64" fn commander(person: usize, handle: *mut u32) -> *mut u32 {
    let handle_of_shooter = STAGE.with_borrow(|stage| stage.shooter);
    // SAFETY: the game wants to have the number there.
    unsafe { *handle = if traits(person).is_commanded { handle_of_shooter } else { 0 } };
    handle
}

extern "win64" fn perk(entry: u32, _person: usize, first: *mut f32, second: *mut f32, third: *mut f32) -> bool {
    STAGE.with_borrow(|stage| {
        for &(_, place, value) in stage.perks.iter().filter(|(asked, ..)| *asked == entry) {
            // SAFETY: the test says which of the arguments is the value.
            unsafe { *[first, second, third][place] = value };
        }
    });
    true
}

/// Whether nothing is between where a cone began and a place. It is the same each time for the same place.
pub fn is_clear(place: Vec3) -> bool {
    !(place.x.to_bits() ^ place.y.to_bits()).is_multiple_of(3)
}

extern "win64" fn has_sight(_projectile: usize, _besides: usize, _world: usize, place: usize) -> bool {
    is_clear(vector(place))
}

extern "win64" fn same_force(force: f32) -> f32 {
    force
}

/// The factor from the units of the game to those of physics, as the file of cones has it.
const TO_PHYSICS: usize = 0x145ad6c58;

/// Cones push in the units of physics.
fn from_physics(vector: Vec3) -> Vec3 {
    vector / get::<f32>(TO_PHYSICS, 0)
}

/// As much of a ball of Havok as cones look at.
pub fn ball(radius: f32) -> usize {
    const RADIUS: usize = 0x14;
    let ball = zeros(0x100);
    put(ball, RADIUS, radius * get::<f32>(TO_PHYSICS, 0));
    ball
}

extern "win64" fn push_away(_world: usize, _body: u32, way: usize) {
    note(Seen::Thrown { velocity: from_physics(vector(way)) });
}

extern "win64" fn spin(_world: usize, _body: u32, way: usize) {
    note(Seen::Spun { spin: from_physics(vector(way)) });
}

extern "win64" fn water_level(_cell: usize, _place: usize, level: *mut f32) -> bool {
    let water = STAGE.with_borrow(|stage| stage.water);
    if let Some(water) = water {
        // SAFETY: the game wants to have the height there.
        unsafe { *level = water };
    }
    water.is_some()
}

/// Places in a question about a line: where it starts, its way, the normal of what is met, and which layers count.
const START: usize = 0x20;
const WAY: usize = 0x30;
const NORMAL: usize = 0x70;
const LAYERS: usize = 0xc8;

/// What the line meets that the last question was about.
fn met() -> Vec<Crossing> {
    STAGE.with_borrow(|stage| {
        let [start, way] = stage.line.map(|[x, y, z, _]| Vec3 { x, y, z });
        // As the original works out the end.
        crossings(&stage.walls, [start, way * stage.line[1][3] + start])
    })
}

/// Stands in for `bhkWorld::PickObject`, which cones also use to look for the ground.
extern "win64" fn ask(_world: usize, question: usize) -> bool {
    if get::<u64>(question, LAYERS) != 0 {
        return finds_ground(question);
    }
    STAGE.with_borrow_mut(|stage| stage.line = [get(question, START), get(question, WAY)]);
    !met().is_empty()
}

extern "win64" fn count_met(_question: usize) -> u32 {
    met().len() as u32
}

extern "win64" fn one_met(_question: usize, index: u32, hit: usize) {
    const IS_RAY: u32 = 1;
    let crossing = met()[index as usize];
    STAGE.with_borrow(|stage| {
        let wall = &stage.walls[crossing.wall];
        put(hit, 0, crossing.point.extend(0.0).to_array());
        put(hit, 0x10, wall.normal.extend(0.0).to_array());
        put(hit, 0x20, crossing.part);
        put(hit, 0x40, crossing.wall as u32);
        put(hit, 0x44, 0_u16);
        put(hit, 0x48, wall.piece);
        put(hit, 0x4c, wall.layer | 1 << 16);
        put(hit, 0x50, u64::from(crossing.is_inside));
        put(hit, 0x58, IS_RAY);
    });
}

extern "win64" fn part_of_hit(_question: usize, hit: usize) -> f32 {
    get(hit, 0x20)
}

extern "win64" fn is_inside(hit: usize) -> bool {
    get::<u64>(hit, 0x50) != 0
}

extern "win64" fn object_of_this_body(body: usize) -> usize {
    get(body, 0x88)
}

/// A node of the scene that does nothing, whatever it is asked to do.
pub fn node(id: u32) -> usize {
    const FUNCTIONS: usize = 0x200;
    thread_local!(static DOES_NOTHING: usize = {
        let table = zeros(FUNCTIONS * 8);
        (0..FUNCTIONS).for_each(|index| put(table, index * 8, nothing as *const c_void));
        table
    });
    let node = zeros(0x400);
    put(node, 0, DOES_NOTHING.with(|&table| table));
    put(node, 8, 1000_u32);
    put(node, ID_OF_NODE, id);
    node
}

const ID_OF_NODE: usize = 0x300;

extern "win64" fn reference_of_node(node: usize) -> usize {
    if node == 0 { 0 } else { reference_of_body(0, get(node, ID_OF_NODE)) }
}

extern "win64" fn model(reference: usize) -> usize {
    STAGE.with_borrow(|stage| match index_in(stage, reference) {
        _ if stage.with_model == reference => model_node(),
        Some(_) if stage.holds_on => model_node(),
        _ => 0,
    })
}

extern "win64" fn zero() -> f32 {
    0.0
}

extern "win64" fn muzzle(_projectile: usize, place: *mut [f32; 3]) -> bool {
    let muzzle = STAGE.with_borrow(|stage| stage.muzzle);
    if let Some((muzzle, _)) = muzzle {
        // SAFETY: the game wants to have the place there.
        unsafe { *place = muzzle.to_array() };
    }
    muzzle.is_some()
}

extern "win64" fn rotation_of_muzzle(_projectile: usize, rotation: *mut [[f32; 4]; 3]) {
    let [heading, pitch] = STAGE.with_borrow(|stage| stage.muzzle).unwrap_or_default().1;
    let turned = rotation::from_angles(AngleOrder::Zxy, Vec3::new(pitch, 0.0, heading));
    // SAFETY: the game wants to have the three axes there.
    unsafe { *rotation = turned.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]) };
}

extern "win64" fn aim(launch: usize) -> bool {
    let (place, [heading, pitch]) = STAGE.with_borrow(|stage| stage.muzzle).unwrap_or_default();
    put(launch, 0, place.to_array());
    put(launch, 0x4c, heading);
    put(launch, 0x50, pitch);
    true
}

/// What a question has where it counts its users of something, which has to be nothing.
const SHARED: usize = 0x38;

extern "win64" fn empty_request(request: usize) -> usize {
    put(request, SHARED, 0_usize);
    request
}

extern "win64" fn request(request: usize, question: usize) -> usize {
    STAGE.with_borrow_mut(|stage| stage.line = [get(question, START), get(question, WAY)]);
    empty_request(request)
}

extern "win64" fn number_of_request(number: usize) -> usize {
    put(number, 0, 1_u64);
    number
}

extern "win64" fn is_answered() -> u32 {
    1
}

extern "win64" fn has_met() -> bool {
    !met().is_empty()
}

extern "win64" fn question_of_request(question: usize) -> usize {
    let [start, way] = STAGE.with_borrow(|stage| stage.line);
    (0..0xe0).step_by(8).for_each(|offset| put(question, offset, 0_u64));
    put(question, START, start);
    put(question, WAY, way);
    question
}

extern "win64" fn stretch(_model: usize, _name: usize, part: f32) {
    note(Seen::Stretched(part));
}

fn finds_ground(question: usize) -> bool {
    put(question, NORMAL, Vec3::Z.extend(0.0).to_array());
    STAGE.with_borrow(|stage| stage.ground.is_some())
}

extern "win64" fn part_of_way(question: usize) -> f32 {
    if get::<u64>(question, LAYERS) == 0 {
        return met()[0].part;
    }
    STAGE.with_borrow(|stage| stage.ground.unwrap_or(1.0))
}

extern "win64" fn spray(size: f32, place: usize) {
    note(Seen::Sprayed { point: vector(place), size });
}

extern "win64" fn filter_of_person(_person: usize, filter: *mut u32) -> *mut u32 {
    // SAFETY: the game wants to have the filter there.
    unsafe { *filter = 0 };
    filter
}

/// Stands in for `ImpactData::FindClosestBone`: finds a bone that has the body that was hit.
extern "win64" fn find_bone(impact: usize) {
    const BODY: usize = 0x28;
    const BONE: usize = 0x40;
    put(impact, BONE, get::<usize>(impact, BODY));
}

extern "win64" fn body_of_bone(bone: usize) -> usize {
    bone
}

/// The number that a body of the table has for the material of its shape.
extern "win64" fn material_of_shape(shape: usize, _key: u32) -> u32 {
    shape as u32
}

extern "win64" fn material_of_number(number: u32) -> usize {
    material(number as u8)
}

extern "win64" fn end(projectile: usize) {
    let flags: u64 = get(projectile, at::FLAGS);
    if flags & bit::ENDED == 0 {
        put(projectile, at::FLAGS, flags | bit::ENDED);
        note(Seen::Ended);
    }
}

extern "win64" fn splash(_queue: usize, size: f32, place: usize) {
    note(Seen::Splashed { point: vector(place), size });
}

extern "win64" fn show(
    _projectile: usize,
    reference: usize,
    point: usize,
    normal: usize,
    _material: u32,
    _turned: bool,
    _impact: usize,
) {
    note(Seen::Shown { owner: index_of(reference), point: vector(point), normal: vector(normal) });
}

/// Lines leave the whole way to the hit where others have a direction. All who read it take only its direction.
pub fn direction_of(way: Vec3) -> Vec3 {
    if (way.length() - 1.0).abs() > 1e-3 { way.normalize_or_zero() } else { way }
}

extern "win64" fn push(_projectile: usize, point: usize, direction: usize, _body: u32) {
    note(Seen::Pushed { point: vector(point), direction: direction_of(vector(direction)) });
}

extern "win64" fn hurt(_queue: usize, projectile: usize, person: usize) {
    /// `Projectile::GetDistanceDamageMult`, which looks for the distance if a weapon fired.
    const WEAKENED_BY_DISTANCE: usize = 0x140fce320;
    const WEAPON: usize = 0x238;
    let distance = if projectile == 0 {
        0.0
    } else {
        put(projectile, WEAPON, 1_usize);
        // SAFETY: the address and signature of the function, in a game that the test has mapped.
        let distance = unsafe {
            let function: extern "win64" fn(usize, usize) -> f32 = std::mem::transmute(WEAKENED_BY_DISTANCE);
            function(projectile, person)
        };
        put(projectile, WEAPON, 0_usize);
        distance
    };
    note(Seen::Hurt { owner: index_of(person).unwrap(), distance });
}

/// Without a shooter, the original does not say which projectile it was.
extern "win64" fn hurt_without_shooter(queue: usize, person: usize, _hit: usize) {
    hurt(queue, STAGE.with_borrow(|stage| stage.flying), person);
}

/// Stands in for `CalcWeaponRangeDamageMult`, and says for which distance it is asked.
extern "win64" fn same_distance(_shooter: usize, _weapon: usize, distance: f32) -> f32 {
    distance
}

extern "win64" fn send_hit(target: *const usize) {
    // SAFETY: the game gives the address of a pointer.
    note(Seen::Triggered { owner: index_of(unsafe { *target }).unwrap() });
}

extern "win64" fn explode(explosion: usize) -> usize {
    const OWNER: usize = 0x10;
    const TARGET: usize = 0x18;
    const PLACE: usize = 0x40;
    const SCALE: usize = 0x80;
    note(Seen::Exploded {
        place: vector(explosion + PLACE),
        scale: get(explosion, SCALE),
        struck: index_of(get(explosion, TARGET)),
        cause: index_of(get(explosion, OWNER)),
    });
    0
}

extern "win64" fn blink(_projectile: usize) {
    note(Seen::Blinked);
}

/// Stands in for `MissileProjectile::ProcessStick`, which a test of its own compares: notes that something sticks, and
/// lets it end with the one that it sticks in.
extern "win64" fn stick(projectile: usize) {
    const SIZE_OF_IMPACT: usize = 0x60;
    const STRUCK: usize = 0x20;
    const BODY: usize = 0x28;
    const TYPE: usize = 0x1a;
    const PERSON: u8 = 0x41;
    const DEPTH: f32 = 2.0;

    let last = get::<u32>(projectile, at::IMPACT_COUNT) as usize - 1;
    let impact = get::<usize>(projectile, at::IMPACTS) + last * SIZE_OF_IMPACT;
    let struck: u32 = get(impact, STRUCK);
    let has_body = get::<usize>(impact, BODY) != 0;
    let is_person = STAGE.with_borrow_mut(|stage| {
        let index = stage.handles.iter().position(|&handle| handle == struck);
        let is_child = index.and_then(|index| stage.traits.get(index)).is_some_and(|traits| traits.is_child);
        let is_person = index.is_some_and(|index| get::<u8>(stage.references[index], TYPE) == PERSON);
        // The original does it twice if something went through two things at once.
        if has_body && !(is_person && is_child) && !stage.stuck.contains(&projectile) {
            stage.stuck.push(projectile);
            stage.seen.push(Seen::Stuck);
        }
        is_person
    });
    if is_person || (!has_body && struck != 0) {
        end(projectile);
    } else if has_body {
        let place = vector(impact) + vector(projectile + at::DIRECTION) * DEPTH;
        put(projectile, at::PLACE, place.to_array());
    }
}

extern "win64" fn drop_off(_projectile: usize) -> bool {
    note(Seen::Dropped);
    true
}

extern "win64" fn impale(projectile: usize) {
    const STICKS: u32 = 4;
    if STAGE.with_borrow(|stage| stage.has_lost_limb) {
        note(Seen::Impaled);
    } else {
        put(projectile, at::ON_HIT, STICKS);
        stick(projectile);
    }
}

/// The start of one of the game's functions. It is put back once this goes, so that another test finds it.
pub struct Start {
    address: usize,
    code: [u8; 32],
}

impl Start {
    fn of(address: usize) -> Self {
        Self { address, code: get(address, 0) }
    }
}

impl Drop for Start {
    fn drop(&mut self) {
        put(self.address, 0, self.code);
    }
}

/// Only notes what comes after the hits of missiles and arrows. [`hits`](crate::hits) compares that.
pub fn note_hits(game: &mut Game) -> [Start; 3] {
    const STICK: usize = 0x140fc5870;
    const DROP_OFF: usize = 0x140fc4b80;
    const IMPALE: usize = 0x140fc5160;
    let starts = [STICK, DROP_OFF, IMPALE].map(Start::of);
    // SAFETY: each takes the projectile as its first argument, and looks at no other.
    unsafe {
        game.replace(STICK, stick as *const c_void);
        game.replace(DROP_OFF, drop_off as *const c_void);
        game.replace(IMPALE, impale as *const c_void);
    }
    starts
}

/// What is always answered here, by the address of the original's function.
const ANSWERED: [(usize, *const c_void); 93] = [
    (0x140fcd4a0, nothing as *const c_void), // Projectile::Update3D
    (0x141d72e40, count_met as *const c_void),
    (0x141d72e60, one_met as *const c_void),
    (0x141d73040, part_of_hit as *const c_void),
    (0x141d73090, nothing as *const c_void), // whether the parts of a person have to be looked at instead
    (0x141d72f60, nothing as *const c_void), // bhkPickData::SortAllCollectorHits
    (0x141d8d220, is_inside as *const c_void),
    (0x141d7f270, object_of_this_body as *const c_void),
    (0x140408580, reference_of_node as *const c_void),
    (0x140405e50, model as *const c_void),
    (0x140fa5860, zero as *const c_void),    // how long the model of a beam is
    (0x140fa6110, nothing as *const c_void), // the bounds of its parts
    (0x140fd0f10, muzzle as *const c_void),
    (0x140fd55f0, rotation_of_muzzle as *const c_void),
    (0x140fcada0, aim as *const c_void),
    (0x141dbedb0, empty_request as *const c_void),
    (0x141dbedf0, request as *const c_void),
    (0x141dbcc70, number_of_request as *const c_void),
    (0x141dbcea0, is_answered as *const c_void),
    (0x141dbf500, has_met as *const c_void),
    (0x141dbf580, nothing as *const c_void), // what sorts the hits of a request
    (0x140fa66a0, question_of_request as *const c_void),
    (0x14081d410, stretch as *const c_void),
    (0x141ac9a70, nothing as *const c_void), // the sounds
    (0x141d6e6f0, middle_of_world as *const c_void),
    (0x140fa8b20, has_sight as *const c_void),  // ConeProjectile::CheckLOS
    (0x14063bb20, same_force as *const c_void), // what the material of something makes of a force
    (0x141d6d180, push_away as *const c_void),
    (0x141d6d1b0, spin as *const c_void),
    (0x1403b4d90, water_level as *const c_void),
    (0x141d70640, ask as *const c_void),
    (0x141d72ff0, part_of_way as *const c_void),
    (0x1407d6760, spray as *const c_void),
    (0x140fd1d60, nothing as *const c_void), // the material of the ground
    (0x140d961b0, filter_of_person as *const c_void),
    (0x140fc8980, find_bone as *const c_void),
    (0x141d8ce70, body_of_bone as *const c_void),
    (0x141d8c310, material_of_shape as *const c_void),
    (0x1404b3580, material_of_number as *const c_void),
    (0x140fc9700, nothing as *const c_void), // Projectile::Manager::AddWobbleControl
    (0x1410a7d50, nothing as *const c_void), // CombatThreatMap::RemoveThreat
    (0x140d9c8e0, nothing as *const c_void), // Actor::GetClosestBone
    (0x140d9cab0, nothing as *const c_void), // Actor::GetDamageLocation
    (0x140d73f50, is_ghost as *const c_void),
    (0x140db4ff0, is_ridden as *const c_void),
    (0x140da3a30, rank as *const c_void),
    (0x140da2fb0, reaction as *const c_void),
    (0x140da2610, commander as *const c_void),
    (0x14047ed80, yes as *const c_void), // the faction that owns a mine
    (0x140560d00, perk as *const c_void),
    (0x1403b49a0, world_of_cell as *const c_void),
    (0x1414b2500, nothing as *const c_void), // hknpThreadSafetyCheck::acquireReadAccess
    (0x1414b2640, nothing as *const c_void), // releaseReadAccess
    (0x141d6d890, nothing as *const c_void), // hknpBSWorld::markForWrite
    (0x141d6d8b0, nothing as *const c_void), // unmarkForWrite
    (0x141d6d8f0, nothing as *const c_void), // unmarkForRead
    (0x141d7f660, body_of_object as *const c_void),
    (0x141d7f880, world_of_cell as *const c_void), // bhkNPCollisionObject::AccessWorld
    (0x141d7f7c0, id_of_object as *const c_void),
    (0x141d6cf60, set_place as *const c_void),
    (0x14151fd40, cast_shape as *const c_void),
    (0x141d7f2f0, object_of_body as *const c_void),
    (0x141d7f280, object_of_body as *const c_void),
    (0x141d80870, is_trigger as *const c_void),
    (0x14063baf0, reference_of_body as *const c_void),
    (0x140debcb0, yes as *const c_void),     // bhkWorld::IsBodyAdded
    (0x141d8d5e0, nothing as *const c_void), // bhkUtilFunctions::IsShapecastResultBackfaceHit
    (0x140fd1da0, material_at as *const c_void),
    (0x141d83fb0, layer_of_body as *const c_void),
    (0x140fd22b0, group as *const c_void), // Projectile::GetCollisionGroup
    (0x140fb9ad0, group as *const c_void), // that of grenades
    (0x140fcb600, end as *const c_void),
    (0x140d5bbb0, splash as *const c_void),
    (0x140fd58a0, show as *const c_void),
    (0x140fd6170, push as *const c_void),
    (0x140661ac0, same_distance as *const c_void),
    (0x140d5f9e0, hurt as *const c_void),
    (0x140d58e50, hurt_without_shooter as *const c_void),
    (0x140fbea70, nothing as *const c_void), // HitData::InitializeHitData
    (0x140641050, yes as *const c_void),     // whether a trap may be set off by it
    (0x140436070, send_hit as *const c_void),
    (0x140fab970, explode as *const c_void),
    (0x141ac8110, nothing as *const c_void), // BSSoundHandle::Stop
    (0x141ac8770, nothing as *const c_void), // BSSoundHandle::ClearFollowedObject
    (0x140fd7470, blink as *const c_void),   // Projectile::StartCountdownSound
    (0x1403f4c10, nothing as *const c_void), // TESObjectREFR::SetTargeted
    (0x1410a7e90, nothing as *const c_void), // CombatThreatMap::AddThreat
    (0x140fcf5a0, nothing as *const c_void), // Projectile::FindBlastNodes
    (0x14081cf50, nothing as *const c_void), // the animations of the model
    (0x1403f88e0, nothing as *const c_void), // TESObjectREFR::EnsureStartingPosition
    (0x141c93980, nothing as *const c_void), // BSUtilities::GetObjectByName
    (0x140d5f820, nothing as *const c_void), // the lamp of a mine
    (0x140e37ec0, nothing as *const c_void), // who hears an explosion
];

/// The model of the projectile, if it has one.
pub fn model_node() -> usize {
    thread_local!(static MODEL: usize = node(0));
    MODEL.with(|&model| model)
}

/// Turns the model of the projectile in the world.
pub fn turn_model(turned: &Mat3) {
    const ROTATION: usize = 0x70;
    put(model_node(), ROTATION, turned.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]));
}

pub extern "win64" fn throw(_model: usize, velocity: usize) {
    note(Seen::Thrown { velocity: vector(velocity) });
}

pub extern "win64" fn twist(_model: usize, spin: usize) {
    note(Seen::Spun { spin: vector(spin) });
}

extern "win64" fn damp(_projectile: usize, linear: f32, angular: f32) {
    note(Seen::Damped([linear, angular].map(|damping| damping.max(-1.0))));
}

extern "win64" fn part(_model: usize) {
    note(Seen::Parted);
}

/// Stands in for `CombatThreatMap::AddThreat`, by which others notice what somebody has in their pocket.
extern "win64" fn notice() {
    if STAGE.with_borrow(|stage| stage.has_grenade) {
        note(Seen::Noticed);
    }
}

/// Where the game has the setting `fGrenadeAgeMax`.
pub const GRENADE_AGE: usize = 0x1437276c8;

/// Prepares the game for grenades as well.
pub fn prepare_thrown(game: &mut Game) {
    const ANSWERED: [(usize, *const c_void); 21] = [
        (0x141d8cee0, throw as *const c_void), // bhkUtilFunctions::AddVelocity
        (0x141d8cf80, twist as *const c_void), // AddAngularVelocity
        (0x140fba2f0, damp as *const c_void),  // GrenadeProjectile::SetVelocityDamping
        (0x141d70df0, part as *const c_void),  // bhkWorld::SetCollisionGroup
        (0x1410a7e90, notice as *const c_void),
        (0x14011b060, yes as *const c_void), // whether the game made something, and no plugin has it
        (0x141d8e900, nothing as *const c_void), // what follows gets the model into physics
        (0x141d70e90, nothing as *const c_void),
        (0x141d70a50, nothing as *const c_void),
        (0x141d8da50, nothing as *const c_void),
        (0x141d71220, nothing as *const c_void),
        (0x1414b5ca0, nothing as *const c_void),
        (0x1414b4c80, nothing as *const c_void),
        (0x141d70fb0, nothing as *const c_void),
        (0x141d70f30, nothing as *const c_void),
        (0x141ba3be0, nothing as *const c_void), // NiAVObject::Update
        (0x140fd2230, nothing as *const c_void), // Projectile::GetCollisionFilter
        (0x14082f530, nothing as *const c_void), // the sound when a mine is switched off
        (0x14047f0e0, nothing as *const c_void), // TESObjectREFR::SetOwner
        (0x140e3c400, nothing as *const c_void), // what somebody does who notices
        (0x140e3a4d0, nothing as *const c_void),
    ];
    for (address, function) in ANSWERED {
        // SAFETY: each has as many arguments as it looks at, in the places of the original's.
        unsafe { game.replace(address, function) };
    }
}

/// Prepares the game for its projectiles, once.
pub fn prepare(game: &mut Game) {
    /// Havok's scale and its inverse, as the files of projectiles have them, as numbers and as vectors.
    const TO_HAVOK: usize = 0x145ad6ef8;
    const FROM_HAVOK: usize = 0x145ad6f50;
    /// The same for flames and for questions about lines, and for beams.
    const TO_HAVOK_ELSEWHERE: [usize; 2] = [0x145ad6d34, 0x1459d6ff8];
    const TO_HAVOK_FOR_BEAMS: usize = 0x145ad6c30;
    /// The same for cones. What they write into their shape stays in the units of physics.
    const FROM_HAVOK_FOR_CONES: usize = 0x1437b2ae0;
    /// Where the game keeps the object of V.A.T.S.
    const VATS: usize = 0x1458e2a30;

    for (address, function) in ANSWERED {
        // SAFETY: each has as many arguments as it looks at, in the places of the original's.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: numbers of the game, and a pointer to an object that is big enough.
    unsafe {
        *game.global(TO_HAVOK) = 1.0_f32;
        *game.global(FROM_HAVOK) = [1.0_f32; 4];
        *game.global(FROM_HAVOK_FOR_CONES) = 1.0_f32;
        TO_HAVOK_ELSEWHERE.into_iter().for_each(|address| *game.global(address) = 1.0_f32);
        *game.global(TO_HAVOK_FOR_BEAMS) = [1.0_f32; 4];
        *game.global(VATS) = zeros(0x100);
    }
    number_references(game);
    const IS_CHILD: usize = 0x3f0;
    const IS_DEAD: usize = 0x600;
    let functions: usize = get(game.create_form(Tag(*b"ACHR")).unwrap().address, 0);
    // SAFETY: these two functions of all people have no other arguments that count.
    unsafe {
        game.replace(get(functions, IS_CHILD), is_child as *const c_void);
        game.replace(get(functions, IS_DEAD), is_dead as *const c_void);
    }
}

/// Makes the game's list of free numbers for references, which it does when it starts.
fn number_references(game: &Game) {
    const FIRST_FREE: usize = 0x1438cd020;
    const ENTRIES: usize = 0x1438cd030;
    const COUNT: u32 = 1 << 20;
    if get::<u32>(FIRST_FREE, 0) != 0 {
        return;
    }
    // Number 0 stands for nothing. The last one names itself.
    for index in 1..COUNT {
        // SAFETY: the table has room for twice as many entries, each with two numbers of eight bytes.
        unsafe { *game.global::<u64>(ENTRIES + index as usize * 16) = u64::from((index + 1).min(COUNT - 1)) };
    }
    put(FIRST_FREE, 0, 1_u32);
    put(FIRST_FREE, 4, COUNT - 1);
}

/// A cell that is there and has physics.
pub fn cell() -> usize {
    thread_local!(static CELL: usize = zeros(0x200));
    CELL.with(|&cell| cell)
}

/// Makes a reference of the game that others can hold on to.
pub fn reference(game: &Game, is_person: bool) -> usize {
    const USERS: usize = 0x28;
    let tag = Tag(if is_person { *b"ACHR" } else { *b"REFR" });
    let reference = game.create_form(tag).unwrap().address;
    let users: u32 = get(reference, USERS);
    put(reference, USERS, users + 100);
    reference
}

/// The number that the game holds on to a reference with.
pub fn handle(game: &Game, reference: usize) -> u32 {
    let mut handle = 0;
    // SAFETY: the signature of `TESObjectREFR::GetHandle`.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize, *mut u32) -> *mut u32>(0x140411410)(reference, &raw mut handle);
    }
    handle
}

/// Sets the table for a new test: these walls and references, and a body for the projectile.
pub fn set(game: &Game, walls: Vec<Wall>, references: Vec<usize>, has_lost_limb: bool) -> usize {
    const SYSTEM: usize = 0x20;
    const SIZE_OF_BODY: usize = 0x90;
    const FLAGS: usize = 0x40;
    const FILTER: usize = 0x44;
    const SHAPE: usize = 0x48;
    const IS_MOVABLE: u32 = 1 << 1;
    const IS_FIXED: u32 = 1;
    /// Where a body has its collision object, and that its node.
    const OBJECT: usize = 0x88;
    const NODE: usize = 0x10;
    /// The part of a body that shields are.
    const SHIELD: u32 = 0x1200;
    let bodies_of_world: usize = get(get(world(), 0x60), BODIES);
    let bodies: Vec<_> = (0..=walls.len())
        .map(|index| {
            let object = collision_object(index as u32);
            if let Some(wall) = walls.get(index) {
                if wall.is_weapon {
                    put(object, SYSTEM, zeros(0x40));
                }
                let filter = wall.layer | if wall.is_shield { SHIELD } else { 0 };
                put(object, BODY_OF_OBJECT + FILTER, filter);
                put(object, BODY_OF_OBJECT + SHAPE, usize::from(wall.material));
                let flags = if wall.is_movable { IS_MOVABLE } else { IS_FIXED };
                let body = bodies_of_world + index * SIZE_OF_BODY;
                put(body, FLAGS, flags);
                put(object, BODY_OF_OBJECT + FLAGS, flags);
                put(body, OBJECT, object);
                put(object, NODE, node(index as u32));
            }
            object
        })
        .collect();
    let own = bodies[walls.len()];
    set_area(None);
    let handles = references.iter().map(|&reference| handle(game, reference)).collect();
    STAGE.set(Stage { walls, references, handles, bodies, has_lost_limb, ..Stage::default() });
    own
}

/// Says who is near enough to be looked at closely, and who the player is.
pub fn meet(game: &Game, people: &[usize], player: usize) {
    const LISTS: usize = 0x1458cee98;
    const PLAYER: [usize; 2] = [0x145aa4388, 0x1459d6fd0];
    const PEOPLE: usize = 0x40;
    const COUNT: usize = 0x50;
    thread_local!(static STAND_INS: [usize; 2] = [0x100, 0x100].map(zeros));
    let [lists, handles] = STAND_INS.with(|&stand_ins| stand_ins);
    for (index, &person) in people.iter().enumerate() {
        put(handles, index * 4, handle(game, person));
    }
    put(lists, PEOPLE, handles);
    put(lists, COUNT, people.len() as u32);
    // SAFETY: pointers of the game to these objects.
    unsafe {
        *game.global(LISTS) = lists;
        PLAYER.into_iter().for_each(|place| *game.global(place) = player);
    }
}

/// Gives the body of one more projectile.
pub fn add_body() -> usize {
    STAGE.with_borrow_mut(|stage| {
        let object = collision_object(stage.bodies.len() as u32);
        stage.bodies.push(object);
        object
    })
}

/// Puts the projectile's body where the projectile is.
pub fn place_body(body: usize, place: Vec3) {
    put(body, BODY_OF_OBJECT + PLACE_OF_BODY, place.extend(0.0).to_array());
}

/// Where the projectile's body is.
pub fn place_of_body(body: usize) -> Vec3 {
    vector(body + BODY_OF_OBJECT + PLACE_OF_BODY)
}

/// What was noted since the last time.
pub fn seen() -> Vec<Seen> {
    STAGE.with_borrow_mut(|stage| {
        stage.stuck.clear();
        std::mem::take(&mut stage.seen)
    })
}
