//! Ropes, cables and power lines that hang between two points.
//!
//! A [`Rope`] is a tube around a curve. Its form says what it is made of, and each reference how it hangs: how thick it
//! is, how much it sags, and where its ends are. [`Rope::tube`] makes the triangles, and [`Rope::features`] says how to
//! draw them. The shader lets it swing in the wind: the colors of its corners say how far.

pub mod curve;

use std::f32::consts::{PI, TAU};

use f4_core::{
    maths::{Sphere, direction},
    settings::settings,
};
use f4_formats::nif::shape::VertexLayout;
use f4_forms::{effect::Spline, placed::Wire};
use f4_render::Features;
use glam::{Mat3, Vec2, Vec3, Vec4};
use half::f16;

use self::curve::Curve;

settings! {
    /// How ropes hang.
    pub struct RopeSettings {
        /// How far the middle hangs down, as a part of the length, for a slack of 1.
        sag: f32 = Ini("fBendableSplineSagPct:General", 1.4),
        /// The length of a piece as a part of the whole, if the rope does not say it itself.
        piece_length: f32 = Ini("fBendableSplineSegmentLengthPct:General", 0.04),
    }
}

/// A rope between two points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rope {
    /// Its ends, in the space of the node that it belongs to. That node has to be in the middle between them, as how far
    /// the wind moves each part is measured from there.
    pub ends: [Vec3; 2],
    /// Its thickness from side to side.
    pub thickness: f32,
    /// The length of its first piece. 0 leaves that to the settings.
    pub piece_length: f32,
    /// How much longer each piece is than the one before.
    pub piece_growth: f32,
    /// How much it sags.
    pub slack: f32,
    /// How fast it swings in the wind.
    pub swing_rate: f32,
    /// How far it swings in the wind. 0 keeps it still.
    pub swing: f32,
    /// Whether its other end is loose. That one then swings the farthest, and otherwise its middle does.
    pub is_loose: bool,
    /// How often its picture is repeated along it.
    pub tiles: f32,
    /// Its color. Ropes that swing and have a texture are white instead.
    pub color: [f32; 3],
    /// How many sides the tube has.
    pub sides: u16,
    /// Whether the whole rope shows the picture [`tiles`](Self::tiles) times. Otherwise each piece does.
    pub stretches_picture: bool,
}

/// The triangles of a rope.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tube {
    /// Rings around the rope. Each has one corner more than it has sides, as the last one is where the first one is.
    pub corners: Vec<Corner>,
    /// The three corners of each triangle.
    pub triangles: Vec<[u16; 3]>,
    /// The sphere around it.
    pub bound: Sphere,
}

/// A corner of the triangles of a rope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    /// Where it is.
    pub position: Vec3,
    /// Its place in the texture: along the rope, and around it.
    pub texture: Vec2,
    /// Away from the rope.
    pub normal: Vec3,
    /// Along the rope.
    pub along: Vec3,
    /// Around the rope.
    pub around: Vec3,
    /// Its color. For a rope that swings, the last number says how far this corner does.
    pub color: Vec4,
}

impl Default for Rope {
    /// A thin gray rope without a length.
    fn default() -> Self {
        Self {
            ends: [Vec3::ZERO; 2],
            thickness: 10.0,
            piece_length: 0.0,
            piece_growth: 1.0,
            slack: 0.0,
            swing_rate: 0.0,
            swing: 0.0,
            is_loose: false,
            tiles: 1.0,
            color: [0.1; 3],
            sides: 4,
            stretches_picture: true,
        }
    }
}

impl Rope {
    /// Bit in [`Spline::flags`]: [`Spline::tiles`] is for a unit of length, and not for the whole rope.
    pub const TILES_PER_LENGTH: u16 = 1 << 0;

    /// The rope of a reference, around the place of that. Without a `wire`, it has no length.
    pub fn new(form: &Spline, wire: Option<&Wire>, settings: &RopeSettings) -> Self {
        let mut rope = Self {
            swing_rate: form.flexibility,
            swing: form.wind_sensibility,
            color: form.color,
            sides: form.slices,
            ..Self::default()
        };
        let half = wire.map_or(Vec3::ZERO, |wire| wire.half_extents);
        rope.ends = [-half, half];
        if let Some(wire) = wire {
            rope.thickness = wire.thickness;
            rope.slack = wire.slack;
            rope.is_loose = wire.is_loose;
        }
        let has_tiles_per_length = form.flags & Self::TILES_PER_LENGTH != 0;
        rope.tiles = if has_tiles_per_length { rope.measured_length(settings) * form.tiles } else { form.tiles };
        rope
    }

    /// The length by which the game repeats pictures. It is that of a parabola, in small steps, and about twice as long
    /// as the rope.
    fn measured_length(&self, settings: &RopeSettings) -> f32 {
        const STEP: f32 = 0.1;
        let [_, half] = self.ends;
        let straight = half.length() * 2.0;
        if straight <= 0.0 {
            return 0.0;
        }
        let steepness = settings.sag * straight * self.slack / (straight * straight);
        let height = |way: f32| steepness * way * way;
        let (mut way, mut length) = (0.0, 0.0);
        while way <= straight {
            let next = way + STEP;
            if next == way {
                // So far away that a step does not count any more. The original would go on forever.
                break;
            }
            let rise = height(next) - height(way);
            length += (rise * rise + STEP * STEP).sqrt();
            way = next;
        }
        length * 2.0
    }

    /// Its lowest point, if its ends are equally high. One that hangs straight down does not sag.
    pub fn middle(&self, settings: &RopeSettings) -> Vec3 {
        let [start, end] = self.ends;
        let middle = (start + end) * 0.5;
        let sag = (end - start).length() * settings.sag * self.slack;
        if start.truncate() == end.truncate() { middle } else { middle - Vec3::Z * sag }
    }

    /// The curve in which it hangs.
    pub fn curve(&self, settings: &RopeSettings) -> Curve {
        const SAMPLES: u16 = 48;
        let [start, end] = self.ends;
        Curve::new(vec![start, self.middle(settings), end], SAMPLES)
    }

    /// Whether the wind moves it.
    pub fn swings(&self) -> bool {
        self.swing > 0.0
    }

    /// How to draw it. The game draws [`swing_rate`](Self::swing_rate) as the wave of grass.
    pub fn features(&self) -> Features {
        let always = Features::VERTEX_COLORS | Features::CAST_SHADOWS;
        if self.swings() { always | Features::WIND | Features::PIPBOY_SCREEN } else { always }
    }

    /// Its triangles. There are none if its ends are at the same place.
    pub fn tube(&self, settings: &RopeSettings, has_texture: bool) -> Tube {
        self.tube_along(&self.curve(settings), settings, has_texture)
    }

    /// Its triangles around any curve, such as the way of a grenade.
    pub fn tube_along(&self, curve: &Curve, settings: &RopeSettings, has_texture: bool) -> Tube {
        let [start, end] = self.ends;
        if start == end || self.sides == 0 || self.most_rings() < 3 {
            return Tube::default();
        }
        let pieces = self.pieces(curve.length(), settings);
        let mut tube = Bare::default();
        let mut from = start;
        for to in self.stations(curve, pieces) {
            tube.add_piece(from, to, self.sides, self.thickness * 0.5);
            from = to;
        }
        let swings = self.swings_of(&tube.positions, curve);
        tube.finish(self, &swings, pieces.count, has_texture)
    }

    /// How many pieces it has about, and how long the first one is.
    fn pieces(&self, length: f32, settings: &RopeSettings) -> Pieces {
        const FEWEST: u16 = 8;
        let first = if self.piece_length > 0.0 { self.piece_length } else { settings.piece_length * length };
        let count = length / first;
        let count = if self.piece_growth > 1.0 {
            ((count + 1.0) * self.piece_growth - count).ln() / self.piece_growth.ln()
        } else {
            count
        };
        // Only the lowest bits are kept, as in the original, which a length of more than 65,535 pieces shows.
        match count as i64 as u16 {
            count if count < FEWEST => Pieces { count: FEWEST, first: length / f32::from(FEWEST) },
            count => Pieces { count, first },
        }
    }

    /// How many rings fit into one mesh.
    fn most_rings(&self) -> usize {
        usize::from(u16::MAX) / (usize::from(self.sides) + 1)
    }

    /// Where its pieces end, one after the other.
    fn stations(&self, curve: &Curve, pieces: Pieces) -> Vec<Vec3> {
        /// A last piece that is not longer than this is left out.
        const SHORTEST: f32 = 0.001;
        let [_, end] = self.ends;
        let length = curve.length();
        // The beginning is a ring as well. In the original, the numbers of corners start again if there are too many.
        let most = self.most_rings() - 1;
        let (mut way, mut step) = (pieces.first, pieces.first);
        let mut stations = Vec::new();
        while way + SHORTEST < length && stations.len() + 1 < most {
            stations.push(curve.at_distance(way));
            way += step;
            step *= self.piece_growth;
        }
        stations.push(end);
        stations
    }

    /// How far the wind moves each corner, as a part of what moves the most.
    fn swings_of(&self, corners: &[Vec3], curve: &Curve) -> Vec<f32> {
        let [start, end] = self.ends;
        let whole = end - start;
        let scale = whole.length_squared().recip();
        let swing = |&corner: &Vec3| {
            let along = ((corner - start).dot(whole) * scale).clamp(0.0, 1.0);
            // How far the rope is from the straight line between its ends, or how far along it this is.
            if self.is_loose { along } else { curve.at(along).cross(whole).length() / whole.length() }
        };
        corners.iter().map(swing).collect()
    }
}

/// How a rope is cut into pieces.
#[derive(Clone, Copy, Debug)]
struct Pieces {
    count: u16,
    first: f32,
}

/// The shape of a rope without its look.
#[derive(Debug, Default)]
struct Bare {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    triangles: Vec<[u16; 3]>,
}

impl Bare {
    /// Adds a piece: the ring at its end, and for the first piece also the one at its beginning.
    fn add_piece(&mut self, from: Vec3, to: Vec3, sides: u16, radius: f32) {
        let ring_size = sides + 1;
        let (middle, turn) = ((from + to) * 0.5, backwards(to - from));
        let half = (to - from).length() * 0.5;
        let mut add_ring = |height: f32, around: Vec3| {
            let corner = |side: u16| {
                let angle = f32::from(side % sides) * (TAU / f32::from(sides));
                turn * Vec3::new(angle.sin() * radius, angle.cos() * radius, height) + middle
            };
            for corner in (0..ring_size).map(corner) {
                self.positions.push(corner);
                self.normals.push(direction(corner - around));
            }
        };
        if self.triangles.is_empty() {
            add_ring(half, from);
        }
        add_ring(-half, to);
        let here = self.positions.len() as u16 - ring_size;
        for side in 0..sides {
            let (corner, before) = (here + side, here - ring_size + side);
            self.triangles.extend([[corner, before, corner + 1], [before + 1, corner + 1, before]]);
        }
    }

    fn finish(self, rope: &Rope, swings: &[f32], pieces: u16, has_texture: bool) -> Tube {
        let Self { positions, normals, triangles } = self;
        let ring_size = usize::from(rope.sides) + 1;
        let (most, least) = range(swings);
        let strength = rope.slack * rope.swing / rope.thickness;
        let corner = |index: usize| {
            let (ring, side) = (index / ring_size, index % ring_size);
            let [before, after] = if ring == 0 { [index, index + ring_size] } else { [index - ring_size, index] };
            let way = positions[after] - positions[before];
            let along = if rope.stretches_picture { ring as f32 / f32::from(pieces) } else { ring as f32 };
            let color = match rope.swings() {
                true if has_texture => Vec3::ONE,
                _ => Vec3::from(rope.color),
            };
            // A straight rope has nothing that could swing. The original divides 0 by 0 there.
            let swing = if most > least { (swings[index] - least) * strength / (most - least) } else { 0.0 };
            Corner {
                position: positions[index],
                texture: Vec2::new(along, side as f32 / f32::from(rope.sides)),
                normal: normals[index],
                along: direction(way),
                around: direction(normals[index].cross(way)),
                color: color.extend(if rope.swings() { swing } else { 1.0 }),
            }
        };
        let corners = (0..positions.len()).map(corner).collect();
        Tube { corners, triangles, bound: Sphere::around(&positions) }
    }
}

/// The turn after which the z axis points against a direction. What is vertical stays as it is.
fn backwards(way: Vec3) -> Mat3 {
    const SAME: f32 = 1e-4;
    let way = direction(way);
    let is_same = |axis: Vec3| (axis - way).abs().max_element() < SAME;
    if way == Vec3::ZERO || is_same(Vec3::Z) || is_same(-Vec3::Z) {
        return Mat3::IDENTITY;
    }
    let axis = Vec3::Z.cross(way);
    let sine = axis.length().min(1.0).asin();
    let angle = if way.z <= 0.0 { sine } else { PI - sine };
    Mat3::from_axis_angle(direction(axis), -angle)
}

/// The highest and the lowest number, as the original finds them: one that is a new highest is not looked at as the
/// lowest.
fn range(numbers: &[f32]) -> (f32, f32) {
    numbers.iter().fold(
        (f32::MIN, f32::MAX),
        |(most, least), &number| {
            if number > most { (number, least) } else { (most, least.min(number)) }
        },
    )
}

impl Tube {
    /// What a corner in [`vertices`](Self::vertices) consists of: its position with a part of the direction along the
    /// rope, its place in the texture, its normal and the direction around the rope with the rest of that, and its color.
    pub const LAYOUT: VertexLayout = VertexLayout { bits: 0x43_b000_0765_0408 };

    /// Its corners for the graphics card.
    pub fn vertices(&self) -> Vec<u8> {
        self.corners.iter().flat_map(Corner::bytes).collect()
    }
}

impl Corner {
    fn bytes(&self) -> impl Iterator<Item = u8> {
        let Self { position, texture, normal, along, around, color } = self;
        let texture = texture.to_array().map(|number| f16::from_f32(number).to_le_bytes());
        let directions = [normal.extend(along.y), around.extend(along.z)];
        let directions = directions.map(|direction| direction.to_array().map(|part| packed((part + 1.0) * 0.5)));
        let position = position.extend(along.x).to_array().map(f32::to_le_bytes);
        (position.into_iter().flatten())
            .chain(texture.into_iter().flatten())
            .chain(directions.into_iter().flatten())
            .chain(color.to_array().map(packed))
    }
}

/// A number from 0 to 1 as a byte.
fn packed(number: f32) -> u8 {
    (number * 255.0) as u8
}
