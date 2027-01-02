//! What bodies are made of.

use std::sync::Arc;

use f4_core::maths::{Plane, Transform};
use glam::{Vec2, Vec3};

use crate::body::Filter;

/// The form of a body, without its place.
///
/// Large shapes are shared: an engine can keep what it computes for one, and find it again by the [`Arc`].
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A ball.
    Sphere {
        /// Its middle.
        center: Vec3,
        /// How far it reaches.
        radius: f32,
    },
    /// Everything that is near a line.
    Capsule {
        /// The ends of the line.
        ends: [Vec3; 2],
        /// How far from the line it reaches.
        radius: f32,
    },
    /// The smallest shape without hollows around some points.
    Convex {
        /// The points.
        points: Vec<Vec3>,
        /// Its sides, whose normals point outward. Rays need them: without any, they hit what is within the radius
        /// of the points, and with them the sides moved out by it, which are sharp at the edges.
        sides: Vec<Plane>,
        /// The corners of each side, in the same order. Without them, contacts find them from the points, which takes
        /// longer and mostly has the same result.
        corners: Vec<Corners>,
        /// How far it reaches beyond the points.
        radius: f32,
    },
    /// Triangles. Only things that do not fall have them.
    Mesh(Mesh),
    /// Ground.
    Heights(Heights),
    /// Several shapes that move as one.
    Compound(Vec<Part>),
}

/// The corners of a side of a [`Shape::Convex`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Corners {
    /// Their places among the points, counterclockwise if one looks at the side from outside.
    pub corners: Vec<u16>,
    /// Half of the smallest angle to what is beside it, in steps of half a turn divided by 510. If something is turned by
    /// less, it still lies on this side. 0 if that is not known.
    pub spread: u8,
}

/// The triangles of a [`Shape::Mesh`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// The corners.
    pub points: Vec<Vec3>,
    /// The triangles, in the order of the file.
    pub triangles: Vec<Triangle>,
    /// Shapes without hollows among them, such as a pole in a building.
    pub solids: Vec<Part>,
    /// How far from the triangles other shapes stop. Rays go on to the triangles themselves.
    pub radius: f32,
    /// How the triangles lie beside each other, if somebody knows. Without it, contacts find out from the corners which of
    /// them are one piece, and no triangle lies inside of a surface: what slides over a floor then feels the edges.
    pub seams: Option<Seams>,
}

/// How each triangle of a [`Mesh`] lies beside others, in the order of its triangles. Those for which something is missing
/// have nothing special.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seams {
    /// Whether it is one piece with the next one, as both are on one plane.
    pub joined: Vec<bool>,
    /// Whether it lies inside of a surface, so that its edges do not count for what has a care for that.
    pub interior: Vec<bool>,
}

/// A triangle of a [`Mesh`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triangle {
    /// The places of its corners in [`Mesh::points`].
    pub corners: [u32; 3],
    /// The place of its material in the body's list.
    pub material: u16,
}

/// Ground that has one height at each place, on a grid of squares. Its south-west corner is at the origin.
///
/// Each square has two triangles, which meet between its south-west and its north-east corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heights {
    /// How many points there are from west to east.
    pub width: u32,
    /// How far two neighbors are apart.
    pub spacing: Vec2,
    /// The heights, from west to east and then from south to north.
    pub heights: Vec<f32>,
    /// The places of the squares' materials in the body's list, in the same order. Squares without one have the first.
    pub materials: Vec<u16>,
}

/// One of the shapes of a [`Shape::Compound`], or of the solid ones of a [`Mesh`].
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The shape.
    pub shape: Arc<Shape>,
    /// Where it is in the whole.
    pub place: Transform,
    /// The place of its material in the body's list. Triangles have their own.
    pub material: u16,
}

/// What the surface of a body is like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Material {
    /// The number that files have for the material, a hash of its name.
    ///
    /// It decides about sounds, dust and bullet holes, which is not a matter of physics.
    pub surface: u32,
    /// How much it holds on to what slides over it.
    pub friction: f32,
    /// How much of its speed something keeps that hits it, from 0 to 1.
    pub bounce: f32,
    /// What triangles and parts of this material collide with, if the body is in the layer
    /// [`CHARACTER`](crate::Layers::CHARACTER). In all other layers, only the body's own filter counts.
    pub filter: Option<Filter>,
}

impl Heights {
    /// How many squares there are from west to east, and from south to north.
    fn size(&self) -> [u32; 2] {
        let rows = u32::try_from(self.heights.len()).unwrap_or(u32::MAX).checked_div(self.width).unwrap_or(0);
        [self.width, rows].map(|points| points.saturating_sub(1))
    }

    /// How many squares there are.
    pub(crate) fn squares(&self) -> u32 {
        let [columns, rows] = self.size();
        columns * rows
    }

    /// The corners of a square: south-west, south-east, north-west and north-east.
    pub(crate) fn square(&self, square: u32) -> [Vec3; 4] {
        // There is no square if this is 0.
        let columns = self.size()[0].max(1);
        let (row, column) = (square / columns, square % columns);
        [[0, 0], [1, 0], [0, 1], [1, 1]].map(|[east, north]| {
            let (row, column) = (row + north, column + east);
            let place = Vec2::new(column as f32, row as f32) * self.spacing;
            place.extend(self.heights[(row * self.width + column) as usize])
        })
    }

    /// The triangles of a square: the north-western one, and then the south-eastern one.
    pub(crate) fn triangles(&self, square: u32) -> [[Vec3; 3]; 2] {
        let [south_west, south_east, north_west, north_east] = self.square(square);
        [[north_west, south_west, north_east], [south_east, north_east, south_west]]
    }

    /// The place of a square's material in the body's list.
    pub(crate) fn material(&self, square: u32) -> u16 {
        self.materials.get(square as usize).copied().unwrap_or(0)
    }
}

impl Shape {
    /// How much of the radius of a capsule is round, unless it is one of the solids of a [`Mesh`].
    ///
    /// Havok puts a thin block around the line of each, and takes the thickness of that away from the radius. Together
    /// they are as thick as the capsule should be, and that is what touches others. Rays and weights forget the block, and
    /// files only have the radius that is left. Those of a mesh are not made like this: everything meets all of them.
    pub const ROUND_PART_OF_CAPSULE: f32 = 0.99;

    /// A block around the origin, with these distances from there to its sides.
    pub fn block(half_size: Vec3) -> Self {
        let corner = |index: u8| {
            let sign = |axis: u8| if index >> axis & 1 == 0 { -1.0 } else { 1.0 };
            half_size * Vec3::new(sign(0), sign(1), sign(2))
        };
        let side = |normal: Vec3| Plane { normal, distance: half_size.dot(normal.abs()) };
        let sides = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z].map(side);
        Self::Convex { points: (0..8).map(corner).collect(), sides: sides.to_vec(), corners: Vec::new(), radius: 0.0 }
    }
}

/// A box along the axes of the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    /// Its lowest corner.
    pub min: Vec3,
    /// Its highest corner.
    pub max: Vec3,
}

impl Bounds {
    /// Has nothing in it, and becomes whatever it is [joined](Self::with) with.
    pub const EMPTY: Self = Self { min: Vec3::INFINITY, max: Vec3::NEG_INFINITY };

    /// Whether not even a point is in it.
    pub fn is_empty(&self) -> bool {
        self.min.cmpgt(self.max).any()
    }

    /// The smallest box around some points.
    pub fn around(points: impl IntoIterator<Item = Vec3>) -> Self {
        let grow = |bounds: Self, point| Self { min: bounds.min.min(point), max: bounds.max.max(point) };
        points.into_iter().fold(Self::EMPTY, grow)
    }

    /// The smallest box around this and another one.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self { min: self.min.min(other.min), max: self.max.max(other.max) }
    }

    /// The box with each side moved out.
    #[must_use]
    pub fn grown(self, distance: f32) -> Self {
        Self { min: self.min - distance, max: self.max + distance }
    }

    /// Its middle.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// How far its sides are from its middle.
    pub fn half_size(&self) -> Vec3 {
        (self.max - self.min) * 0.5
    }

    /// Its corners.
    pub fn corners(&self) -> [Vec3; 8] {
        let pick = |index: usize, axis: usize| if index >> axis & 1 == 0 { self.min[axis] } else { self.max[axis] };
        std::array::from_fn(|index| Vec3::new(pick(index, 0), pick(index, 1), pick(index, 2)))
    }

    /// Whether two boxes touch.
    pub fn touches(&self, other: &Self) -> bool {
        self.min.cmple(other.max).all() && other.min.cmple(self.max).all()
    }
}

impl Corners {
    /// The corners of a side of a solid that gets so many times as large along each axis.
    ///
    /// Angles change if that is not the same along all of them. As in the original, nobody knows them then, and contacts
    /// look for the side that touches in each step.
    #[must_use]
    pub fn stretched(self, by: Vec3) -> Self {
        /// Factors that differ by less, compared with one of them, only differ by rounding.
        const SAME: f32 = 1e-5;
        let is_even = by.abs_diff_eq(Vec3::splat(by.x), by.x.abs() * SAME);
        if is_even { self } else { Self { spread: 0, ..self } }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Bounds, Shape};

    #[test]
    fn boxes_touch_if_they_do_on_every_axis() {
        let unit = Bounds { min: Vec3::ZERO, max: Vec3::ONE };
        let moved = |way: Vec3| Bounds { min: unit.min + way, max: unit.max + way };
        assert!(unit.touches(&unit) && unit.touches(&moved(Vec3::ONE)));
        for way in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!(!unit.touches(&moved(way * 1.5)) && !unit.touches(&moved(way * -1.5)));
        }
    }

    #[test]
    fn a_block_has_its_corners_on_its_sides() {
        let Shape::Convex { points, sides, .. } = Shape::block(Vec3::new(1.0, 2.0, 3.0)) else { panic!("no block") };
        assert_eq!(
            Bounds::around(points.iter().copied()),
            Bounds { min: -Vec3::new(1.0, 2.0, 3.0), max: Vec3::new(1.0, 2.0, 3.0) }
        );
        for side in sides {
            let on_it = points.iter().filter(|&&point| side.distance_to(point) == 0.0).count();
            assert_eq!(on_it, 4, "{side:?}");
            assert!(points.iter().all(|&point| side.distance_to(point) <= 0.0));
        }
    }
}
