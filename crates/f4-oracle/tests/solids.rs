//! Solid shapes that are made from points, and how heavy shapes are, against the game's own Havok.
//!
//! Lengths are in meters here, as in Havok.

use std::{collections::BTreeMap, env, f32::consts::TAU, ffi::c_void, fmt, slice};

use f4_core::random::Random;
use f4_formats::{
    archive::{Archive, Entry},
    nif::{Block, Nif},
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{Bounds, METER, Polyhedron, Shape, body::Mass};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3, Vec4};

/// How much harder the game makes everything to turn than it should be.
const INERTIA_FACTOR: f32 = 1.5;

/// A `hkVector4f`.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(16))]
struct Vector(Vec4);

/// A `hkDiagonalizedMassProperties`.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
struct Properties {
    volume: f32,
    kilograms: f32,
    center: Vector,
    inertia: Vector,
    axes: Vector,
}

const _: () = assert!(size_of::<Properties>() == 0x40);

/// How heavy something is and how hard to turn, in meters.
#[derive(Clone, Copy, Debug)]
struct Weight {
    kilograms: f32,
    center: Vec3,
    /// Around the center, for axes that are not turned.
    inertia: Mat3,
}

/// How far apart our solids and the game's are: parts of the mass, of the size, and of the largest inertia.
#[derive(Default)]
struct Differences(Vec<[f32; 3]>);

/// The kinds of shapes that bodies in files have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// Solid, but only its points are known.
    Points,
    Solid,
    Ball,
    Capsule,
    Mesh,
    FixedParts,
    MovingParts,
    Stretched,
}

/// A `hknpShape`.
#[derive(Clone, Copy, Debug)]
struct GameShape(*const c_void);

/// A `hkgpConvexHull`.
struct GameHull<'a> {
    game: &'a Game,
    memory: Box<Memory>,
    dimensions: i32,
}

impl Weight {
    fn new(kilograms: f32, center: Vec3, inertia: Vec3, axes: Quat) -> Self {
        let axes = Mat3::from_quat(axes.normalize());
        Self { kilograms, center, inertia: axes * Mat3::from_diagonal(inertia) * axes.transpose() }
    }

    fn ours(mass: &Mass) -> Self {
        let inertia = mass.inertia.expect("it follows from the shape") / METER / METER;
        Self::new(mass.kilograms, mass.center / METER, inertia, mass.axes)
    }

    fn theirs(properties: &Properties) -> Self {
        let Properties { kilograms, center, inertia, axes, .. } = *properties;
        Self::new(kilograms, center.0.truncate(), inertia.0.truncate(), Quat::from_vec4(axes.0))
    }

    /// How far apart two are, as parts of the mass, of the size of the thing, and of the largest inertia.
    fn off(&self, other: &Self, size: f32) -> [f32; 3] {
        let largest = |matrix: Mat3| matrix.to_cols_array().iter().fold(0.0, |most: f32, part| most.max(part.abs()));
        [
            (self.kilograms - other.kilograms).abs() / other.kilograms,
            (self.center - other.center).length() / size,
            largest(self.inertia - other.inertia) / largest(other.inertia),
        ]
    }
}

impl Differences {
    fn add(&mut self, off: [f32; 3]) {
        self.0.push(off);
    }

    /// Checks that nothing is farther off than this, or only one of 1,000. All files have a few solids that are thinner than
    /// a thousandth of a millimeter, or so sharp that the numbers of the game have too few digits.
    fn check(&self, allowed: [f32; 3]) {
        // What is not a number is off.
        let is_near = |off: &&[f32; 3]| off.iter().zip(allowed).all(|(&off, allowed)| off <= allowed);
        let near = self.0.iter().filter(is_near).count();
        assert!(!self.0.is_empty(), "nothing was compared");
        assert!((self.0.len() - near) * 1000 <= self.0.len(), "{self:?}, not {allowed:?}");
    }
}

impl fmt::Debug for Differences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let worst = |part: usize| self.0.iter().map(|off| off[part]).fold(0.0, f32::max);
        write!(f, "{} compared, at most {:?} off", self.0.len(), [0, 1, 2].map(worst))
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

impl<'a> GameHull<'a> {
    /// Lets the game make the hull of some points, flat ones too.
    fn around(game: &'a Game, points: &[Vec3]) -> Self {
        const ALLOWS_FLAT: usize = 0x00;
        const HAS_MASS: usize = 0x0a;
        let points: Vec<_> = points.iter().map(|point| Vector(point.extend(0.0))).collect();
        let [mut memory, mut config] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of `hkgpConvexHull` and its `BuildConfig`, and of `build`, which
        // copies the points.
        let dimensions = unsafe {
            game_constructor(game, 0x1_4181_18c0, &mut memory);
            game_constructor(game, 0x1_4181_1850, &mut config);
            config.set(ALLOWS_FLAT, true);
            config.set(HAS_MASS, true);
            type Build = unsafe extern "win64" fn(*mut Memory, *const Vector, i32, *const Memory) -> i32;
            let build: Build = game.function(0x1_4181_1b40);
            build(&raw mut *memory, points.as_ptr(), points.len() as i32, &raw const *config)
        };
        Self { game, memory, dimensions }
    }

    /// Moves its sides out, as the game does to make room for a radius.
    fn grow(&mut self, distance: f32) {
        let mut config = Memory::new();
        // SAFETY: the signatures of the constructor of `AbsoluteScaleConfig` and of `absoluteScale`.
        unsafe {
            game_constructor(self.game, 0x1_4181_18a0, &mut config);
            let grow: unsafe extern "win64" fn(*mut Memory, f32, *const Memory) -> f32 =
                self.game.function(0x1_4181_6980);
            grow(&raw mut *self.memory, distance, &raw const *config);
        }
    }

    /// Lets a function of the hull fill a list.
    ///
    /// # Safety
    ///
    /// `fill` must be right for the signature.
    fn list(&self, fill: impl FnOnce(*const Memory, *mut Memory)) -> Vec<Vec4> {
        let mut list = Memory::new();
        list.set(0x0c, 1_u32 << 31);
        fill(&raw const *self.memory, &raw mut *list);
        // SAFETY: an array of `hkVector4f` that Havok has filled.
        let items: &[Vector] = unsafe { array((&raw const *list).cast(), 0) };
        items.iter().map(|item| item.0).collect()
    }

    /// Its corners.
    fn corners(&self) -> Vec<Vec3> {
        const SOURCE: i32 = 0;
        // SAFETY: the signature of `fetchPositions`.
        let corners = self.list(|hull, list| unsafe {
            let fetch: unsafe extern "win64" fn(*const Memory, i32, *mut Memory) = self.game.function(0x1_4181_b090);
            fetch(hull, SOURCE, list);
        });
        corners.into_iter().map(Vec4::truncate).collect()
    }

    /// Whether the game trusts the mass. It does not for the smallest, and takes that of a block instead.
    fn has_weight(&self) -> bool {
        let mut is_valid = false;
        // SAFETY: the signature of `hasValidMassProperties`, with the place for its result.
        unsafe {
            let ask: unsafe extern "win64" fn(*const Memory, *mut bool) = self.game.function(0x1_4181_8c90);
            ask(&raw const *self.memory, &raw mut is_valid);
        }
        is_valid
    }

    /// Its mass, if a cubic meter weighs 1 kg and its inertia is not raised.
    fn weight(&self) -> Weight {
        let mut volume = Vector::default();
        let mut space = [Vector::default(); 4];
        let mut inertia = Vector::default();
        // SAFETY: the signatures of `getVolume` and `getLocalInertia`, for a hull with mass.
        unsafe {
            let get: unsafe extern "win64" fn(*const Memory, *mut Vector) = self.game.function(0x1_4181_9ff0);
            get(&raw const *self.memory, &raw mut volume);
            let get: unsafe extern "win64" fn(*const Memory, *mut [Vector; 4], *mut Vector) =
                self.game.function(0x1_4181_a170);
            get(&raw const *self.memory, &raw mut space, &raw mut inertia);
        }
        let [x, y, z, center] = space.map(|column| column.0.truncate());
        let axes = Quat::from_mat3(&Mat3::from_cols(x, y, z));
        Weight::new(volume.0.x, center, inertia.0.truncate() * volume.0.x, axes)
    }
}

impl Drop for GameHull<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of its destructor, which leaves its own memory alone.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4181_1930)(&raw mut *self.memory) };
    }
}

/// Lets a constructor without arguments fill some memory.
///
/// # Safety
///
/// The address must be that of one for an object that fits.
unsafe fn game_constructor(game: &Game, address: usize, memory: &mut Memory) {
    // SAFETY: the caller vouches for it.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(address)(&raw mut *memory) };
}

impl GameShape {
    /// The block that the game makes for a box, with its usual settings.
    fn block(game: &Game, bounds: Bounds, radius: f32) -> Self {
        let bounds = [bounds.min, bounds.max].map(|corner| Vector(corner.extend(0.0)));
        let mut config = Memory::new();
        // SAFETY: the signatures of the constructor of `hknpConvexShape::BuildConfig` and of `createFromAabb`.
        Self(unsafe {
            game_constructor(game, 0x1_4164_d0f0, &mut config);
            let create: unsafe extern "win64" fn(*const [Vector; 2], f32, *const Memory) -> *const c_void =
                game.function(0x1_4164_de40);
            create(&raw const bounds, radius, &raw const *config)
        })
    }

    /// The shape that the game makes of some points if it need not know the sides.
    fn of_points(game: &Game, points: &[Vec3], radius: f32) -> Self {
        const HAS_SIDES: usize = 0x0c;
        const HAS_MASS: usize = 0x0d;
        /// A `hkStridedVertices`.
        #[repr(C)]
        struct Points {
            first: *const Vector,
            count: i32,
            size_of_one: i32,
        }
        let points: Vec<_> = points.iter().map(|point| Vector(point.extend(0.0))).collect();
        let points =
            Points { first: points.as_ptr(), count: points.len() as i32, size_of_one: size_of::<Vector>() as i32 };
        let mut config = Memory::new();
        // SAFETY: the signatures of the constructor of `hknpConvexShape::BuildConfig` and of `createFromVertices`.
        Self(unsafe {
            game_constructor(game, 0x1_4164_d0f0, &mut config);
            config.set(HAS_SIDES, false);
            config.set(HAS_MASS, false);
            let create: unsafe extern "win64" fn(*const Points, f32, *const Memory) -> *const c_void =
                game.function(0x1_4164_d170);
            create(&raw const points, radius, &raw const *config)
        })
    }

    /// The shapes of the bodies in the collision of a mesh.
    fn of_bodies(game: &Game, file: &[u8]) -> Vec<Self> {
        const SOURCE: usize = 0x398;
        const DATA: usize = 0x10;
        const BODIES: usize = 0x40;
        /// The size of a `hknpBodyCinfo`, which starts with its shape.
        type NewBody = [*const c_void; 12];
        let mut bytes = [&(file.len() as u32).to_le_bytes(), file].concat();
        let source = Memory::new();
        let mut stream = Memory::new();
        stream.set(SOURCE, source.address());
        // SAFETY: the signatures of the constructor of `NiMemStream`, and of `CreateObject` and `LoadBinary` of
        // `bhkPhysicsSystem`, which reads from the source that a `NiStream` has here. What it makes stays.
        unsafe {
            let open: unsafe extern "win64" fn(*const Memory, *mut u8, usize) = game.function(0x1_41b4_0260);
            open(&raw const *source, bytes.as_mut_ptr(), bytes.len());
            let system = game.function::<unsafe extern "win64" fn() -> *const u8>(0x1_41d8_3830)();
            let load: unsafe extern "win64" fn(*const u8, *const Memory) = game.function(0x1_41d8_3730);
            load(system, &raw const *stream);
            let data = system.add(DATA).cast::<*const c_void>().read();
            array::<NewBody>(data, BODIES).iter().map(|body| Self(body[0])).collect()
        }
    }

    /// The virtual function with this number, as `F`.
    ///
    /// # Safety
    ///
    /// As for [`Game::function`].
    unsafe fn virtual_function<F: Copy>(self, game: &Game, number: usize) -> F {
        // SAFETY: an object starts with the address of its functions, and the caller vouches for the type.
        unsafe { game.function(*(*self.0.cast::<*const usize>()).add(number)) }
    }

    fn kind(self, game: &Game) -> Kind {
        // SAFETY: the signature of `getType`.
        match unsafe { self.virtual_function::<unsafe extern "win64" fn(*const c_void) -> u32>(game, 4)(self.0) } {
            0 => Kind::Points,
            1 => Kind::Solid,
            2 => Kind::Ball,
            3 => Kind::Capsule,
            5 => Kind::Mesh,
            7 => Kind::FixedParts,
            8 => Kind::MovingParts,
            11 => Kind::Stretched,
            other => panic!("no body should have a shape of kind {other}"),
        }
    }

    /// How heavy it is by the file, if that says so.
    fn known_weight(self, game: &Game) -> Option<Weight> {
        const PROPERTIES: usize = 0x20;
        const MASS: u16 = 0xf100;
        const COMPRESSED: usize = 0x10;
        let mut mass = Properties::default();
        // SAFETY: a `hknpShape` has the address of its properties here. The signatures of `accessProperty` and of
        // `hkCompressedMassProperties::unpack`, for a `hknpShapeMassProperties`, which has one after its head.
        unsafe {
            let properties = *self.0.byte_add(PROPERTIES).cast::<*const c_void>();
            if properties.is_null() {
                return None;
            }
            let find: unsafe extern "win64" fn(*const c_void, u16) -> *const c_void = game.function(0x1_414d_7700);
            let found = find(properties, MASS);
            if found.is_null() {
                return None;
            }
            let unpack: unsafe extern "win64" fn(*const c_void, *mut Properties) = game.function(0x1_4174_e780);
            unpack(found.byte_add(COMPRESSED), &raw mut mass);
        }
        Some(Weight::theirs(&mass))
    }

    /// What the game works out if no file says it: `buildMassProperties` with the settings of all who call it.
    fn weight(self, game: &Game) -> Weight {
        #[repr(C)]
        struct Config {
            quality: u32,
            inertia_factor: f32,
            negative_density: f32,
        }
        let config = Config { quality: 0, inertia_factor: INERTIA_FACTOR, negative_density: -1.0 };
        let mut properties = Properties::default();
        // SAFETY: the signature of this virtual function.
        unsafe {
            type Build = unsafe extern "win64" fn(*const c_void, *const Config, *mut Properties);
            self.virtual_function::<Build>(game, 27)(self.0, &raw const config, &raw mut properties);
        }
        Weight::theirs(&properties)
    }

    /// The corners and the radius of a convex shape.
    fn corners(self) -> (Vec<Vec3>, f32) {
        const RADIUS: usize = 0x14;
        const CORNERS: usize = 0x30;
        // SAFETY: a `hknpConvexShape` has these here: a count, and how far from there its corners are.
        unsafe {
            let radius = *self.0.byte_add(RADIUS).cast::<f32>();
            let list = self.0.byte_add(CORNERS).cast::<u16>();
            let corners = list.byte_add(usize::from(*list.add(1))).cast::<Vector>();
            let corners = slice::from_raw_parts(corners, usize::from(*list));
            (corners.iter().map(|corner| corner.0.truncate()).collect(), radius)
        }
    }
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn extent(points: &[Vec3]) -> f32 {
    Bounds::around(points.iter().copied()).half_size().length() * 2.0
}

fn in_units(points: &[Vec3]) -> Vec<Vec3> {
    points.iter().map(|&point| point * METER).collect()
}

/// How far points reach in a direction.
fn reach(points: impl IntoIterator<Item = Vec3>, way: Vec3) -> f32 {
    points.into_iter().map(|point| point.dot(way)).fold(f32::NEG_INFINITY, f32::max)
}

/// Points as the game might have them: in a block, on a ball, on a grid with many in one plane, around a cylinder, or few.
fn any_points(random: &mut Random) -> Vec<Vec3> {
    let size = any_vector(random).abs() * 2.0 + 0.05;
    let turn = Mat3::from_quat(Quat::from_scaled_axis(any_vector(random) * 3.0));
    let middle = any_vector(random) * 5.0;
    let kind = random.below(5);
    let count = if kind == 4 { 4 + random.below(4) } else { 8 + random.below(100) };
    let point = |random: &mut Random| match kind {
        0 | 4 => any_vector(random),
        1 => any_vector(random).normalize(),
        2 => (any_vector(random) * 2.0).round() * 0.5,
        _ => {
            let angle = random.below(24) as f32 / 24.0 * TAU;
            Vec3::new(angle.cos(), angle.sin(), if random.below(2) == 0 { -1.0 } else { 1.0 })
        }
    };
    (0..count).map(|_| turn * (point(random) * size) + middle).collect()
}

/// Calls `each` for the collision of a sample of the meshes of the base game.
fn each_collision(every: usize, mut each: impl FnMut(&str, &[u8])) {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let is_mesh = |entry: &&Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    for entry in archive.entries().iter().filter(is_mesh).step_by(every) {
        // Some are of newer versions, which the game does not read either.
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
        for block in &mesh.blocks {
            if let Block::BhkPhysicsSystem(found) = block {
                each(data::path_of(entry), &found.data);
            }
        }
    }
}

/// One of how many meshes the tests take, or all if `F4_ALL_SOLIDS` is set.
fn every(usual: usize) -> usize {
    if env::var_os("F4_ALL_SOLIDS").is_some() { 1 } else { usual }
}

/// Compares how far two solids reach in random directions, and their weights.
fn compare(ours: &Polyhedron, theirs: &GameHull, random: &mut Random, differences: &mut Differences) -> f32 {
    const DIRECTIONS: usize = 30;
    let corners = theirs.corners();
    let size = extent(&corners);
    let weight = theirs.weight();
    if theirs.has_weight() {
        let mut own = Weight::ours(&Mass::of(&ours.to_shape(0.0)).unwrap());
        own.inertia *= INERTIA_FACTOR.recip();
        differences.add(own.off(&weight, size));
    }
    let off = |way: Vec3| reach(ours.corners(), way) / METER - reach(corners.iter().copied(), way);
    (0..DIRECTIONS).map(|_| off(any_vector(random).normalize()).abs() / size).fold(0.0, f32::max)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn points_make_the_same_solid() {
    const RANDOM: usize = 250;
    let game = game();
    game.havok();
    let mut random = Random::new(1);
    let mut all: Vec<_> = (0..RANDOM).map(|_| (any_points(&mut random), random.between(0.001, 0.05))).collect();
    each_collision(every(60), |_, file| {
        let solids = GameShape::of_bodies(&game, file).into_iter().filter(|shape| shape.kind(&game) == Kind::Solid);
        all.extend(solids.map(GameShape::corners));
    });
    assert!(all.len() > RANDOM + 80, "there are too few shapes in the files");

    let [mut made, mut grown] = [(); 2].map(|()| Differences::default());
    let [mut made_off, mut grown_off] = [0.0_f32; 2];
    for (points, radius) in &all {
        let mut theirs = GameHull::around(&game, points);
        let ours = Polyhedron::around(&in_units(points));
        assert_eq!(ours.is_some(), theirs.dimensions == 3, "{points:?}");
        let Some(ours) = ours else { continue };
        made_off = made_off.max(compare(&ours, &theirs, &mut random, &mut made));
        theirs.grow(*radius);
        let Some(ours) = ours.grown(radius * METER) else {
            assert!(!theirs.has_weight(), "{points:?}");
            continue;
        };
        grown_off = grown_off.max(compare(&ours, &theirs, &mut random, &mut grown));
    }
    println!("as they are: {made_off} of the size, {made:?}\nmoved out: {grown_off} of the size, {grown:?}");
    // The game gives each point one of 16,383 places along each axis, and then goes on with that place.
    assert!(made_off < 1e-5 && grown_off < 2e-3, "the solids have other corners");
    made.check([0.01, 1e-3, 0.01]);
    grown.check([0.01, 1e-3, 0.01]);
}

/// What a side of a block must be to have this weight.
fn sides_of_block(weight: &Weight) -> Vec3 {
    let Mat3 { x_axis, y_axis, z_axis } = weight.inertia;
    let inertia = Vec3::new(x_axis.x, y_axis.y, z_axis.z) * (12.0 / INERTIA_FACTOR / weight.kilograms);
    ((Vec3::splat(inertia.element_sum()) * 0.5 - inertia).max(Vec3::ZERO)).map(f32::sqrt)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn shapes_of_files_weigh_the_same() {
    /// The game keeps the boxes of parts with fewer bits, and a little larger.
    const LARGER_BOX: f32 = 0.006;

    let game = game();
    game.havok();
    let mut kinds = BTreeMap::<Kind, Differences>::new();
    let mut by_file = (0, 0);
    each_collision(every(40), |path, file| {
        let system = collision::system(file).unwrap();
        for (body, shape) in system.bodies.iter().zip(GameShape::of_bodies(&game, file)) {
            let kind = shape.kind(&game);
            let (ours, theirs) = (Weight::ours(&Mass::of(&body.shape).unwrap()), shape.weight(&game));
            let size = sides_of_block(&theirs).length();
            let known = shape.known_weight(&game);
            assert_eq!(known.is_some(), matches!(kind, Kind::Solid | Kind::Points), "{path}: {kind:?}");
            if let Some(known) = known {
                let is_same = ours.off(&known, size).iter().all(|&off| off < 0.02);
                by_file = (by_file.0 + 1, by_file.1 + u32::from(is_same));
            }
            let off = match kind {
                Kind::Ball | Kind::Capsule | Kind::Solid => ours.off(&theirs, size),
                Kind::Mesh | Kind::FixedParts | Kind::MovingParts => {
                    let sides = (sides_of_block(&ours) - sides_of_block(&theirs)).abs().max_element();
                    [sides / size, (ours.center - theirs.center).length() / size, 0.0]
                }
                // Ours does not say that it was stretched, for which the game takes a block. Flat ones are in the next
                // test, and all in files are fixed.
                Kind::Stretched | Kind::Points => continue,
            };
            kinds.entry(kind).or_default().add(off);
        }
    });
    println!("{kinds:#?}\n{} of {} are as the file says", by_file.1, by_file.0);
    for (kind, allowed) in [
        (Kind::Ball, [1e-5; 3]),
        (Kind::Capsule, [1e-5, 1e-5, 2e-5]),
        (Kind::Solid, [2e-3; 3]),
        (Kind::Mesh, [2e-3; 3]),
        (Kind::MovingParts, [LARGER_BOX; 3]),
    ] {
        kinds[&kind].check(allowed);
    }
    assert!(by_file.1 * 20 > by_file.0 * 19, "files say something else");
}

/// A shape of some points, in our world and in the game's.
fn both(game: &Game, points: &[Vec3], radius: f32) -> (Weight, Weight) {
    let ours =
        Shape::Convex { points: in_units(points), sides: Vec::new(), corners: Vec::new(), radius: radius * METER };
    (Weight::ours(&Mass::of(&ours).unwrap()), GameShape::of_points(game, points, radius).weight(game))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn shapes_of_any_points_weigh_the_same() {
    const TRIES: usize = 100;
    let game = game();
    game.havok();
    let mut random = Random::new(2);
    let mut kinds: [Differences; 3] = Default::default();
    for _ in 0..TRIES {
        for (count, differences) in (1..).zip(&mut kinds) {
            let points: Vec<_> = (0..count).map(|_| any_vector(&mut random)).collect();
            let radius = random.between(0.002, 0.2);
            let (ours, theirs) = both(&game, &points, radius);
            if count < 3 || !is_diagonal(&points, radius) {
                differences.add(ours.off(&theirs, extent(&points) + radius));
            }
        }
    }
    let mut solid = Differences::default();
    for _ in 0..TRIES {
        let (points, radius) = (any_points(&mut random), random.between(0.002, 0.2));
        let (ours, theirs) = both(&game, &points, radius);
        solid.add(ours.off(&theirs, extent(&points)));
    }
    // Some millimeters large.
    let mut tiny = Differences::default();
    for _ in 0..TRIES {
        let points: Vec<_> = (0..6).map(|_| any_vector(&mut random) * 0.005).collect();
        let (ours, theirs) = both(&game, &points, 0.001);
        tiny.add(ours.off(&theirs, extent(&points)));
    }
    println!("{kinds:?}\n{solid:?}\n{tiny:?}");
    assert!(kinds[2].0.len() > 50, "there are too few triangles");
    for kind in &kinds {
        kind.check([1e-4; 3]);
    }
    solid.check([0.02, 0.01, 0.03]);
    tiny.check([1e-5; 3]);
}

/// Whether a triangle lies so that the game does not trust its own inertia, and mixes it with that of the box around it:
/// around one axis, it is less than a tenth of that of a block with twice the sides.
fn is_diagonal(corners: &[Vec3], radius: f32) -> bool {
    let &[a, b, c] = corners else { return false };
    let out = (b - a).cross(c - a).normalize() * radius * 0.5;
    let sides = Bounds::around(corners.iter().flat_map(|&corner| [corner + out, corner - out])).half_size() * 2.0;
    let squares = sides * sides;
    let block = (Vec3::splat(squares.element_sum()) - squares) * (4.0 / 12.0);
    let middle = (a + b + c) / 3.0;
    let spread = corners.iter().map(|&corner| (corner - middle).powf(2.0)).sum::<Vec3>() / 12.0;
    let spread = spread + out * out / 3.0;
    let inertia = Vec3::splat(spread.element_sum()) - spread;
    inertia.cmplt(block * 0.101).any()
}

/// No body in the files of the game needs these: 13 are flat, and the files say how heavy they are.
#[test]
#[ignore = "needs the game's executable and files"]
fn flat_shapes_weigh_as_much_but_turn_harder() {
    let game = game();
    game.havok();
    for count in 4..12_u8 {
        let corner = |corner| {
            let (sine, cosine) = (f32::from(corner) / f32::from(count) * TAU).sin_cos();
            Vec3::new(cosine + 3.0, sine * 0.5, 1.0)
        };
        let points: Vec<_> = (0..count).map(corner).collect();
        let (ours, theirs) = both(&game, &points, 0.02);
        let [mass, center, _] = ours.off(&theirs, 1.0);
        assert!(center < 1e-5, "{count} corners: {ours:?} and {theirs:?}");
        if count == 4 {
            // The game takes two triangles of 1 kg each, whatever their size, and does not make them harder to turn.
            assert_eq!(theirs.kilograms, 2.0);
            let factor = 2.0 / ours.kilograms / INERTIA_FACTOR;
            assert!((ours.inertia * factor).abs_diff_eq(theirs.inertia, 1e-4), "{ours:?} and {theirs:?}");
        } else {
            // The game makes each triangle harder to turn, but not their way around the center.
            assert!(mass < 1e-5, "{count} corners: {ours:?} and {theirs:?}");
            let factor = ours.inertia.z_axis.z / theirs.inertia.z_axis.z;
            assert!((1.0..INERTIA_FACTOR).contains(&factor), "{count} corners: {factor}");
        }
    }
}

/// Blocks as the game makes them: of any size for water, and around the origin for triggers, of which some are planes.
///
/// Boxes that are 1 to 20 mm thick are left out: the game then sometimes takes two corners for one, and up to a third of
/// a plate is missing. Ours keep all corners.
#[test]
#[ignore = "needs the game's executable and files"]
fn blocks_are_made_the_same() {
    const TRIES: usize = 400;
    const RADIUS: f32 = 0.01;
    /// Half of how thick a trigger is that is a plane.
    const PLANE: f32 = RADIUS / METER;

    let game = game();
    game.havok();
    let mut random = Random::new(3);
    let mut weights = Differences::default();
    let mut farthest = 0.0_f32;
    for index in 0..TRIES {
        let mut half = Vec3::from_array(std::array::from_fn(|_| random.between(0.025, 10.0)));
        let mut middle = Vec3::ZERO;
        match index % 4 {
            0 => middle = any_vector(&mut random) * 10.0,
            1 => half.y = PLANE,
            2 => half.z = 0.0,
            _ => {}
        }
        let bounds = Bounds { min: middle - half, max: middle + half };
        let theirs = GameShape::block(&game, bounds, RADIUS);
        let (corners, radius) = theirs.corners();
        let ours = Shape::block_in(Bounds { min: bounds.min * METER, max: bounds.max * METER }, RADIUS * METER);
        let Shape::Convex { points, sides, radius: own_radius, .. } = &ours else { panic!("no block") };
        assert!((own_radius / METER - radius).abs() < 1e-8 && sides.len() == 6);
        for corner in &corners {
            let near = points.iter().map(|point| (*point / METER).distance(*corner)).fold(f32::INFINITY, f32::min);
            farthest = farthest.max(near);
        }
        for point in points {
            let near = corners.iter().map(|corner| (*point / METER).distance(*corner)).fold(f32::INFINITY, f32::min);
            farthest = farthest.max(near);
        }
        let (own, known) = (Weight::ours(&Mass::of(&ours).unwrap()), theirs.known_weight(&game).unwrap());
        weights.add(own.off(&known, half.length()));
    }
    println!("{farthest} m apart, {weights:?}");
    assert!(farthest < 1e-5, "the blocks are different");
    // The game keeps the numbers of a mass with 16 bits.
    weights.check([2e-3; 3]);
}
