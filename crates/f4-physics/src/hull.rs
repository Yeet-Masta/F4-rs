//! Solid shapes that are made from points: the smallest ones without hollows around them.

use std::{
    array,
    collections::{HashMap, HashSet},
    ops::Sub,
};

use f4_core::maths::Plane;
use glam::{DVec3, Vec3};

use crate::{
    METER,
    shape::{Bounds, Shape},
};

/// The smallest shape without hollows around some points, if these do not all lie on one plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Polyhedron {
    corners: Vec<DVec3>,
    triangles: Vec<[usize; 3]>,
    sides: Vec<Side>,
}

/// A side of a [`Polyhedron`], with double precision.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Side {
    /// Points outward.
    normal: DVec3,
    /// How far it is from the origin, along the normal.
    distance: f64,
}

/// A triangle while a polyhedron grows.
#[derive(Clone, Copy, Debug)]
struct Face {
    corners: [usize; 3],
    /// Points outward. It is as long as twice the area.
    normal: [i128; 3],
}

/// A point with whole numbers for coordinates, by a [`Grid`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place([i64; 3]);

/// Gives points whole numbers for coordinates.
///
/// With these, whether a point is outside of a triangle has an exact answer. So points that lie on one plane, as most do
/// in the shapes of the game, cannot lead to a hull with holes.
#[derive(Clone, Copy, Debug)]
struct Grid {
    middle: DVec3,
    /// How many whole numbers there are in one unit, along each axis.
    steps: DVec3,
}

impl Polyhedron {
    /// The hull of some points, or nothing if they all lie on one plane. What is not a number is no point.
    ///
    /// A point that is closer to a side than about 1/16,000 of the whole size counts as lying on it.
    pub fn around(points: &[Vec3]) -> Option<Self> {
        let points: Vec<_> = points.iter().filter(|point| point.is_finite()).map(|point| point.as_dvec3()).collect();
        Self::of(&points)
    }

    fn of(points: &[DVec3]) -> Option<Self> {
        /// As in the original, whose sides are the same only if the points lie on the same planes.
        const STEPS: f64 = 8191.0;

        let grid = Grid::around(points, STEPS)?;
        let places: Vec<_> = points.iter().map(|&point| grid.place(point)).collect();
        // What was a corner at first may lie on an edge or a side in the end. Without such points, it starts again.
        let kept = corners(&wrap(&places)?, points.len());
        let places: Vec<_> = kept.iter().map(|&point| places[point]).collect();
        let corners: Vec<_> = kept.iter().map(|&point| points[point]).collect();
        let faces = wrap(&places)?;
        let triangles: Vec<_> = faces.iter().map(|face| face.corners).collect();
        // Directions come from the grid, where no triangle can look the wrong way.
        let normals: Vec<_> =
            faces.iter().map(|face| DVec3::from_array(face.normal.map(|part| part as f64)) * grid.steps).collect();
        let sides = sides(&triangles, &normals, &corners);
        Some(Self { corners, triangles, sides })
    }

    /// The same with its sides farther out by a distance, or as it is if that is negative. Its edges stay sharp.
    ///
    /// This is how the original makes room for the radius of a shape.
    #[must_use]
    pub fn grown(&self, distance: f32) -> Option<Self> {
        /// Many more than for points. Sides of thin things are near or far away, and if one of them was lost, corners
        /// would become long spikes.
        const STEPS: f64 = (1_u64 << 36) as f64;

        // Each side becomes a point that is the farther away the nearer the side is. The triangles of the hull of these
        // points stand for the corners where three sides meet.
        let middle = self.corners.iter().sum::<DVec3>() / self.corners.len() as f64;
        let moved = |side: &Side| side.distance + f64::from(distance.max(0.0)) - side.normal.dot(middle);
        let poles: Vec<_> = self.sides.iter().map(|side| side.normal / moved(side)).collect();
        let grid = Grid::around(&poles, STEPS)?;
        let places: Vec<_> = poles.iter().map(|&pole| grid.place(pole)).collect();
        let corner = |face: &Face| {
            let [a, b, c] = face.corners.map(|side| (self.sides[side].normal, moved(&self.sides[side])));
            let meet = b.0.cross(c.0) * a.1 + c.0.cross(a.0) * b.1 + a.0.cross(b.0) * c.1;
            middle + meet / a.0.dot(b.0.cross(c.0))
        };
        let corners: Vec<_> = wrap(&places)?.iter().map(corner).filter(|corner| corner.is_finite()).collect();
        Self::of(&corners)
    }

    /// Its corners.
    pub fn corners(&self) -> impl Iterator<Item = Vec3> {
        self.corners.iter().map(|corner| corner.as_vec3())
    }

    /// Its sides, whose normals point outward. Triangles whose directions differ by less than a quarter of a degree are
    /// one side.
    pub fn sides(&self) -> impl Iterator<Item = Plane> {
        self.sides.iter().map(|side| Plane { normal: side.normal.as_vec3(), distance: side.distance as f32 })
    }

    /// The corners of the triangles that its surface is made of, counterclockwise when seen from outside.
    pub(crate) fn triangles(&self) -> impl Iterator<Item = [DVec3; 3]> {
        self.triangles.iter().map(|triangle| triangle.map(|corner| self.corners[corner]))
    }

    /// The places of the corners of the same triangles among its [`corners`](Self::corners).
    pub(crate) fn corners_of_triangles(&self) -> impl Iterator<Item = [u32; 3]> {
        self.triangles.iter().map(|triangle| triangle.map(|corner| corner as u32))
    }

    /// The shape of everything that is within a radius of the hull.
    pub fn to_shape(&self, radius: f32) -> Shape {
        Shape::Convex { points: self.corners().collect(), sides: self.sides().collect(), corners: Vec::new(), radius }
    }
}

impl Shape {
    /// A block that fills a box and has edges with a radius. The game makes triggers, water and the like of these.
    ///
    /// The radius stays inside of the box only if the box is large enough: of a thin one, it may take a quarter.
    pub fn block_in(bounds: Bounds, radius: f32) -> Self {
        /// How thick a box is at least. Without that, it would have no sides.
        const THINNEST: f32 = f32::EPSILON * METER;

        let size = bounds.max - bounds.min;
        let room = radius.min(size.min_element().max(0.0) * 0.25);
        let thicker = Vec3::select(size.cmpeq(Vec3::ZERO), Vec3::splat(THINNEST), Vec3::ZERO);
        let Bounds { min, max } = bounds.grown(-room);
        let inner = Bounds { min: min - thicker, max: max.max(min) + thicker };
        let sides = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().flat_map(|axis| {
            [
                Plane { normal: axis, distance: inner.max.dot(axis) },
                Plane { normal: -axis, distance: -inner.min.dot(axis) },
            ]
        });
        Self::Convex { points: inner.corners().to_vec(), sides: sides.collect(), corners: Vec::new(), radius }
    }
}

impl Grid {
    /// Nothing if there are no points.
    fn around(points: &[DVec3], steps: f64) -> Option<Self> {
        /// Half the size of what has none, so that it still has a place.
        const SMALLEST: f64 = 1e-9;
        let (first, others) = points.split_first()?;
        let (min, max) = others.iter().fold((*first, *first), |(min, max), &point| (min.min(point), max.max(point)));
        let half_size = ((max - min) * 0.5).max(DVec3::splat(SMALLEST));
        Some(Self { middle: (min + max) * 0.5, steps: steps / half_size })
    }

    /// The nearest place to a point.
    fn place(&self, point: DVec3) -> Place {
        Place(((point - self.middle) * self.steps).round().to_array().map(|part| part as i64))
    }
}

impl Sub for Place {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(array::from_fn(|axis| self.0[axis] - other.0[axis]))
    }
}

impl Place {
    fn cross(self, other: Self) -> [i128; 3] {
        let [a, b] = [self, other].map(|place| place.0.map(i128::from));
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    }

    fn dot(self, other: [i128; 3]) -> i128 {
        self.0.into_iter().zip(other).map(|(a, b)| i128::from(a) * b).sum()
    }
}

impl Face {
    fn new(corners: [usize; 3], places: &[Place]) -> Self {
        let [a, b, c] = corners.map(|corner| places[corner]);
        Self { corners, normal: (b - a).cross(c - a) }
    }

    /// How far a point is in front of it, in a measure that only fits to the same face. Exactly 0 on its plane.
    fn height(&self, point: Place, places: &[Place]) -> i128 {
        (point - places[self.corners[0]]).dot(self.normal)
    }

    /// Where it looks, which is the same for all faces on one plane.
    fn direction(&self) -> [i128; 3] {
        let divisor = self.normal.into_iter().fold(0, common_divisor);
        self.normal.map(|part| part / divisor.max(1))
    }

    /// Its edges, each with the face on its left.
    fn edges(&self) -> [(usize, usize); 3] {
        let [a, b, c] = self.corners;
        [(a, b), (b, c), (c, a)]
    }
}

/// The largest number that divides both.
fn common_divisor(one: i128, other: i128) -> i128 {
    let (mut one, mut other) = (one.abs(), other.abs());
    while other != 0 {
        (one, other) = (other, one % other);
    }
    one
}

/// The triangles around some places, which are at most 2^37 steps apart. Nothing if all lie on one plane.
///
/// Starts with four of them and then takes in one after the other: what a new one sees from outside makes way for
/// triangles from there to the rim of what it sees.
fn wrap(places: &[Place]) -> Option<Vec<Face>> {
    let mut faces = first_faces(places)?;
    let mut seen = HashSet::new();
    for (index, &place) in places.iter().enumerate() {
        seen.clear();
        seen.extend(faces.iter().filter(|face| face.height(place, places) > 0).flat_map(Face::edges));
        if seen.is_empty() {
            continue;
        }
        let rim =
            faces.iter().flat_map(Face::edges).filter(|&(a, b)| seen.contains(&(a, b)) && !seen.contains(&(b, a)));
        let new: Vec<_> = rim.map(|(a, b)| Face::new([a, b, index], places)).collect();
        faces.retain(|face| face.height(place, places) <= 0);
        faces.extend(new);
    }
    Some(faces)
}

/// The points where at least three sides meet, out of this many.
fn corners(faces: &[Face], count: usize) -> Vec<usize> {
    let mut sides = vec![Vec::new(); count];
    for face in faces {
        let way = face.direction();
        for corner in face.corners {
            if !sides[corner].contains(&way) {
                sides[corner].push(way);
            }
        }
    }
    (0..count).filter(|&point| sides[point].len() >= 3).collect()
}

/// The faces of four places that are far from each other.
fn first_faces(places: &[Place]) -> Option<Vec<Face>> {
    let farthest = |measure: &dyn Fn(Place) -> i128| {
        let (index, most) = places.iter().map(|&place| measure(place)).enumerate().max_by_key(|&(_, most)| most)?;
        (most > 0).then_some(index)
    };
    let start = *places.first()?;
    let second = farthest(&|place| (place - start).dot((place - start).0.map(i128::from)))?;
    let line = places[second] - start;
    let third = farthest(&|place| line.cross(place - start).map(i128::abs).into_iter().max().unwrap_or(0))?;
    let base = Face::new([0, second, third], places);
    let fourth = farthest(&|place| base.height(place, places).abs())?;
    // The base has to look away from the fourth.
    let [a, b, c] = if base.height(places[fourth], places) > 0 { [0, third, second] } else { base.corners };
    Some([[a, b, c], [b, a, fourth], [c, b, fourth], [a, c, fourth]].map(|corners| Face::new(corners, places)).to_vec())
}

/// Joins triangles that look almost the same way into sides. `normals` are not of unit length, but longer for larger
/// triangles.
fn sides(triangles: &[[usize; 3]], normals: &[DVec3], corners: &[DVec3]) -> Vec<Side> {
    /// The cosine of the angle between two triangles of one side.
    const ALMOST_ONE: f64 = 0.999_99;

    let edges = |index: usize| {
        let [a, b, c] = triangles[index];
        [(a, b), (b, c), (c, a)]
    };
    let owners: HashMap<_, _> = (0..triangles.len()).flat_map(|index| edges(index).map(|edge| (edge, index))).collect();
    let mut largest: Vec<_> = (0..triangles.len()).collect();
    largest.sort_by(|&one, &other| normals[other].length_squared().total_cmp(&normals[one].length_squared()));

    let mut is_taken = vec![false; triangles.len()];
    let mut sides = Vec::new();
    for first in largest {
        if is_taken[first] {
            continue;
        }
        let normal = normals[first].normalize();
        let mut next = vec![first];
        while let Some(index) = next.pop() {
            if is_taken[index] || normals[index].normalize().dot(normal) < ALMOST_ONE {
                continue;
            }
            is_taken[index] = true;
            next.extend(edges(index).iter().filter_map(|&(a, b)| owners.get(&(b, a))));
        }
        // No corner is outside of any side.
        let distance = corners.iter().map(|corner| normal.dot(*corner)).fold(f64::NEG_INFINITY, f64::max);
        sides.push(Side { normal, distance });
    }
    sides
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;

    use super::*;

    fn any_vector(random: &mut Random) -> Vec3 {
        Vec3::from_array(array::from_fn(|_| random.signed_unit()))
    }

    fn bounds(solid: &Polyhedron) -> Bounds {
        Bounds::around(solid.corners())
    }

    #[test]
    fn a_block_keeps_only_its_corners() {
        let block = Bounds { min: Vec3::new(1.0, 2.0, 3.0), max: Vec3::new(4.0, 6.0, 8.0) };
        // With points in it, on its sides and edges, some twice, and one that is none.
        let [low, high, middle] = [block.min, block.max, block.center()];
        let others = [middle, middle.with_x(high.x), low.with_y(middle.y), low, high, Vec3::NAN];
        let points: Vec<_> = others.into_iter().chain(block.corners()).collect();
        let solid = Polyhedron::around(&points).expect("it is solid");
        assert_eq!(solid.corners().count(), 8);
        assert_eq!((bounds(&solid), solid.triangles.len()), (block, 12));
        let mut sides: Vec<_> = solid.sides().map(|side| (side.normal.to_array(), side.distance)).collect();
        sides.sort_by(|one, other| one.1.total_cmp(&other.1));
        let side = |x: f32, y: f32, z: f32, distance: f32| ([x, y, z], distance);
        let expected = [
            side(0.0, 0.0, -1.0, -3.0),
            side(0.0, -1.0, 0.0, -2.0),
            side(-1.0, 0.0, 0.0, -1.0),
            side(1.0, 0.0, 0.0, 4.0),
            side(0.0, 1.0, 0.0, 6.0),
            side(0.0, 0.0, 1.0, 8.0),
        ];
        assert_eq!(sides, expected);
    }

    #[test]
    fn a_grown_block_has_sharp_edges() {
        let block = Bounds { min: Vec3::ZERO, max: Vec3::new(4.0, 2.0, 0.5) };
        let grown = Polyhedron::around(&block.corners()).and_then(|solid| solid.grown(0.25)).expect("it is solid");
        assert_eq!(grown.corners().count(), 8);
        let expected = block.grown(0.25);
        assert!(
            bounds(&grown).min.abs_diff_eq(expected.min, 1e-6) && bounds(&grown).max.abs_diff_eq(expected.max, 1e-6)
        );
        // The point of a pyramid with right angles moves out by the distance along each axis.
        let pyramid = Polyhedron::around(&[Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z]).expect("it is solid");
        let grown = pyramid.grown(0.5).expect("it is solid");
        assert!(grown.corners().any(|corner| corner.abs_diff_eq(Vec3::splat(-0.5), 1e-4)), "{grown:?}");
    }

    #[test]
    fn what_is_flat_is_not_solid() {
        let square = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(1.0, 1.0, 0.0), Vec3::new(0.3, 0.4, 0.0)];
        for count in 0..=square.len() {
            assert_eq!(Polyhedron::around(&square[..count]), None);
        }
        assert_eq!(Polyhedron::around(&[Vec3::ONE; 9]), None);
        assert_eq!(Polyhedron::around(&[Vec3::ZERO, Vec3::ONE, Vec3::ONE * 2.0, Vec3::ONE * 3.0]), None);
    }

    /// Thin ones among them become long spikes if a single side is lost.
    #[test]
    fn grown_solids_touch_their_sides_and_nothing_else() {
        let mut random = Random::new(4);
        for _ in 0..200 {
            let size = any_vector(&mut random).abs() * 300.0 + 0.5;
            let points: Vec<_> = (0..4 + random.below(60)).map(|_| any_vector(&mut random) * size).collect();
            let solid = Polyhedron::around(&points).expect("it is solid");
            let accuracy = f64::from(size.length()) * 2e-4;
            for side in &solid.sides {
                let farthest = points.iter().map(|point| side.normal.dot(point.as_dvec3()) - side.distance);
                assert!(farthest.fold(f64::NEG_INFINITY, f64::max).abs() < accuracy, "{side:?} misses {points:?}");
            }
            let grown = solid.grown(2.0).expect("it is solid");
            for corner in &grown.corners {
                let heights = solid.sides.iter().map(|side| side.normal.dot(*corner) - side.distance - 2.0);
                let heights: Vec<_> = heights.collect();
                assert!(heights.iter().all(|&height| height < accuracy), "{corner} is outside of {points:?}");
                assert!(heights.iter().filter(|height| height.abs() < accuracy).count() >= 3, "{corner} is inside");
            }
        }
    }

    #[test]
    fn blocks_keep_their_radius_inside() {
        let parts = |shape| match shape {
            Shape::Convex { points, sides, radius, .. } => (Bounds::around(points), sides, radius),
            other => panic!("{other:?} is no block"),
        };
        let bounds = Bounds { min: Vec3::new(-1.0, 0.0, 2.0), max: Vec3::new(3.0, 8.0, 10.0) };
        let (inner, sides, radius) = parts(Shape::block_in(bounds, 0.5));
        assert_eq!((inner, radius), (bounds.grown(-0.5), 0.5));
        assert!(sides.iter().all(|side| side.distance_to(inner.center()) < 0.0) && sides.len() == 6);
        // Only a quarter of the thinnest side is there for it.
        let thin = Bounds { max: Vec3::new(3.0, 0.4, 10.0), ..bounds };
        assert!(parts(Shape::block_in(thin, 0.5)).0.min.abs_diff_eq(Vec3::new(-0.9, 0.1, 2.1), 1e-6));
        // What is flat still has two sides.
        let flat = parts(Shape::block_in(Bounds { max: Vec3::new(3.0, 0.0, 10.0), ..bounds }, 0.5)).0;
        assert!(flat.max.y > flat.min.y && flat.max.y < 1e-4);
    }
}
