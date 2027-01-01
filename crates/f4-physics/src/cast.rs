//! Where rays meet single shapes.

use f4_core::maths::Plane;
use glam::Vec3;

use crate::{
    METER,
    distance::{self, Hull, Touch},
};

/// A part of a straight line, from `from` to `from + way`.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    /// Where it starts.
    pub from: Vec3,
    /// How far it goes at the most, and where.
    pub way: Vec3,
}

/// Where a [`Line`] meets something first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Which part of the line is before it.
    pub fraction: f32,
    /// The direction away from the surface, to the side that the line comes from.
    pub normal: Vec3,
}

impl Line {
    /// The place after a part of the line.
    pub fn at(&self, fraction: f32) -> Vec3 {
        self.from + self.way * fraction
    }
}

/// Where a line enters a ball. One that starts in it does not.
pub fn ball(line: Line, center: Vec3, radius: f32) -> Option<Point> {
    let (from, way) = ((line.from - center).as_dvec3(), line.way.as_dvec3());
    let length = way.length_squared();
    // The part of the line that is closest to the center.
    let nearest = -from.dot(way) / length;
    let chord = f64::from(radius).powi(2) - (from + way * nearest).length_squared();
    // A line without a length has no such part.
    if chord < 0.0 || chord.is_nan() {
        return None;
    }
    let fraction = nearest - (chord / length).sqrt();
    let normal = (from + way * fraction).normalize_or_zero().as_vec3();
    (0.0..=1.0).contains(&fraction).then_some(Point { fraction: fraction as f32, normal })
}

/// Where a line comes near to another one. One that starts there does not.
pub fn capsule(line: Line, ends: [Vec3; 2], radius: f32) -> Option<Point> {
    let caps = ends.map(|end| ball(line, end, radius));
    let first = match caps {
        [Some(one), Some(other)] => Some(if other.fraction < one.fraction { other } else { one }),
        [one, other] => one.or(other),
    };
    let axis = (ends[1] - ends[0]).as_dvec3();
    let (from, way) = ((line.from - ends[0]).as_dvec3(), line.way.as_dvec3());
    let length = axis.length_squared();
    if length == 0.0 {
        return first;
    }
    let is_in = (from - axis * (from.dot(axis) / length).clamp(0.0, 1.0)).length_squared() < f64::from(radius).powi(2);
    if is_in {
        return None;
    }
    // Seen along the axis, the side is a circle.
    let (flat_from, flat_way) = (from.reject_from(axis), way.reject_from(axis));
    let flat_length = flat_way.length_squared();
    let nearest = -flat_from.dot(flat_way) / flat_length;
    let chord = f64::from(radius).powi(2) - (flat_from + flat_way * nearest).length_squared();
    let fraction = nearest - (chord / flat_length).sqrt();
    let point = from + way * fraction;
    let is_on_side = (0.0..=1.0).contains(&fraction) && (0.0..=length).contains(&point.dot(axis));
    if is_on_side {
        let normal = point.reject_from(axis).normalize_or_zero().as_vec3();
        Some(Point { fraction: fraction as f32, normal })
    } else {
        first
    }
}

/// Where a line enters what is behind all of these planes, each moved out by a radius. One that starts there does not.
pub fn sides(line: Line, sides: &[Plane], radius: f32) -> Option<Point> {
    let end = line.at(1.0);
    let mut entry: Option<Point> = None;
    let mut exit = f32::INFINITY;
    for side in sides {
        let [start, end] = [line.from, end].map(|point| side.distance_to(point) - radius);
        let fraction = start / (start - end);
        match (start >= 0.0, end >= 0.0) {
            (true, true) => return None,
            (true, false) => {
                if entry.is_none_or(|entry| fraction > entry.fraction) {
                    entry = Some(Point { fraction, normal: side.normal });
                }
            }
            (false, true) => exit = exit.min(fraction),
            (false, false) => {}
        }
    }
    entry.filter(|entry| entry.fraction <= exit)
}

/// Where a line comes near to what is between some points. One that starts there has met it at once.
pub fn points(line: Line, points: &[Vec3], radius: f32) -> Option<Point> {
    const TOUCH: Touch = Touch { depth: 0.0, tolerance: 1e-4 * METER };

    let ray = Hull { points: &[line.from], radius: 0.0 };
    let met = distance::meeting(Hull { points, radius }, ray, line.way, 1.0, TOUCH)?;
    Some(Point { fraction: met.fraction, normal: met.closest.normal })
}

/// Where a line goes through a triangle, from any side.
///
/// It also meets what is just beyond the edges, so that none slips through between two triangles. How far that is grows
/// with the distance from the start of the line to the first corner: 0.0002 units for each unit.
pub fn triangle(line: Line, [a, b, c]: [Vec3; 3]) -> Option<Point> {
    const BEYOND: f32 = 2e-4;
    /// Added for lines that start at the corner.
    const LEAST: f32 = f32::EPSILON * METER;

    let (ab, bc, ca) = (b - a, c - b, a - c);
    let normal = ab.cross(ca);
    let start = normal.dot(line.from - a);
    let end = normal.dot(line.from - a + line.way);
    if start * end >= 0.0 {
        return None;
    }
    // On which side of each edge it passes. Twice the middle of the edge is exact in the same way for both of the
    // triangles that share it.
    let double = line.from + line.from;
    let passes = |edge: Vec3, ends: Vec3| edge.cross(line.way).dot(double - ends);
    let passes = Vec3::new(passes(ab, a + b), passes(bc, b + c), passes(ca, c + a));
    let beyond = 2.0 * (BEYOND * (line.from - a).length() + LEAST) * line.way.length();
    let beyond = Vec3::new(ab.length(), bc.length(), ca.length()) * beyond;
    let is_met = passes.cmple(beyond).all() || passes.cmpge(-beyond).all();
    let normal = if start < 0.0 { -normal } else { normal };
    is_met.then(|| Point { fraction: start / (start - end), normal: normal.normalize_or_zero() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Shape;

    fn line(from: [f32; 3], to: [f32; 3]) -> Line {
        let [from, to] = [from, to].map(Vec3::from_array);
        Line { from, way: to - from }
    }

    #[track_caller]
    fn assert_met(found: Option<Point>, fraction: f32, normal: Vec3) {
        let found = found.expect("it is in the way");
        assert!((found.fraction - fraction).abs() < 1e-5 && found.normal.abs_diff_eq(normal, 1e-5), "{found:?}");
    }

    #[test]
    fn balls() {
        let ball = |line| ball(line, Vec3::X, 1.0);
        assert_met(ball(line([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0])), 0.5, -Vec3::X);
        // Too short, away from it, beside it, from the inside, and without a length.
        assert_eq!(ball(line([-2.0, 0.0, 0.0], [-1.0, 0.0, 0.0])), None);
        assert_eq!(ball(line([-2.0, 0.0, 0.0], [-3.0, 0.0, 0.0])), None);
        assert_eq!(ball(line([-2.0, 1.1, 0.0], [2.0, 1.1, 0.0])), None);
        assert_eq!(ball(line([1.0, 0.0, 0.0], [9.0, 0.0, 0.0])), None);
        assert_eq!(ball(line([9.0, 0.0, 0.0], [9.0, 0.0, 0.0])), None);
    }

    #[test]
    fn capsules() {
        let capsule = |line| capsule(line, [Vec3::ZERO, Vec3::Z * 4.0], 1.0);
        assert_met(capsule(line([3.0, 0.0, 2.0], [-1.0, 0.0, 2.0])), 0.5, Vec3::X);
        assert_met(capsule(line([0.0, 0.0, 9.0], [0.0, 0.0, 1.0])), 0.5, Vec3::Z);
        assert_met(capsule(line([0.0, 0.0, -3.0], [0.0, 0.0, 1.0])), 0.5, -Vec3::Z);
        assert_eq!(capsule(line([3.0, 0.0, 5.1], [-1.0, 0.0, 5.1])), None);
        // From the inside, where there are no caps, and where one of them is.
        assert_eq!(capsule(line([0.0, 0.0, 2.0], [9.0, 0.0, 2.0])), None);
        assert_eq!(capsule(line([0.0, 0.0, 0.5], [0.0, 0.0, 9.0])), None);
        let short = super::capsule(line([3.0, 0.0, 0.0], [-1.0, 0.0, 0.0]), [Vec3::ZERO; 2], 1.0);
        assert_met(short, 0.5, Vec3::X);
    }

    #[test]
    fn blocks_and_what_is_around_them() {
        let Shape::Convex { points: corners, sides: planes, .. } = Shape::block(Vec3::ONE) else { panic!("no block") };
        let straight = line([5.0, 0.0, 0.0], [-3.0, 0.0, 0.0]);
        assert_met(sides(straight, &planes, 0.0), 0.5, Vec3::X);
        assert_met(sides(straight, &planes, 1.0), 0.375, Vec3::X);
        assert_met(points(straight, &corners, 1.0), 0.375, Vec3::X);
        assert_eq!(sides(line([0.0; 3], [5.0, 0.0, 0.0]), &planes, 0.0), None);
        // Over the edge: the sides that were moved out meet there, but what is around the points is round.
        let over = line([5.0, 1.9, 1.9], [-5.0, 1.9, 1.9]);
        assert_met(sides(over, &planes, 1.0), 0.3, Vec3::X);
        assert_eq!(points(over, &corners, 1.0), None);
        // Past two sides, each of which it crosses behind another one.
        assert_eq!(sides(line([3.0, 0.0, 0.0], [0.0, 3.0, 0.0]), &planes, 0.0), None);
    }

    #[test]
    fn triangles_have_two_sides_and_a_rim() {
        let corners = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let down = |x: f32, y: f32| line([x, y, 1.0], [x, y, -1.0]);
        let turned = [corners[0], corners[2], corners[1]];
        for corners in [corners, turned] {
            assert_met(triangle(down(0.25, 0.25), corners), 0.5, Vec3::Z);
            assert_met(triangle(line([0.25, 0.25, -1.0], [0.25, 0.25, 1.0]), corners), 0.5, -Vec3::Z);
            // Just beyond an edge, for a line that starts one unit away.
            assert!(triangle(down(0.25, -1.9e-4), corners).is_some());
            assert_eq!(triangle(down(0.25, -2.5e-4), corners), None);
            assert_eq!(triangle(line([0.25, 0.25, 1.0], [0.25, 0.25, 0.5]), corners), None);
            assert_eq!(triangle(line([0.0, 0.0, 1.0], [1.0, 0.0, 1.0]), corners), None);
        }
    }
}
