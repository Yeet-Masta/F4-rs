//! Curves between the points of a path.

use glam::Vec3;

use crate::line::PathPoint;

/// A cubic curve from one point to the next.
#[derive(Clone, Copy, Debug)]
pub struct Spline {
    /// What is multiplied with each power of the part of the way, beginning with the first power.
    powers: [Vec3; 3],
    start: Vec3,
    way: Vec3,
    /// 1 over the square of the length as seen from above. Without it, the points lie on top of each other, or nearly.
    inverse: Option<f32>,
}

impl Spline {
    /// The curve between two points that goes through both in the direction of their tangents.
    pub fn new(from: &PathPoint, to: &PathPoint) -> Self {
        /// Shorter curves have a height of their own.
        const SHORTEST: f32 = 0.001;
        let (start, end) = (from.position, to.position);
        let cubic = start * 2.0 + end * -2.0 + from.tangent + to.tangent;
        let square = start * -3.0 + end * 3.0 + from.tangent * -2.0 + to.tangent * -1.0;
        let way = end - start;
        let length = way.x * way.x + way.y * way.y;
        Self { powers: [from.tangent, square, cubic], start, way, inverse: (length > SHORTEST).then_some(1.0 / length) }
    }

    /// Heights follow the straight line between both ends, and not the curve.
    fn on_line(&self, mut offset: Vec3) -> Vec3 {
        if let Some(inverse) = self.inverse {
            offset.z = (offset.y * self.way.y + offset.x * self.way.x) * self.way.z * inverse;
        }
        offset
    }

    /// The point after a part of the curve, from 0 to 1.
    pub fn point(&self, part: f32) -> Vec3 {
        let [linear, square, cubic] = self.powers;
        self.on_line(((cubic * part + square) * part + linear) * part) + self.start
    }

    /// The direction and speed there, for somebody who takes one second for the whole curve.
    pub fn tangent(&self, part: f32) -> Vec3 {
        let [linear, square, cubic] = self.powers;
        self.on_line((cubic * (part * 3.0) + square * 2.0) * part + linear)
    }
}

/// The first point of a path that is about this far from its start, if the path gets that far.
pub(crate) fn point_at_distance(points: &[PathPoint], distance: f32) -> Option<Vec3> {
    let start = points.first()?.position;
    points.windows(2).find_map(|ends| Spline::new(&ends[0], &ends[1]).point_at_distance(start, distance))
}

impl Spline {
    /// The point of the curve that is about this far from a position that is closer to its start.
    fn point_at_distance(&self, from: Vec3, distance: f32) -> Option<Vec3> {
        /// How far off the distance can be.
        const TOLERANCE: f32 = 1.0;
        /// A first guess: the curve is longer than the straight line by this factor.
        const LONGER: f32 = 1.5;
        /// How close to an end the search gives up, as part of the tolerance. It is earlier if the start is too close
        /// and the end too far away.
        const FINE: f32 = 0.01;
        const COARSE: f32 = 0.1;
        if distance <= TOLERANCE {
            return Some(self.point(0.0));
        }
        let squared = |part: f32| (self.point(part) - from).length_squared();
        let [least, most] = [distance - TOLERANCE, distance + TOLERANCE].map(|distance| distance * distance);
        let inverse = 1.0 / self.way.length();
        let over = [0.0, 1.0].map(|part| squared(part) - distance * distance);
        let precision = if over[0] * over[1] < 0.0 { COARSE } else { FINE };
        let end = (inverse * TOLERANCE * precision).clamp(0.0001, 0.1);
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        let mut part = (inverse * distance * LONGER).min(high);
        loop {
            let reached = squared(part);
            if reached < least {
                if part >= 1.0 - end {
                    return None;
                }
                low = part;
            } else if reached > most {
                if part <= end {
                    return None;
                }
                high = part;
            } else {
                return Some(self.point(part));
            }
            let middle = (high + low) * 0.5;
            if middle == part {
                return Some(self.point(part));
            }
            part = middle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Footing;

    fn point(x: f32, z: f32, tangent: Vec3) -> PathPoint {
        PathPoint::new(Footing::Unknown, Vec3::new(x, 0.0, z), tangent)
    }

    #[test]
    fn curves_go_through_both_ends_in_their_directions() {
        let ends = [point(0.0, 0.0, Vec3::Y * 8.0), point(8.0, 4.0, Vec3::NEG_Y * 8.0)];
        let curve = Spline::new(&ends[0], &ends[1]);
        assert_eq!([0.0, 1.0].map(|part| curve.point(part)), ends.map(|end| end.position));
        assert_eq!([0.0, 1.0].map(|part| curve.tangent(part)), ends.map(|end| end.tangent));
        // Halfway, each tangent adds an eighth of itself, and the height is that of the straight line.
        assert_eq!(curve.point(0.5), Vec3::new(4.0, 2.0, 2.0));
    }

    #[test]
    fn distances_are_found_on_later_curves() {
        let points = [0.0, 10.0, 110.0].map(|x| point(x, 0.0, Vec3::ZERO));
        let found = point_at_distance(&points, 60.0).unwrap();
        assert!((found.x - 60.0).abs() <= 1.0, "{found}");
        assert_eq!(point_at_distance(&points, 120.0), None);
        assert_eq!(point_at_distance(&points, 0.5), Some(Vec3::ZERO));
        assert_eq!(point_at_distance(&points[..1], 0.5), None);
    }
}
