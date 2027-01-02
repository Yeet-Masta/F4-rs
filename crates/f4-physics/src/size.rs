//! Solids in another size, whose rounded edges stay as wide as they were.

use std::sync::Arc;

use f4_core::maths::Plane;
use glam::Vec3;

use crate::{
    body::{Body, System},
    shape::{Bounds, Corners, Shape},
};

impl System {
    /// The bodies as they have to be if they are placed in a size other than 1.
    ///
    /// Only bodies that are one solid with corners are different: the radius around them does not grow with them.
    /// Everything else is scaled by the place where the bodies are put.
    #[must_use]
    pub fn for_size(&self, size: f32) -> Self {
        let bodies = self.bodies.iter().map(|body| Body { shape: for_size(&body.shape, size), ..body.clone() });
        Self { bodies: bodies.collect(), joints: self.joints.clone() }
    }
}

/// What a shape has to be so that it has the right form in some size. It stays the same one if nothing of it differs.
fn for_size(shape: &Arc<Shape>, size: f32) -> Arc<Shape> {
    /// Sizes that differ by less are the same.
    const SAME: f32 = f32::EPSILON;

    if (size - 1.0).abs() <= SAME {
        return Arc::clone(shape);
    }
    match &**shape {
        Shape::Convex { points, sides, corners, radius } if *radius != 0.0 => {
            Arc::new(Stretch::new(points, *radius, size).convex(points, sides, corners))
        }
        // The original lets rays meet solids that are a part of something in the size of the whole, with their edges.
        Shape::Sphere { .. }
        | Shape::Capsule { .. }
        | Shape::Convex { .. }
        | Shape::Mesh(_)
        | Shape::Heights(_)
        | Shape::Compound(_) => Arc::clone(shape),
    }
}

/// How the corners of a solid move, so that the box around it has the right size together with the radius.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    /// How many times as far apart they are along each axis.
    by: Vec3,
    /// Where the middle of the solid's space goes.
    way: Vec3,
    /// How far the solid reaches beyond them then.
    radius: f32,
}

impl Stretch {
    /// For points that will be `size` times as large where they are put.
    fn new(points: &[Vec3], radius: f32, size: f32) -> Self {
        /// Nothing gets flatter than this part of what it was, so that it keeps its sides.
        const SMALLEST: f32 = 0.001;
        /// What is nearly flat already would grow without an end to keep its edges.
        const MOST: f32 = 100.0;

        let size = size.max(SMALLEST);
        let bounds = Bounds::around(points.iter().copied());
        let (center, half_size) = (bounds.center(), bounds.half_size());
        let room = (half_size + radius) * size;
        // What gets thinner than the radius cannot keep it.
        let kept = if room.cmpgt(Vec3::splat(radius)).all() { radius } else { room.min_element() };
        let more = Vec3::splat(size * radius - kept) / half_size;
        let more = Vec3::select(half_size.cmpeq(Vec3::ZERO), Vec3::ZERO, more).min(Vec3::splat(MOST));
        let by = (more + size).max(Vec3::splat(SMALLEST));
        // The place where the solid is put scales it once more.
        Self { by: by / size, way: -center * more / size, radius: kept / size }
    }

    fn convex(&self, points: &[Vec3], sides: &[Plane], corners: &[Corners]) -> Shape {
        let side = |&Plane { normal, distance }: &Plane| {
            let normal = normal / self.by;
            let length = normal.length();
            Plane { normal: normal / length, distance: (distance + normal.dot(self.way)) / length }
        };
        Shape::Convex {
            points: points.iter().map(|&point| point * self.by + self.way).collect(),
            sides: sides.iter().map(side).collect(),
            corners: corners.iter().map(|corners| corners.clone().stretched(self.by)).collect(),
            radius: self.radius,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Transform;

    use super::*;

    /// A solid in a size, as the box around it says.
    fn outside(shape: &Shape, size: f32) -> (Bounds, f32) {
        let Shape::Convex { points, sides, radius, .. } = shape else { panic!("{shape:?} is no solid") };
        for &Plane { normal, distance } in sides {
            let farthest = points.iter().map(|point| point.dot(normal)).fold(f32::NEG_INFINITY, f32::max);
            assert!((farthest - distance).abs() < 1e-4 && normal.is_normalized(), "{normal} misses the corners");
        }
        let place = Transform { scale: size, ..Transform::IDENTITY };
        (Bounds::around(points.iter().map(|&point| place.point(point))).grown(radius * size), radius * size)
    }

    fn block() -> Arc<Shape> {
        let bounds = Bounds { min: Vec3::new(1.0, 2.0, 3.0), max: Vec3::new(5.0, 10.0, 15.0) };
        Arc::new(Shape::block_in(bounds, 1.0))
    }

    #[test]
    fn edges_stay_as_wide_while_the_solid_grows() {
        let (bounds, radius) = outside(&for_size(&block(), 3.0), 3.0);
        assert!(bounds.min.abs_diff_eq(Vec3::new(3.0, 6.0, 9.0), 1e-4), "{bounds:?}");
        assert!(bounds.max.abs_diff_eq(Vec3::new(15.0, 30.0, 45.0), 1e-4), "{bounds:?}");
        assert!((radius - 1.0).abs() < 1e-6, "{radius}");
    }

    #[test]
    fn what_is_thinner_than_its_edges_gets_smaller_ones() {
        // Half of it is 2 wide, so that 0.5 are left in a quarter of the size.
        let (bounds, radius) = outside(&for_size(&block(), 0.25), 0.25);
        assert!((radius - 0.5).abs() < 1e-6, "{radius}");
        // The inside is never thinner than a thousandth of what it was, which is a bit off its middle.
        assert!(bounds.max.abs_diff_eq(Vec3::new(1.25, 2.5, 3.75), 5e-3), "{bounds:?}");
    }

    #[test]
    fn sides_keep_their_corners_but_not_their_angles() {
        let side = Corners { corners: vec![0, 1, 2], spread: 100 };
        let angles = |half_size: Vec3| {
            let bounds = Bounds { min: -half_size, max: half_size };
            let Shape::Convex { points, sides, radius, .. } = Shape::block_in(bounds, 1.0) else { panic!("no block") };
            let solid = Shape::Convex { points, sides, corners: vec![side.clone()], radius };
            let Shape::Convex { corners, .. } = &*for_size(&Arc::new(solid), 2.0) else { panic!("no solid") };
            assert_eq!(corners[0].corners, side.corners);
            corners[0].spread
        };
        // Only a cube grows by the same along all axes.
        assert_eq!([Vec3::splat(8.0), Vec3::new(8.0, 8.0, 4.0)].map(angles), [100, 0]);
    }

    #[test]
    fn shapes_that_scale_as_a_whole_are_still_shared() {
        let ball = Arc::new(Shape::Sphere { center: Vec3::ONE, radius: 2.0 });
        assert!(Arc::ptr_eq(&for_size(&ball, 2.0), &ball));
        let block = block();
        assert!(Arc::ptr_eq(&for_size(&block, 1.0), &block) && !Arc::ptr_eq(&for_size(&block, 2.0), &block));
    }
}
