//! Shapes as triangles, for pictures that show what things collide with.

mod messages;

use std::{array, collections::HashSet, f32::consts::FRAC_PI_2};

use f4_core::{
    debug::{Color, Drawing},
    maths::Transform,
};
use glam::{Mat3, Quat, Vec3};

pub use self::messages::{BufferKind, BufferProblem, Importance, Message, MessageFilter, MessageSettings, Source};

use crate::{
    METER,
    hull::Polyhedron,
    shape::{Heights, Mesh, Part, Shape},
};

/// What a picture shows of the radius of shapes that are made from points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rounding {
    /// Nothing: the picture is smaller than the shape by the radius.
    None,
    /// Sides that are moved out by it. They meet in sharp edges where the shape knows its sides, which is how rays hit it.
    /// Elsewhere there is a narrow side along each edge.
    Sharp,
    /// Round edges, as other shapes feel them.
    #[default]
    Round,
}

/// Triangles that share their corners.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    /// The corners.
    pub points: Vec<Vec3>,
    /// The places of the corners of each triangle in [`points`](Self::points), counterclockwise when seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

/// From places around a piece of cloth, in units of the game, to those of Havok's pictures, in meters. `origin` is where
/// the piece is.
pub fn cloth_in_meters(origin: Vec3) -> Transform {
    Transform { translation: origin / METER, scale: METER.recip(), ..Transform::default() }
}

impl Shape {
    /// Its surface in its own space. What has no size in some direction is seen from both sides.
    pub fn surface(&self, rounding: Rounding) -> Surface {
        /// How many directions a round shape is drawn with along each side of the square of all directions.
        const STEPS: u8 = 16;
        match self {
            &Self::Sphere { center, radius } => Surface::of_ball(center, radius, STEPS),
            &Self::Capsule { ends, radius } => Surface::of_capsule(ends, radius, 1, STEPS.into()),
            Self::Convex { points, sides, radius } if rounding == Rounding::Sharp && !sides.is_empty() => {
                let solid = Polyhedron::around(points).and_then(|solid| solid.grown(*radius));
                solid.map_or_else(|| Surface::around(points, *radius, rounding), |solid| Surface::of_solid(&solid))
            }
            Self::Convex { points, radius, .. } => Surface::around(points, *radius, rounding),
            Self::Mesh(Mesh { points, triangles, solids, .. }) => {
                let triangles = triangles.iter().map(|triangle| triangle.corners).collect();
                let mut surface = Surface { points: points.clone(), triangles };
                surface.add_parts(solids, rounding);
                surface
            }
            Self::Heights(heights) => Surface::of_ground(heights),
            Self::Compound(parts) => {
                let mut surface = Surface::default();
                surface.add_parts(parts, rounding);
                surface
            }
        }
    }
}

impl Surface {
    /// A ball. The directions of its corners are spread evenly, with `steps` along each side of a square that is folded
    /// around it.
    pub fn of_ball(center: Vec3, radius: f32, steps: u8) -> Self {
        let points: Vec<_> = directions(steps).map(|direction| center + direction * radius).collect();
        Polyhedron::around(&points).map_or_else(Self::default, |solid| Self::of_solid(&solid))
    }

    /// Everything within a radius of a line, with this many pieces along it and around it.
    pub fn of_capsule(ends: [Vec3; 2], radius: f32, pieces_along: u16, pieces_around: u16) -> Self {
        /// How little a line can be off the z axis to be taken as lying on it.
        const ALMOST_ONE: f32 = 1.0 - 1e-5;

        let way = ends[1] - ends[0];
        let (length, middle) = (way.length(), (ends[0] + ends[1]) * 0.5);
        let axis = way.normalize_or_zero();
        let turn = if length > 0.0 && axis.z.abs() < ALMOST_ONE {
            let across = axis.cross(Vec3::Z).normalize();
            Mat3::from_cols(across.cross(axis), across, axis)
        } else {
            Mat3::IDENTITY
        };
        let place = |point: Vec3| middle + turn * point;
        let top = Vec3::Z * (length * 0.5);
        let (pieces_up, around) = (pieces_around / 2, u32::from(pieces_around));
        let direction = |height: f32, piece: u32| {
            let angle = piece as f32 * (4.0 * FRAC_PI_2 / around as f32);
            Quat::from_rotation_z(angle) * (Quat::from_rotation_y(-height) * Vec3::X)
        };
        let height = |piece: u16| f32::from(piece) * (FRAC_PI_2 / f32::from(pieces_up));

        // Rings of corners from the top to the bottom, between the two poles.
        let upper = (0..pieces_up).rev().map(|piece| (height(piece), top));
        let middle_rings =
            (1..pieces_along).rev().map(|piece| (0.0, top * (f32::from(piece) * 2.0 / f32::from(pieces_along) - 1.0)));
        let lower = (0..pieces_up).map(|piece| (-height(piece), -top));
        let rings: Vec<_> = upper.chain(middle_rings).chain(lower).collect();
        let ring = |&(height, center): &(f32, Vec3)| {
            (0..around).map(move |piece| place(center + direction(height, piece) * radius))
        };
        let pole = top + Vec3::Z * radius;
        let points: Vec<_> =
            [place(pole)].into_iter().chain(rings.iter().flat_map(ring)).chain([place(-pole)]).collect();

        let next = |piece: u32| (piece + 1) % around;
        let mut triangles: Vec<_> = (0..around).map(|piece| [0, 1 + piece, 1 + next(piece)]).collect();
        for ring in 1..rings.len() as u32 {
            let (above, below) = (1 + (ring - 1) * around, 1 + ring * around);
            triangles.extend((0..around).flat_map(|piece| {
                [
                    [above + piece, below + piece, below + next(piece)],
                    [above + next(piece), above + piece, below + next(piece)],
                ]
            }));
        }
        let (bottom, last) = (points.len() as u32 - 1, points.len() as u32 - 1 - around);
        triangles.extend((0..around).map(|piece| [last + next(piece), last + piece, bottom]));
        Self { points, triangles }
    }

    /// The smallest surface without hollows around some points, with a radius.
    pub fn around(points: &[Vec3], radius: f32, rounding: Rounding) -> Self {
        /// As in the original, along each side of the square of all directions.
        const STEPS: u8 = 7;
        let solid = match rounding {
            Rounding::Sharp if radius > 0.0 => thickened(points, radius),
            Rounding::Round if radius > 0.0 => {
                let around = |&point: &Vec3| directions(STEPS).map(move |direction| point + direction * radius);
                Polyhedron::around(&points.iter().flat_map(around).collect::<Vec<_>>())
            }
            Rounding::None | Rounding::Sharp | Rounding::Round => Polyhedron::around(points),
        };
        solid.map_or_else(|| Self::of_flat(points), |solid| Self::of_solid(&solid))
    }

    fn of_solid(solid: &Polyhedron) -> Self {
        Self { points: solid.corners().collect(), triangles: solid.corners_of_triangles().collect() }
    }

    /// The outline of points that all lie on one plane, from both sides. Nothing if they lie on one line.
    fn of_flat(points: &[Vec3]) -> Self {
        let Extent::Flat { normal } = Extent::of(points) else { return Self::default() };
        let outline = outline(points, normal);
        let corners = 1..outline.len().saturating_sub(1) as u32;
        let triangles = corners.flat_map(|corner| [[0, corner, corner + 1], [0, corner + 1, corner]]).collect();
        Self { points: outline, triangles }
    }

    /// The same triangles as [`Heights::triangles`], which share their corners.
    fn of_ground(Heights { width, spacing, heights, .. }: &Heights) -> Self {
        let width = *width;
        if width < 2 {
            return Self::default();
        }
        let rows = heights.len() as u32 / width;
        let point = |(number, &height): (usize, &f32)| {
            let (row, column) = (number as u32 / width, number as u32 % width);
            Vec3::new(column as f32 * spacing.x, row as f32 * spacing.y, height)
        };
        let squares = (1..rows).flat_map(|row| (1..width).map(move |column| row * width + column));
        let triangles = squares.flat_map(|north_east| {
            let (north_west, south_east) = (north_east - 1, north_east - width);
            let south_west = south_east - 1;
            [[north_west, south_west, north_east], [south_east, north_east, south_west]]
        });
        Self { points: heights.iter().enumerate().map(point).collect(), triangles: triangles.collect() }
    }

    fn add_parts(&mut self, parts: &[Part], rounding: Rounding) {
        for Part { shape, place, .. } in parts {
            let part = shape.surface(rounding);
            let first = self.points.len() as u32;
            self.points.extend(part.points.iter().map(|&point| place.point(point)));
            self.triangles.extend(part.triangles.iter().map(|triangle| triangle.map(|corner| first + corner)));
        }
    }

    /// Joins points that are at most this far from each other, and leaves out triangles that become lines.
    ///
    /// The points are in the order of their x coordinates then, and each stands for those near it that come after it.
    pub fn weld(&mut self, distance: f32) {
        let mut order: Vec<_> = (0..self.points.len()).collect();
        order.sort_by(|&one, &other| self.points[one].x.total_cmp(&self.points[other].x));
        let mut kept: Vec<Vec3> = Vec::new();
        let mut places: Vec<Option<u32>> = vec![None; self.points.len()];
        for (rank, &first) in order.iter().enumerate() {
            if places[first].is_some() {
                continue;
            }
            let (point, place) = (self.points[first], Some(kept.len() as u32));
            places[first] = place;
            kept.push(point);
            let is_beside = |&&other: &&usize| self.points[other].x - distance * 0.5 <= point.x + distance * 0.5;
            for &other in order[rank + 1..].iter().take_while(is_beside) {
                if places[other].is_none() && point.distance_squared(self.points[other]) <= distance * distance {
                    places[other] = place;
                }
            }
        }
        let triangles = self.triangles.iter().filter_map(|corners| {
            let [a, b, c] = corners.map(|corner| places.get(corner as usize).copied().flatten());
            Some([a?, b?, c?]).filter(|[a, b, c]| a != b && b != c && a != c)
        });
        self.triangles = triangles.collect();
        self.points = kept;
    }

    /// Adds the triangles to a drawing, at a place in the world.
    pub fn draw(&self, place: &Transform, color: Color, drawing: &mut Drawing) {
        let points: Vec<_> = self.points.iter().map(|&point| place.point(point)).collect();
        for corners in &self.triangles {
            // A mesh of a file can name corners that it does not have.
            if let [Some(a), Some(b), Some(c)] = corners.map(|corner| points.get(corner as usize).copied()) {
                drawing.triangle([a, b, c], color);
            }
        }
    }

    /// Adds the edges between the triangles to a drawing, each once.
    pub fn draw_edges(&self, place: &Transform, color: Color, drawing: &mut Drawing) {
        let points: Vec<_> = self.points.iter().map(|&point| place.point(point)).collect();
        let mut drawn = HashSet::new();
        for (from, to) in self.triangles.iter().flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]) {
            if let [Some(&start), Some(&end)] = [from, to].map(|corner| points.get(corner as usize))
                && drawn.insert((from.min(to), from.max(to)))
            {
                drawing.line(start, end, color);
            }
        }
    }
}

/// Directions that are spread evenly, `steps` along each side of a square. Those at its edge are there twice or more.
fn directions(steps: u8) -> impl Iterator<Item = Vec3> {
    let step = 1.0 / f32::from(steps.max(2) - 1);
    (0..steps).flat_map(move |x| (0..steps).map(move |y| direction([x, y].map(|at| f32::from(at) * step))))
}

/// The direction that belongs to a place in a square from 0 to 1. The square is folded into an octahedron and blown up, so
/// that all parts of it stay equally large.
fn direction(place: [f32; 2]) -> Vec3 {
    let [x, y] = place.map(|at| at * 2.0 - 1.0);
    let sum = x.abs() + y.abs();
    let is_upper = sum <= 1.0;
    // How far it is from the pole of its half, from 0 to 1 at the equator, and how far around it, from 0 to 1 in each quarter.
    let (radius, part) = if is_upper { (sum, y.abs() / sum) } else { (2.0 - sum, (1.0 - x.abs()) / (2.0 - sum)) };
    let (sine, cosine) = if radius == 0.0 { (0.0, 1.0) } else { (part * FRAC_PI_2).sin_cos() };
    let level = radius * (2.0 - radius * radius).sqrt();
    let height = 1.0 - radius * radius;
    Vec3::new(level * cosine.copysign(x), level * sine.copysign(y), if is_upper { height } else { -height })
}

/// In how many directions some points have a size.
enum Extent {
    Nothing,
    Point,
    Line { way: Vec3 },
    Flat { normal: Vec3 },
}

impl Extent {
    /// For points that have no [`Polyhedron`] around them.
    fn of(points: &[Vec3]) -> Self {
        /// How much smaller than the largest size another one is taken as none.
        const SMALLEST: f32 = 1.0 / 8191.0;
        let Some(&first) = points.first() else { return Self::Nothing };
        let farthest = |distance: &dyn Fn(Vec3) -> Vec3| {
            let ways = points.iter().map(|&point| distance(point - first));
            ways.max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or_default()
        };
        let way = farthest(&|way| way);
        if way == Vec3::ZERO {
            return Self::Point;
        }
        let across = farthest(&|other| other.reject_from(way));
        if across.length() <= way.length() * SMALLEST {
            return Self::Line { way };
        }
        Self::Flat { normal: way.cross(across).normalize() }
    }
}

/// The hull of some points and of its sides moved out. What has no size in some direction gets one.
fn thickened(points: &[Vec3], distance: f32) -> Option<Polyhedron> {
    if let Some(solid) = Polyhedron::around(points) {
        let moved = solid.triangles().flat_map(|corners| {
            let [a, b, c] = corners.map(|corner| corner.as_vec3());
            let way = (b - a).cross(c - a).normalize_or_zero() * distance;
            corners.map(|corner| corner.as_vec3() + way)
        });
        return Polyhedron::around(&moved.chain(points.iter().copied()).collect::<Vec<_>>());
    }
    let &first = points.first()?;
    let both = |way: Vec3| [way, -way];
    let more: Vec<_> = match Extent::of(points) {
        Extent::Nothing => return None,
        Extent::Point => Vec3::AXES.into_iter().flat_map(both).map(|way| first + way * (distance * 0.5)).collect(),
        Extent::Line { way } => {
            let (one, other) = way.normalize().any_orthonormal_pair();
            let sides: [Vec3; 4] = array::from_fn(|side| [one, -one, other, -other][side] * (distance * 0.5));
            points.iter().flat_map(|&point| sides.map(|side| point + side)).collect()
        }
        Extent::Flat { normal } => {
            points.iter().flat_map(|&point| both(normal * distance).map(|way| point + way)).collect()
        }
    };
    Polyhedron::around(&more)
}

/// The corners of the smallest outline without hollows around points on a plane, counterclockwise around its normal.
fn outline(points: &[Vec3], normal: Vec3) -> Vec<Vec3> {
    let (right, _) = normal.any_orthonormal_pair();
    let up = normal.cross(right);
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.dot(right).total_cmp(&b.dot(right)).then(a.dot(up).total_cmp(&b.dot(up))));
    sorted.dedup();
    // The lower half from left to right, and then the upper one back. Each ends where the other begins.
    let half = |points: &mut dyn Iterator<Item = Vec3>| {
        let mut corners: Vec<Vec3> = Vec::new();
        for point in points {
            while let [.., before, last] = corners[..]
                && (last - before).cross(point - last).dot(normal) <= 0.0
            {
                corners.pop();
            }
            corners.push(point);
        }
        corners.pop();
        corners
    };
    let mut corners = half(&mut sorted.iter().copied());
    corners.extend(half(&mut sorted.iter().rev().copied()));
    corners
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Six times the volume inside of a surface, which is only right if all triangles look outward.
    fn volume(surface: &Surface) -> f32 {
        let corner = |place: u32| surface.points[place as usize];
        surface.triangles.iter().map(|&[a, b, c]| corner(a).cross(corner(b)).dot(corner(c))).sum::<f32>() / 6.0
    }

    #[test]
    fn surfaces_are_closed_and_look_outward() {
        let block = Shape::block(Vec3::new(1.0, 2.0, 3.0));
        assert!((volume(&block.surface(Rounding::Round)) - 48.0).abs() < 1e-3);
        let ends = [Vec3::new(0.0, 0.0, -2.0), Vec3::new(0.0, 0.0, 2.0)];
        // Pictures are a little smaller than the round shapes that they show.
        let capsule = volume(&Surface::of_capsule(ends, 1.0, 1, 32));
        let exact = std::f32::consts::PI * (4.0 + 4.0 / 3.0);
        assert!(capsule < exact && capsule > exact * 0.97, "{capsule} of {exact}");
        let ball = volume(&Surface::of_ball(Vec3::ONE, 1.0, 16));
        assert!(ball < 4.19 && ball > 4.0, "{ball}");
    }

    #[test]
    fn what_is_flat_is_seen_from_both_sides() {
        let square = [Vec3::ZERO, Vec3::X, Vec3::ONE.with_z(0.0), Vec3::Y, Vec3::new(0.5, 0.5, 0.0)];
        let surface = Surface::around(&square, 0.0, Rounding::Round);
        assert_eq!((surface.points.len(), surface.triangles.len()), (4, 4));
        assert!(volume(&surface).abs() < 1e-6);
        assert!((volume(&Surface::around(&square, 0.5, Rounding::Sharp)) - 1.0).abs() < 1e-5);
        assert_eq!(Surface::around(&square[..2], 0.0, Rounding::Round), Surface::default());
        assert_eq!(Surface::around(&[], 1.0, Rounding::Sharp), Surface::default());
    }

    #[test]
    fn ground_is_cut_into_triangles_that_look_up() {
        let ground = |heights| Heights { width: 3, spacing: glam::Vec2::new(2.0, 1.0), heights, materials: Vec::new() };
        let steep = ground((0..6).map(|point| (point * point) as f32).collect());
        let surface = Surface::of_ground(&steep);
        let corners = surface.triangles.iter().map(|corners| corners.map(|place| surface.points[place as usize]));
        let solid: Vec<_> = (0..steep.squares()).flat_map(|square| steep.triangles(square)).collect();
        assert_eq!(corners.collect::<Vec<_>>(), solid, "what is drawn is what things collide with");

        let surface = Shape::Heights(ground(vec![0.0; 6])).surface(Rounding::Round);
        assert_eq!(surface.triangles.len(), 4);
        let corner = |place: u32| surface.points[place as usize];
        let areas = surface.triangles.iter().map(|&[a, b, c]| (corner(b) - corner(a)).cross(corner(c) - corner(a)));
        assert_eq!(areas.collect::<Vec<_>>(), [Vec3::Z * 2.0; 4]);
    }

    #[test]
    fn near_points_become_one() {
        let points = vec![Vec3::X, Vec3::ZERO, Vec3::Y, Vec3::X * 1.05];
        let mut surface = Surface { points, triangles: vec![[0, 1, 2], [0, 3, 2], [1, 3, 2]] };
        surface.weld(0.1);
        assert_eq!(surface.points, [Vec3::ZERO, Vec3::Y, Vec3::X]);
        assert_eq!(surface.triangles, [[2, 0, 1], [0, 2, 1]]);
    }
}
