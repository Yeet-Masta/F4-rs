//! `f4_ai::combat::shapes` against the game.

use std::{ffi::c_void, ptr};

use f4_ai::combat::shapes::{
    AlignedBox, Body, Capsule, CapsuleSizes, Cone, Group, HalfSpace, Line, Member, OrientedBox, Part, Place, Segment,
    Shape, Solid, Sweep, clusters, first_touch,
};
use f4_core::{
    maths::{AngleOrder, Sphere, direction, rotation},
    random::Random,
};
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Writer};
use glam::Vec3;
use proptest::prelude::*;

/// A shape as the game has it in memory.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Memory {
    bytes: [u8; 160],
}

/// Where the game keeps the numbers of its kinds of shapes: for each solid the one that is not swept, and those that are
/// swept once and twice.
const KINDS: [[usize; 3]; 7] = [
    [0x1_45a5_cfb0, 0x1_45a5_cfe0, 0x1_45a5_cfec],
    [0x1_45a5_cfb4, 0x1_45a5_cfbc, 0x1_45a5_cff0],
    [0x1_45a5_cfb8, 0x1_45a5_cfdc, 0x1_45a5_cff4],
    [0x1_45a5_cfc0, 0x1_45a5_cfc4, 0x1_45a5_cff8],
    [0x1_45a5_cfc8, 0x1_45a5_cfe4, 0x1_45a5_cffc],
    [0x1_45a5_cfcc, 0x1_45a5_cfd8, 0x1_45a5_cfd4],
    [0x1_45a5_cfd0, 0x1_45a5_cfe8, 0x1_45a5_d000],
];

const IS_MOVING: u8 = 2;

/// Writes one field after another into memory of the game.
struct Fields {
    memory: Memory,
    position: usize,
}

impl Fields {
    fn bytes(&mut self, bytes: &[u8]) {
        self.memory.bytes[self.position..][..bytes.len()].copy_from_slice(bytes);
        self.position += bytes.len();
    }

    fn numbers<const N: usize>(&mut self, numbers: impl Into<[f32; N]>) {
        for number in numbers.into() {
            self.bytes(&number.to_le_bytes());
        }
    }

    fn segment(&mut self, segment: &Segment) {
        self.numbers(segment.start());
        self.numbers(segment.vector());
        self.numbers([segment.vector().length_squared()]);
    }

    fn solid(&mut self, solid: &Solid) {
        match solid {
            Solid::Point(point) => self.numbers(*point),
            Solid::Ball(ball) => self.numbers(ball.center.extend(ball.radius)),
            Solid::Capsule(capsule) => {
                self.segment(&capsule.segment);
                self.numbers([capsule.radius]);
            }
            Solid::Cone(cone) => {
                self.segment(&cone.segment);
                self.numbers([cone.start_radius, cone.end_radius]);
            }
            Solid::AlignedBox(solid) => {
                self.numbers(solid.min);
                self.numbers(solid.max);
            }
            Solid::Box(solid) => {
                for axis in solid.axes {
                    self.numbers(axis.extend(0.0));
                }
                self.numbers(solid.center);
                self.numbers(solid.half_size);
            }
            Solid::HalfSpace(solid) => {
                self.numbers(solid.plane.normal.extend(solid.plane.distance));
                self.numbers(solid.point);
            }
        }
    }
}

fn place_of(solid: &Solid) -> usize {
    match solid {
        Solid::Point(_) => 0,
        Solid::Ball(_) => 1,
        Solid::Capsule(_) => 2,
        Solid::Cone(_) => 3,
        Solid::AlignedBox(_) => 4,
        Solid::Box(_) => 5,
        Solid::HalfSpace(_) => 6,
    }
}

/// The number that the game has given to a kind of shape.
fn kind(game: &Game, solid: usize, sweeps: usize) -> u8 {
    // SAFETY: a number in the image.
    unsafe { *game.global::<u8>(KINDS[solid][sweeps]) }
}

impl Memory {
    fn new(game: &Game, shape: &Shape) -> Self {
        let solid = place_of(&shape.solid);
        // Boxes are aligned to 16 bytes, and so is what has one in it.
        let alignment = if solid == 5 { 16 } else { 4 };
        let paths = match shape.sweep {
            Sweep::None => vec![],
            Sweep::Once(path) => vec![path],
            Sweep::Twice(first, second) => vec![first, second],
        };
        let mut fields = Fields { memory: Self { bytes: [0; 160] }, position: 0 };
        for sweeps in (0..=paths.len()).rev() {
            fields.position = fields.position.next_multiple_of(alignment);
            let flags = if shape.is_moving && sweeps == paths.len() { IS_MOVING } else { 0 };
            fields.bytes(&[0, 0, kind(game, solid, sweeps), flags]);
        }
        fields.position = fields.position.next_multiple_of(alignment);
        fields.solid(&shape.solid);
        for path in paths {
            fields.position = fields.position.next_multiple_of(alignment);
            fields.numbers(path);
        }
        fields.memory
    }

    fn kind(&self) -> usize {
        usize::from(self.bytes[2])
    }
}

/// Lets the game build its tables of functions for each pair of shapes.
fn prepare(game: &Game) {
    const TABLES: usize = 0x1_45a5_cf50;
    // SAFETY: `CombatMathUtilities::Init`, which the game calls once. The pointer is its table.
    unsafe {
        if (*game.global::<usize>(TABLES)) == 0 {
            game.function::<unsafe extern "win64" fn()>(0x1_408c_a090)();
        }
    }
}

type Question<T> = unsafe extern "win64" fn(*const Memory, *const Memory) -> T;

/// Calls the function for a pair of shapes that stands in a table of the game.
fn ask<T>(game: &Game, table: usize, one: &Memory, other: &Memory) -> T {
    // SAFETY: `prepare` has made the tables, which have a row for each kind and in it a function for each.
    unsafe {
        let rows = *game.global::<*const *const Question<T>>(table);
        (*(*rows.add(one.kind())).add(other.kind()))(one, other)
    }
}

const OVERLAPS: usize = 0x1_45a5_cf50;
const DISTANCE: usize = 0x1_45a5_cf58;

/// Shapes of all kinds, near each other.
struct Scene {
    random: Random,
    /// Where it is, which may be far from the middle of the world.
    place: Vec3,
    /// Round numbers only, so that shapes often touch or are at the same place.
    is_round: bool,
}

impl Scene {
    fn new(seed: u32) -> Self {
        let mut random = Random::new(seed);
        let place = if seed % 4 == 3 { Vec3::new(-187_392.0, 94_208.0, 12_800.0) } else { Vec3::ZERO };
        Self { is_round: random.number() % 2 == 0, random, place }
    }

    fn number(&mut self, size: f32) -> f32 {
        let part = self.random.signed_unit();
        if self.is_round { (part * 4.0).round() * 0.25 * size } else { part * size }
    }

    fn vector(&mut self, size: f32) -> Vec3 {
        Vec3::new(self.number(size), self.number(size), self.number(size))
    }

    fn point(&mut self) -> Vec3 {
        self.place + self.vector(256.0)
    }

    /// A radius or half a size, sometimes 0.
    fn size(&mut self) -> f32 {
        self.number(64.0).abs()
    }

    fn solid(&mut self, kind: usize) -> Solid {
        match kind {
            0 => Solid::Point(self.point()),
            1 => Solid::Ball(Sphere { center: self.point(), radius: self.size() }),
            2 => Solid::Capsule(Capsule { segment: Segment::between(self.point(), self.point()), radius: self.size() }),
            3 => Solid::Cone(Cone {
                segment: Segment::between(self.point(), self.point()),
                start_radius: self.size(),
                end_radius: self.size(),
            }),
            4 => {
                let (one, other) = (self.point(), self.point());
                Solid::AlignedBox(AlignedBox { min: one.min(other), max: one.max(other) })
            }
            5 => {
                let turn = rotation::from_angles(AngleOrder::Xyz, self.vector(std::f32::consts::PI));
                Solid::Box(OrientedBox {
                    axes: turn.to_cols_array_2d().map(Vec3::from_array),
                    center: self.point(),
                    half_size: Vec3::new(self.size(), self.size(), self.size()),
                })
            }
            _ => {
                let normal = direction(self.vector(1.0));
                let normal = if normal == Vec3::ZERO { Vec3::Z } else { normal };
                Solid::HalfSpace(HalfSpace::new(normal, self.point()))
            }
        }
    }

    fn shape(&mut self, kind: usize, sweeps: usize) -> Shape {
        let solid = self.solid(kind);
        let sweep = match sweeps {
            0 => Sweep::None,
            1 => Sweep::Once(self.vector(128.0)),
            _ => Sweep::Twice(self.vector(128.0), self.vector(128.0)),
        };
        Shape { solid, sweep, is_moving: self.random.number() % 2 == 0 }
    }
}

/// The bits of numbers, to compare them. Which undefined number comes out is not defined in either language.
fn bits<const N: usize>(numbers: impl Into<[f32; N]>) -> [u32; N] {
    numbers.into().map(|number| if number.is_nan() { f32::NAN.to_bits() } else { number.to_bits() })
}

/// As many scenes as end within seconds. `PROPTEST_CASES` tries more.
fn scenes(cases: u32) -> ProptestConfig {
    if std::env::var_os("PROPTEST_CASES").is_some() {
        ProptestConfig::default()
    } else {
        ProptestConfig::with_cases(cases)
    }
}

/// A line as the game has it in memory: start, vector and squared length.
fn line_in_memory(line: &Segment) -> [f32; 7] {
    let (start, vector) = (line.start(), line.vector());
    [start.x, start.y, start.z, vector.x, vector.y, vector.z, vector.length_squared()]
}

proptest! {
    #![proptest_config(scenes(400))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn all_pairs_of_shapes(seed: u32) {
        let game = game();
        prepare(&game);
        let mut scene = Scene::new(seed);
        for one in 0..21 {
            for other in 0..21 {
                let (one, other) = (scene.shape(one % 7, one / 7), scene.shape(other % 7, other / 7));
                let (original, other_original) = (Memory::new(&game, &one), Memory::new(&game, &other));
                let theirs: f32 = ask(&game, DISTANCE, &original, &other_original);
                prop_assert_eq!(bits([one.distance(&other)]), bits([theirs]), "{:?} and {:?}", one, other);
                let theirs: bool = ask(&game, OVERLAPS, &original, &other_original);
                prop_assert_eq!(one.overlaps(&other), theirs, "{:?} and {:?}", one, other);
            }
        }
    }
}

/// Lets the game say which part of a line is inside of something.
fn part(game: &Game, address: usize, line: &Segment, solid: *const c_void) -> Option<[u32; 2]> {
    type Through = unsafe extern "win64" fn(*const f32, *const c_void, *mut f32, *mut f32) -> bool;

    let [mut from, mut to] = [0.0; 2];
    let line = line_in_memory(line);
    // SAFETY: the signature of `CalculateIntersection` for a line and a solid.
    unsafe { game.function::<Through>(address)(line.as_ptr(), solid, &mut from, &mut to) }.then(|| bits([from, to]))
}

/// Checks the part of a segment that is in a ball. If the segment only just touches the ball, the game may say that the
/// part has an undefined end, and here it is a single point.
fn check_part_in_ball(ours: Option<Part>, theirs: Option<[u32; 2]>) -> Result<(), TestCaseError> {
    if let (Some(ours), Some([start, end])) = (ours, theirs)
        && f32::from_bits(end).is_nan()
    {
        prop_assert_eq!(f32::from_bits(start), 0.0);
        prop_assert!(ours.from == ours.to && (0.0..=1.0).contains(&ours.from), "{:?}", ours);
    } else {
        prop_assert_eq!(ours.map(|Part { from, to }| bits([from, to])), theirs);
    }
    Ok(())
}

proptest! {
    #![proptest_config(scenes(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn lines_through_solids(seed: u32) {
        let game = game();
        let mut scene = Scene::new(seed);
        let segment = Segment::between(scene.point(), scene.point());
        let line = Line(segment);
        let ours = |part: Option<Part>| part.map(|Part { from, to }| bits([from, to]));
        let theirs = |address, solid| part(&game, address, &segment, ptr::from_ref(&Memory::new(&game, &Shape::from(solid))).cast());

        let Solid::Ball(ball) = scene.solid(1) else { unreachable!() };
        check_part_in_ball(segment.through_ball(&ball), theirs(0x1_408c_7790, Solid::Ball(ball)))?;
        if segment.vector() != Vec3::ZERO {
            prop_assert_eq!(ours(line.through_ball(&ball)), theirs(0x1_408c_76b0, Solid::Ball(ball)));
        }
        let touching = Segment::along(ball.center + Vec3::new(-1.0, 0.0, ball.radius), Vec3::X * 2.0);
        let original = Memory::new(&game, &Solid::Ball(ball).into());
        let theirs_touching = part(&game, 0x1_408c_76b0, &touching, ptr::from_ref(&original).cast());
        prop_assert_eq!(ours(Line(touching).through_ball(&ball)), theirs_touching);
        check_part_in_ball(segment.map_through_ball(&ball), theirs(0x1_408c_82c0, Solid::Ball(ball)))?;
        let Solid::AlignedBox(solid) = scene.solid(4) else { unreachable!() };
        prop_assert_eq!(ours(segment.through_aligned_box(&solid)), theirs(0x1_4091_d2b0, Solid::AlignedBox(solid)));
        prop_assert_eq!(ours(line.through_aligned_box(&solid)), theirs(0x1_4091_d040, Solid::AlignedBox(solid)));
        let Solid::Box(solid) = scene.solid(5) else { unreachable!() };
        prop_assert_eq!(ours(segment.through_box(&solid)), theirs(0x1_408c_7c10, Solid::Box(solid)));
        prop_assert_eq!(ours(line.through_box(&solid)), theirs(0x1_408c_7920, Solid::Box(solid)));
        let Solid::HalfSpace(solid) = scene.solid(6) else { unreachable!() };
        prop_assert_eq!(ours(segment.through_half_space(&solid)), theirs(0x1_408c_7fb0, Solid::HalfSpace(solid)));
        prop_assert_eq!(ours(line.through_half_space(&solid)), theirs(0x1_408c_7f00, Solid::HalfSpace(solid)));
    }

    /// Functions that the game uses outside of its tables.
    #[test]
    #[ignore = "needs the game's executable"]
    fn capsules_and_lines_by_themselves(seed: u32) {
        type Overlaps = unsafe extern "win64" fn(*const c_void, *const Memory) -> bool;
        type Distance = unsafe extern "win64" fn(*const Memory, *const Memory) -> f32;

        let game = game();
        let mut scene = Scene::new(seed);
        let segment = Segment::between(scene.point(), scene.point());
        let (Solid::Ball(sphere), Solid::Box(solid)) = (scene.solid(1), scene.solid(5)) else { unreachable!() };
        let ball = Solid::Ball(sphere);
        let (one, other) = (scene.solid(2), scene.solid(2));
        let memory = |solid: Solid| Memory::new(&game, &solid.into());
        let (ball_in_memory, box_in_memory) = (memory(ball), memory(Solid::Box(solid)));
        let (one_in_memory, other_in_memory) = (memory(one), memory(other));
        let line = line_in_memory(&segment);
        let capsule = ptr::from_ref(&one_in_memory).cast();
        // SAFETY: `CheckIntersection` for a line and a ball or box, and for a capsule and a ball or capsule. Then
        // `CalculateDistance` for a capsule and a ball.
        let (line_and_ball, line_and_box, capsule_and_ball, capsules, distance) = unsafe {
            (
                game.function::<Overlaps>(0x1_408c_4fe0)(line.as_ptr().cast(), &ball_in_memory),
                game.function::<Overlaps>(0x1_408c_51a0)(line.as_ptr().cast(), &box_in_memory),
                game.function::<Overlaps>(0x1_408c_5360)(capsule, &ball_in_memory),
                game.function::<Overlaps>(0x1_408c_53a0)(capsule, &other_in_memory),
                game.function::<Distance>(0x1_408c_59c0)(&one_in_memory, &ball_in_memory),
            )
        };
        let one = Shape::from(one);
        prop_assert_eq!(segment.through_ball(&sphere).is_some(), line_and_ball);
        prop_assert_eq!(segment.through_box(&solid).is_some(), line_and_box);
        prop_assert_eq!(one.overlaps(&ball.into()), capsule_and_ball);
        prop_assert_eq!(one.overlaps(&other.into()), capsules);
        prop_assert_eq!(bits([one.distance(&ball.into())]), bits([distance]));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn lines_and_points(seed: u32) {
        type Distance = unsafe extern "win64" fn(*const f32, *const f32) -> f32;
        type Nearest = unsafe extern "win64" fn(*const f32, *const f32, *mut f32);
        type Crossing = unsafe extern "win64" fn(*const f32, *const f32, *mut f32) -> bool;

        let game = game();
        let mut scene = Scene::new(seed);
        let segment = Segment::between(scene.point(), scene.point());
        let other = Segment::between(scene.point(), scene.point());
        let point = scene.point();
        let (line, other_line, place) = (line_in_memory(&segment), line_in_memory(&other), point.to_array());
        // SAFETY: the signature of the functions for a line and a point, which are `CalculateDistanceSquared`,
        // `CalculateXYDistanceSquared` and `CalculateClosestPosition2D`.
        let ask = |address| unsafe { game.function::<Distance>(address)(line.as_ptr(), place.as_ptr()) };
        prop_assert_eq!(bits([segment.distance_squared_to(point)]), bits([ask(0x1_408c_5e00)]));
        prop_assert_eq!(bits([segment.map_distance_squared_to(point)]), bits([ask(0x1_408c_71a0)]));
        prop_assert_eq!(bits([segment.map_place_of(point)]), bits([ask(0x1_408c_8a00)]));
        // Lines count as parallel if they are short or nearly so.
        let short = Segment::along(segment.start(), scene.vector(0.2));
        let other_short = Segment::along(segment.start() + scene.vector(0.2), scene.vector(0.2));
        for (one, other) in [(segment, other), (short, other_short)] {
            let (line, other_line) = (line_in_memory(&one), line_in_memory(&other));
            // SAFETY: the same for two lines.
            let theirs = unsafe { game.function::<Distance>(0x1_408c_5f50)(line.as_ptr(), other_line.as_ptr()) };
            prop_assert_eq!(bits([one.distance_squared_between(&other)]), bits([theirs]));
        }

        let mut nearest = [0.0; 3];
        // SAFETY: `CalculateClosestPoint` for a line and a point.
        unsafe { game.function::<Nearest>(0x1_408c_84e0)(line.as_ptr(), place.as_ptr(), nearest.as_mut_ptr()) };
        prop_assert_eq!(bits(segment.nearest_to(point)), bits(nearest));

        let mut crossing = 0.0;
        // SAFETY: `Calculate2DIntersection` for two lines.
        let crosses = unsafe { game.function::<Crossing>(0x1_408c_8400)(line.as_ptr(), other_line.as_ptr(), &mut crossing) };
        prop_assert_eq!(segment.map_crossing(&other).map(|place| bits([place])), crosses.then(|| bits([crossing])));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn balls_that_move(seed: u32) {
        type Touch = unsafe extern "win64" fn(*const Memory, *const Memory, *mut f32) -> bool;

        let game = game();
        let mut scene = Scene::new(seed);
        let (Solid::Ball(one), Solid::Ball(other)) = (scene.solid(1), scene.solid(1)) else { unreachable!() };
        let (path, other_path) = (scene.vector(512.0), scene.vector(512.0));
        // Two that nearly touch and hardly move.
        let small = Sphere { center: Vec3::ZERO, radius: 0.5 };
        let beside = Sphere { center: Vec3::X + Vec3::X * scene.number(0.01).abs(), radius: 0.5 };
        let (step, other_step) = (scene.vector(0.01), scene.vector(0.01));
        for (one, path, other, other_path) in [(one, path, other, other_path), (small, step, beside, other_step)] {
            let original = Memory::new(&game, &Shape::swept(Solid::Ball(one), path));
            let other_original = Memory::new(&game, &Shape::swept(Solid::Ball(other), other_path));
            let mut time = 0.0;
            // SAFETY: `CalculateIntersection` for two balls that are swept.
            let touch = unsafe { game.function::<Touch>(0x1_408c_8080)(&original, &other_original, &mut time) };
            let ours = first_touch(&one, path, &other, other_path);
            prop_assert_eq!(ours.map(|time| bits([time])), touch.then(|| bits([time])));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn shapes_in_motion(seed: u32) {
        type Create = unsafe extern "win64" fn(*mut Memory, *const Memory, *const Vec3) -> *mut Memory;
        /// `CreateGenericMovingShape` for a kind of solid that is swept once or not.
        const FUNCTIONS: [(usize, usize, usize); 5] =
            [(1, 0, 0x1_410a_ac80), (2, 0, 0x1_410a_a900), (3, 0, 0x1_410a_aac0), (2, 1, 0x1_410a_a530), (3, 1, 0x1_410a_a710)];

        let game = game();
        let mut scene = Scene::new(seed);
        // Some hardly move.
        for path in [scene.vector(512.0), scene.vector(0.016)] {
            for (kind, sweeps, address) in FUNCTIONS {
                let solid = scene.solid(kind);
                let area = (sweeps == 1).then(|| scene.vector(128.0));
                let original = Memory::new(&game, &area.map_or(solid.into(), |area| Shape::swept(solid, area)));
                let mut theirs = Memory { bytes: [0; 160] };
                // SAFETY: the signature of these functions, which put their result where the first argument says.
                unsafe { game.function::<Create>(address)(&mut theirs, &original, &path) };
                let ours = Shape::in_motion(solid, area, path);
                let size = 4 * (sweeps + 2) + 12 * (sweeps + 1) + [0, 16, 32, 36][kind];
                let size = if ours.is_moving { size } else { size - 16 };
                prop_assert_eq!(&Memory::new(&game, &ours).bytes[..size], &theirs.bytes[..size], "{:?}", ours);
            }
        }
    }

    /// Among other pairs, most capsules are so wide that they overlap.
    #[test]
    #[ignore = "needs the game's executable"]
    fn swept_capsules_without_a_width(seed: u32) {
        let game = game();
        prepare(&game);
        let mut scene = Scene::new(seed);
        let (one, other) = (Segment::between(scene.point(), scene.point()), Segment::between(scene.point(), scene.point()));
        let [one, other] = [one, other].map(|segment| Solid::Capsule(Capsule { segment, radius: 0.0 }));
        let (one, other) = (Shape::swept(one, scene.vector(512.0)), Shape::from(other));
        let (original, other_original) = (Memory::new(&game, &one), Memory::new(&game, &other));
        let theirs: f32 = ask(&game, DISTANCE, &original, &other_original);
        prop_assert_eq!(bits([one.distance(&other)]), bits([theirs]));
        prop_assert_eq!(one.overlaps(&other), ask::<bool>(&game, OVERLAPS, &original, &other_original));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn where_shapes_are(seed: u32) {
        /// What the game has for each kind of shape is this large. The functions for its place come second and third.
        const SIZE: usize = 64;
        const DESCRIPTIONS: usize = 0x1_45a5_cf48;
        type Get = unsafe extern "win64" fn(*const Memory, *mut f32);
        type Set = unsafe extern "win64" fn(*mut Memory, *const f32);

        let game = game();
        prepare(&game);
        let mut scene = Scene::new(seed);
        for number in 0..21 {
            let mut shape = scene.shape(number % 7, number / 7);
            let mut original = Memory::new(&game, &shape);
            let location = scene.point().to_array();
            let mut theirs = [0.0; 3];
            // SAFETY: `prepare` has made the descriptions.
            unsafe {
                let description = (*game.global::<*const u8>(DESCRIPTIONS)).add(SIZE * original.kind());
                description.add(8).cast::<Get>().read()(&original, theirs.as_mut_ptr());
                description.add(16).cast::<Set>().read()(&mut original, location.as_ptr());
            }
            prop_assert_eq!(bits(shape.solid.location()), bits(theirs));
            shape.solid.move_to(Vec3::from_array(location));
            prop_assert_eq!(Memory::new(&game, &shape).bytes, original.bytes, "{:?}", shape);
        }
    }
}

/// A box of the game, as the Rust has it.
fn read_box(memory: &Memory) -> OrientedBox {
    let number = |place: usize| f32::from_le_bytes(memory.bytes[place..place + 4].try_into().unwrap());
    let vector = |place| Vec3::new(number(place), number(place + 4), number(place + 8));
    OrientedBox { axes: [0x10, 0x20, 0x30].map(vector), center: vector(0x40), half_size: vector(0x4c) }
}

/// An array of the game.
#[repr(C)]
struct ScrapArray {
    heap: usize,
    items: *const Vec3,
    capacity: usize,
    count: u32,
}

proptest! {
    #![proptest_config(scenes(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn a_box_around_places(seed: u32, count in 0_usize..12) {
        type Around = unsafe extern "win64" fn(*const ScrapArray, f32, *const Vec3, *mut Memory);

        let game = game();
        let mut scene = Scene::new(seed);
        let places: Vec<_> = (0..count).map(|_| scene.point()).collect();
        let (heading, margin) = (scene.number(7.0), scene.vector(64.0).abs());
        let array = ScrapArray { heap: 0, items: places.as_ptr(), capacity: count, count: count as u32 };
        let mut theirs = Memory { bytes: [0; 160] };
        // SAFETY: `CreateBoundingBox` for places, a heading and a margin.
        unsafe { game.function::<Around>(0x1_408c_9750)(&array, heading, &margin, &mut theirs) };
        let (ours, theirs) = (OrientedBox::around(&places, heading, margin), read_box(&theirs));
        if count == 0 {
            // The game divides by their number, and gives a box that is nowhere.
            prop_assert!(theirs.center.is_nan());
            prop_assert_eq!(ours.center, Vec3::ZERO);
            return Ok(());
        }
        // The game works out sine and cosine in two ways, one of which is an approximation.
        let precision = 2e-6 * (1.0 + ours.center.length() + ours.half_size.length());
        prop_assert!(ours.center.abs_diff_eq(theirs.center, precision), "{:?} {:?}", ours, theirs);
        prop_assert!(ours.half_size.abs_diff_eq(theirs.half_size, precision), "{:?} {:?}", ours, theirs);
        for (ours, theirs) in ours.axes.into_iter().zip(theirs.axes) {
            prop_assert!(ours.abs_diff_eq(theirs, 1e-6), "{:?} {:?}", ours, theirs);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn a_box_that_grows(seed: u32) {
        type Grow = unsafe extern "win64" fn(*mut Memory, *const Vec3, f32);

        let game = game();
        let mut scene = Scene::new(seed);
        let solid = scene.solid(5);
        let (point, radius) = (scene.point(), scene.size());
        let mut theirs = Memory::new(&game, &solid.into());
        // SAFETY: `Box::AddPoint`.
        unsafe { game.function::<Grow>(0x1_408c_49b0)(&mut theirs, &point, radius) };
        let Solid::Box(mut ours) = solid else { unreachable!() };
        ours.grow(point, radius);
        let theirs = read_box(&theirs);
        prop_assert_eq!(bits(ours.center), bits(theirs.center));
        prop_assert_eq!(bits(ours.half_size), bits(theirs.half_size));
    }
}

/// A `ShapeCollection`, which has its shapes elsewhere.
#[repr(C)]
struct Collection {
    capacity: u32,
    shapes: *mut Memory,
    unused: [u8; 0x138],
    count: u32,
}

/// A member of a group as the game has it in memory.
fn in_memory(game: &Game, member: &Member) -> Memory {
    let mut memory = Memory::new(game, &member.shape);
    memory.bytes[..2].copy_from_slice(&member.id.to_le_bytes());
    memory.bytes[3] |= u8::from(member.is_forbidden);
    memory
}

/// A group, also as the game has it in memory.
fn group(game: &Game, scene: &mut Scene, count: usize) -> (Group, Vec<Memory>) {
    let members = (0..count).map(|_| {
        let kind = scene.random.below(21) as usize;
        let id = scene.random.below(3) as u16 * 256;
        Member { id, shape: scene.shape(kind % 7, kind / 7), is_forbidden: scene.random.below(3) == 0 }
    });
    let group = Group { members: members.collect() };
    let original = group.members.iter().map(|member| in_memory(game, member)).collect();
    (group, original)
}

impl Collection {
    fn new(shapes: &mut [Memory]) -> Self {
        Self {
            capacity: shapes.len() as u32,
            shapes: shapes.as_mut_ptr(),
            unused: [0; 0x138],
            count: shapes.len() as u32,
        }
    }
}

/// What the game writes into a save, and reads from it.
#[repr(C)]
struct Buffer {
    table: usize,
    data: *mut u8,
    size: u32,
    position: u32,
    unused: u64,
    loaded_size: u32,
    loaded_position: u32,
}

impl Buffer {
    fn new(data: &mut [u8]) -> Self {
        let size = data.len() as u32;
        Self { table: 0, data: data.as_mut_ptr(), size, position: 0, unused: 0, loaded_size: size, loaded_position: 0 }
    }
}

proptest! {
    #![proptest_config(scenes(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn groups(seed: u32, count in 0_usize..5) {
        type Fits = unsafe extern "win64" fn(*const Collection, *const Memory) -> bool;
        type Remove = unsafe extern "win64" fn(*mut Collection, u16);

        let game = game();
        prepare(&game);
        let mut scene = Scene::new(seed);
        let (mut ours, mut original) = group(&game, &mut scene, count);
        let mut theirs = Collection::new(&mut original);
        let kind = scene.random.below(21) as usize;
        let shape = scene.shape(kind % 7, kind / 7);
        let asked = Memory::new(&game, &shape);
        // SAFETY: `ShapeCollection::CheckIntersection` and `CheckIntersectionAny`.
        let [all, any] = [0x1_408c_4be0, 0x1_408c_4ca0].map(|address| unsafe { game.function::<Fits>(address)(&theirs, &asked) });
        prop_assert_eq!((ours.fits_all(&shape), ours.fits_any(&shape)), (all, any));

        ours.remove(256);
        // SAFETY: `ShapeCollection::RemoveShapes`.
        unsafe { game.function::<Remove>(0x1_408c_4bb0)(&mut theirs, 256) };
        let ids: Vec<_> = original[..theirs.count as usize].iter().map(|it| [it.bytes[0], it.bytes[1]]).collect();
        prop_assert_eq!(ours.members.iter().map(|member| member.id.to_le_bytes()).collect::<Vec<_>>(), ids);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn shapes_that_join_a_group(seed: u32, id: u16, is_forbidden: bool) {
        type AddBall = unsafe extern "win64" fn(*mut Collection, *const Memory, u16, u8);
        type AddCone = unsafe extern "win64" fn(*mut Collection, *const Memory);
        type AddAny = unsafe extern "win64" fn(*mut Collection, *const Memory, u16);
        /// Says that the first two shapes are in the collection itself, where the pointer would be.
        const INSIDE: u32 = 0x8000_0002;

        let game = game();
        let mut scene = Scene::new(seed);
        let (ball, cone, any) = (scene.shape(1, 0), scene.shape(3, 0), scene.shape(seed as usize % 7, 2));
        let [ball, cone, any] = [ball, cone, any].map(|shape| Shape { is_moving: false, ..shape });
        let empty = || Collection { capacity: INSIDE, shapes: ptr::null_mut(), unused: [0; 0x138], count: 0 };
        let (mut theirs, mut more) = (empty(), empty());
        // SAFETY: `ShapeCollection::AddShape` for a ball, a cone, and a shape of any kind.
        unsafe {
            let [ball, cone, any] = [ball, cone, any].map(|shape| Memory::new(&game, &shape));
            game.function::<AddBall>(0x1_408a_fed0)(&mut theirs, &ball, id, u8::from(is_forbidden));
            game.function::<AddCone>(0x1_408a_fe50)(&mut theirs, &cone);
            game.function::<AddAny>(0x1_411f_0280)(&mut more, &any, id);
        }
        prop_assert_eq!((theirs.count, more.count), (2, 1));

        let mut ours = Group::default();
        ours.add(id, ball, is_forbidden);
        ours.add(0, cone, false);
        ours.add(id, any, false);
        // SAFETY: the first shapes are behind the capacity.
        let shape = |from: &Collection, place| unsafe { ptr::from_ref(&from.shapes).cast::<[u8; 160]>().add(place).read() };
        // The game leaves what was there before behind the smaller ones.
        let theirs = [(shape(&theirs, 0), 20), (shape(&theirs, 1), 40), (shape(&more, 0), 160)];
        for (member, (theirs, size)) in ours.members.iter().zip(theirs) {
            prop_assert_eq!(&in_memory(&game, member).bytes[..size], &theirs[..size], "{:?}", member);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn groups_in_saves(seed: u32, count in prop_oneof![9 => 0_usize..5, 1 => 62_usize..67]) {
        /// The manager of saves, which the game asks whether it may write.
        const MANAGER: usize = 0x1_45a7_35c8;
        const MOST: usize = 70 * 170;
        type Save = unsafe extern "win64" fn(*mut Buffer, *const Collection);
        type LoadShape = unsafe extern "win64" fn(*mut Buffer, *mut Memory);

        let game = game();
        prepare(&game);
        let mut scene = Scene::new(seed);
        let (ours, mut original) = group(&game, &mut scene, count);
        let mut theirs = vec![0; MOST];
        let mut buffer = Buffer::new(&mut theirs);
        let manager = [0_u64; 16];
        // SAFETY: `CombatMathUtilities::Save` for a group. The manager is there for as long as the game needs it.
        unsafe {
            let before = ptr::replace(game.global::<*const u64>(MANAGER), manager.as_ptr());
            game.function::<Save>(0x1_408c_9e60)(&mut buffer, &Collection::new(&mut original));
            *game.global(MANAGER) = before;
        }
        theirs.truncate(buffer.position as usize);

        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        ours.save(&mut writer);
        let saved = writer.finish();
        prop_assert!(saved == theirs, "{:?}", ours);

        let mut reader = Reader::new(&theirs, &forms, 0);
        prop_assert_eq!(Group::load(&mut reader).unwrap(), ours);
        reader.finish().unwrap();

        // The other way around: the game reads what was written here.
        let mut saved = saved[if count < 64 { 1 } else { 2 }..].to_vec();
        let mut buffer = Buffer::new(&mut saved);
        for original in original {
            let mut loaded = Memory { bytes: [0; 160] };
            // SAFETY: `CombatMathUtilities::Load` for one shape.
            unsafe { game.function::<LoadShape>(0x1_408c_9d80)(&mut buffer, &mut loaded) };
            prop_assert_eq!(loaded.bytes, original.bytes);
        }
        prop_assert_eq!(buffer.loaded_position as usize, saved.len());
    }
}

/// As much of an `Actor` as the capsule needs. What the game asks its functions for stands behind it.
#[repr(C)]
struct Actor {
    table: *const [*const c_void; 0x120],
    unused: [u8; 0xc8],
    location: Vec3,
    unused_too: [u8; 0x58],
    state: u32,
    unused_as_well: [u8; 0x400],
    radius: f32,
    height: f32,
    float_height: f32,
    looking: f32,
    heading: f32,
    head: Vec3,
}

/// Stand-ins for functions of `Actor`, which would need all of it.
mod stand_ins {
    use glam::Vec3;

    use super::Actor;

    macro_rules! numbers {
        ($($name:ident)*) => {$(
            pub unsafe extern "win64" fn $name(actor: *const Actor) -> f32 {
                // SAFETY: the test gives the game an object of this type.
                unsafe { (*actor).$name }
            }
        )*};
    }
    numbers!(radius height float_height looking heading);

    pub unsafe extern "win64" fn head(actor: *const Actor, head: *mut Vec3, which: i32) -> *mut Vec3 {
        assert_eq!(which, 2, "the game asks for the head");
        // SAFETY: as above, and the game gives room for the result.
        unsafe { *head = (*actor).head };
        head
    }
}

proptest! {
    #![proptest_config(scenes(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_capsule_around_an_actor(seed: u32, weapon in 0_u32..8, seat in 0_u32..16) {
        type Create = unsafe extern "win64" fn(*const Actor, *mut Memory, f32);
        type CreateMoving = unsafe extern "win64" fn(*const Actor, *const Vec3, *mut Memory);
        type Heading = unsafe extern "win64" fn(f32, f32, *mut Vec3);

        let mut game = game();
        // SAFETY: the stand-ins have the signatures of `GetRadius`, `GetCurrentHeight`, `GetFloatHeight` and
        // `GetLooking`. No other test here needs the game's own.
        unsafe {
            game.replace(0x1_40d8_64d0, stand_ins::radius as *const c_void);
            game.replace(0x1_40d8_6a10, stand_ins::height as *const c_void);
            game.replace(0x1_40d8_6820, stand_ins::float_height as *const c_void);
            game.replace(0x1_40d9_8240, stand_ins::looking as *const c_void);
        }
        let mut table = [ptr::null(); 0x120];
        table[0x638 / 8] = stand_ins::heading as *const c_void;
        table[0x898 / 8] = stand_ins::head as *const c_void;

        let sizes: CapsuleSizes = game.settings(seed);
        let mut scene = Scene::new(seed);
        let actor = Actor {
            table: &table,
            unused: [0; 0xc8],
            location: scene.point(),
            unused_too: [0; 0x58],
            state: weapon << 11 | seat << 14,
            unused_as_well: [0; 0x400],
            radius: scene.size(),
            height: scene.number(128.0).abs(),
            float_height: scene.number(10.0).max(0.0),
            looking: scene.number(1.5),
            heading: scene.number(7.0),
            head: scene.point(),
        };
        let mut facing = Vec3::ZERO;
        // SAFETY: `CombatUtilities::CalculateHeadingVector`.
        unsafe { game.function::<Heading>(0x1_410b_7880)(actor.heading, actor.looking, &mut facing) };
        // The weapon is being fired or the like, and the actor sits in cover.
        let is_leaning = matches!(weapon, 4 | 5) && matches!(seat, 6 | 8);
        let body = Body {
            feet: actor.location,
            leaning_head: is_leaning.then_some(actor.head),
            facing,
            radius: actor.radius,
            height: actor.height,
            is_floating: actor.float_height > 0.0,
        };
        let (extra, path) = (scene.number(32.0), scene.vector(300.0));
        let mut capsule = Memory { bytes: [0; 160] };
        let mut moving = Memory { bytes: [0; 160] };
        // SAFETY: `CreateCapsule` and `CreateMovingCapsule`.
        unsafe {
            game.function::<Create>(0x1_408c_8b50)(&actor, &mut capsule, extra);
            game.function::<CreateMoving>(0x1_408c_8ed0)(&actor, &path, &mut moving);
        }
        let ours = Solid::Capsule(body.capsule(&sizes, extra)).into();
        prop_assert_eq!(Memory::new(&game, &ours).bytes, capsule.bytes, "{:?}", body);
        let ours = Shape::moving(Solid::Capsule(body.capsule(&sizes, 0.0)), path);
        prop_assert_eq!(Memory::new(&game, &ours).bytes, moving.bytes, "{:?}", body);
    }
}

/// A `ClusterMember`: somebody in a fight, and the cluster that they were in before.
#[repr(C)]
struct Fighter {
    member: usize,
    cluster: usize,
    location: Vec3,
}

proptest! {
    #![proptest_config(scenes(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn clusters_of_fighters(seed: u32, count in 0_usize..14, reach in 0_u8..6, more in 0_u8..6) {
        type Find = unsafe extern "win64" fn(*const ScrapArray, *const u8, f32, *mut ScrapArray, f32) -> u32;
        /// The values of `fCombatClusterDistanceMult...` for two in the same cluster before, in different ones, one in a
        /// cluster, and none.
        const FACTORS: [usize; 4] = [0x1_4371_d1e0, 0x1_4371_d1f8, 0x1_4371_d210, 0x1_4371_d228];
        const NONE: u32 = u32::MAX;

        let game = game();
        let mut scene = Scene::new(seed);
        let fighters: Vec<_> = (0..count)
            .map(|member| Fighter { member, cluster: scene.random.below(3) as usize, location: scene.point() })
            .collect();
        // SAFETY: numbers in the image.
        let [same, different, one, none] = FACTORS.map(|address| unsafe { *game.global::<f32>(address) });
        let distance = |a: &Fighter, b: &Fighter| {
            let factor = match (a.cluster, b.cluster) {
                (0, 0) => none,
                (0, _) | (_, 0) => one,
                (a, b) if a == b => same,
                _ => different,
            };
            (a.location - b.location).length_squared() * factor * factor
        };
        let reach = (f32::from(reach) * 32.0).powi(2);
        let farthest = reach + (f32::from(more) * 32.0).powi(2);

        let items = fighters.as_ptr().cast();
        let array = ScrapArray { heap: 0, items, capacity: count, count: count as u32 };
        let mut places = ScrapArray { heap: 0, items: ptr::null(), capacity: 0, count: 0 };
        // SAFETY: `FindClusters` for fighters. The second argument is a function without any data.
        let theirs = unsafe { game.function::<Find>(0x1_4103_4b00)(&array, &0, reach, &mut places, farthest) };
        // SAFETY: the game has made a list with a number for each fighter.
        let places: Vec<_> = (0..count).map(|place| unsafe { *places.items.cast::<u32>().add(place) }).collect();

        let ours = clusters(&fighters, distance, reach, farthest);
        let numbers: Vec<_> = ours.places.iter().map(|place| match place {
            Place::In(cluster) => *cluster as u32,
            Place::Near(cluster) => (ours.count + cluster) as u32,
            Place::Alone => NONE,
        }).collect();
        prop_assert_eq!((ours.count as u32, numbers), (theirs, places));
    }
}

/// The game has three pairs also with its search, although it knows formulas for them. The search gives up after some steps
/// and then says that they do not overlap, which happens now and then when they do.
#[test]
#[ignore = "needs the game's executable"]
fn pairs_that_the_game_searches_as_well() {
    const SEARCHES: [(usize, usize, usize); 3] = [(0x1_4097_0da0, 2, 2), (0x1_4097_48a0, 2, 1), (0x1_4097_8260, 3, 1)];
    const SCENES: u32 = 20_000;

    let game = game();
    for (address, one, other) in SEARCHES {
        let (mut overlaps, mut given_up, mut touching) = (0, 0, 0);
        for seed in 0..SCENES {
            let mut scene = Scene::new(seed);
            let (one, other) = (Shape::from(scene.solid(one)), Shape::from(scene.solid(other)));
            let (original, other_original) = (Memory::new(&game, &one), Memory::new(&game, &other));
            // SAFETY: the signature of `CheckIntersection` for two solids.
            let theirs = unsafe { game.function::<Question<bool>>(address)(&original, &other_original) };
            let ours = one.overlaps(&other);
            touching += u32::from(theirs && !ours && one.distance(&other) >= 0.1);
            overlaps += u32::from(ours);
            given_up += u32::from(ours && !theirs);
        }
        assert!(overlaps > SCENES / 50 && given_up * 25 <= overlaps, "{address:#x}: {given_up} of {overlaps}");
        // A ball at the edge of the end of a cone belongs to it only by the formula or only by the search.
        assert!(touching * 200 <= overlaps, "{address:#x}: {touching} of {overlaps}");
    }
}
