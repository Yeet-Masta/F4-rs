//! `f4_ai::combat::shapes` against the game.

use std::collections::BTreeMap;

use f4_ai::combat::shapes::{AlignedBox, Capsule, Cone, HalfSpace, OrientedBox, Segment, Shape, Solid, Sweep};
use f4_core::maths::{AngleOrder, Sphere, direction, rotation};
use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    numbers::same,
};
use glam::Vec3;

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

#[test]
#[ignore = "explore"]
fn explore() {
    let game = game();
    prepare(&game);
    for row in KINDS {
        println!("{:?}", row.map(|address| unsafe { *game.global::<u8>(address) }));
    }
    let cases: u32 = std::env::var("CASES").map_or(50, |it| it.parse().unwrap());
    let mut wrong: BTreeMap<String, (u32, f32, String)> = BTreeMap::new();
    let mut worst_hits: BTreeMap<String, (u32, String)> = BTreeMap::new();
    for seed in 0..cases {
        let mut scene = Scene::new(seed);
        for one in 0..21 {
            for other in 0..21 {
                let a = scene.shape(one % 7, one / 7);
                let b = scene.shape(other % 7, other / 7);
                let (ma, mb) = (Memory::new(&game, &a), Memory::new(&game, &b));
                let name = format!("{}^{} {}^{}", KIND[one % 7], one / 7, KIND[other % 7], other / 7);
                let both = a.is_moving && b.is_moving;
                let (ours, theirs) = (a.distance(&b), ask::<f32>(&game, DISTANCE, &ma, &mb));
                if !same(ours, theirs) {
                    let entry = wrong.entry(name.clone()).or_default();
                    entry.0 += 1;
                    if !((ours - theirs).abs() < entry.1) {
                        entry.1 = (ours - theirs).abs();
                        entry.2 = format!("{ours} {theirs} moving {both} round {} {seed}", scene.is_round);
                    }
                }
                let (ours, theirs) = (a.overlaps(&b), ask::<bool>(&game, OVERLAPS, &ma, &mb));
                if ours != theirs {
                    let entry = worst_hits.entry(name).or_default();
                    entry.0 += 1;
                    entry.1 = format!("{ours} {theirs} moving {both} round {} {seed}", scene.is_round);
                }
            }
        }
    }
    println!("distances {} pairs", wrong.len());
    for (name, it) in &wrong {
        println!("  {name} {it:?}");
    }
    println!("hits {} pairs", worst_hits.len());
    for (name, it) in &worst_hits {
        println!("  {name} {it:?}");
    }
}
const KIND: [&str; 7] = ["Point", "Ball", "Capsule", "Cone", "AABB", "Box", "Half"];
