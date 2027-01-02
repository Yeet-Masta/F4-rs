//! Circles around corners and actors, as seen from above.

use f4_core::maths::{self, Sphere};
use glam::{Vec2, Vec2Swizzles, Vec3, Vec3Swizzles};

use crate::angle::Side;

/// The angle of a way from the middle of a circle. Without a way, it is 0.
pub(crate) fn angle_to(way: Vec3) -> Vec2 {
    /// Shorter ways have no direction. This is the square of a length.
    const SMALL: f32 = 0.01;
    let way = way.with_z(0.0);
    if way.length_squared() > SMALL { maths::direction(way).xy() } else { Vec2::X }
}

/// A straight line that touches two circles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tangent {
    /// Where it leaves the first circle.
    pub(crate) exit: Vec2,
    /// Where it gets to the second one.
    pub(crate) entry: Vec2,
    /// On which side of it the second circle is.
    pub(crate) side: Side,
}

/// The lines that leave a circle with a turn to this side, and touch another one.
///
/// The first one keeps both circles on the same side. The second goes through between them, which is only possible if
/// they do not overlap.
pub(crate) fn tangents(from: &Sphere, to: &Sphere, side: Side) -> impl Iterator<Item = Tangent> + use<> {
    let (mut way, mut radius, mut other) = ((to.center - from.center).xy(), from.radius, to.radius);
    if to.radius != 0.0 {
        let scale = 1.0 / to.radius;
        (way, radius, other) = (way * scale, scale * from.radius, 1.0);
    } else if from.radius != 0.0 {
        let scale = 1.0 / from.radius;
        (way, radius, other) = (way * scale, 1.0, scale * to.radius);
    }
    let squared = way.length_squared();
    let tangent = move |sum: f32| {
        if squared == 0.0 || squared < sum * sum {
            return None;
        }
        let (inverse, rest) = (1.0 / squared, (squared - sum * sum).sqrt());
        Some(match side {
            Side::Left => Vec2::new(sum * way.x + way.y * rest, sum * way.y - way.x * rest) * inverse,
            Side::Right => Vec2::new(sum * way.x - way.y * rest, sum * way.y + way.x * rest) * inverse,
        })
    };
    let same = tangent(radius - other).map(|exit| Tangent { exit, entry: exit, side });
    let crossed = tangent(radius + other).map(|exit| Tangent { exit, entry: -exit, side: side.other() });
    same.into_iter().chain(crossed)
}

/// How a segment lies to a circle. A crossing has its angle on the circle, and its place as a part of the segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Overlap {
    /// It is outside, or only touches the circle.
    None,
    /// It is inside.
    Inside,
    /// It crosses the circle where the line of the segment does first.
    First((Vec2, f32)),
    /// It crosses the circle where the line of the segment does second.
    Second((Vec2, f32)),
    /// It goes in and out.
    Both((Vec2, f32), (Vec2, f32)),
}

/// How a segment lies to a circle.
///
/// The original mixes up the two crossings of lines in the direction of positive x, or y for steep ones: each has the
/// angle of the other. This is kept, as it says which way an actor at a wall looks for more room.
pub(crate) fn overlap(circle: &Sphere, [start, end]: [Vec3; 2]) -> Overlap {
    const LEAST_RADIUS: f32 = 0.001;
    /// How far beyond its ends a segment still counts, as part of its length.
    const TOLERANCE: f32 = 0.001;
    if circle.radius < LEAST_RADIUS {
        return Overlap::None;
    }
    let scale = 1.0 / circle.radius;
    let center = circle.center.xy();
    let [mut from, to] = [start, end].map(|point| (point.xy() - center) * scale);
    let mut along = to - from;
    let is_steep = along.x.abs() < along.y.abs();
    if is_steep {
        (from, along) = (from.yx(), along.yx());
    }
    let inverse = 1.0 / along.x;
    let slope = along.y * inverse;
    let height = from.y - slope * from.x;
    let norm = 1.0 + slope * slope;
    let rest = norm - height * height;
    if rest < TOLERANCE || rest.is_nan() {
        return Overlap::None;
    }
    let (inverse_norm, root) = (1.0 / norm, rest.sqrt());
    let larger = Vec2::new((root - height * slope) * inverse_norm, (root * slope + height) * inverse_norm);
    let smaller = Vec2::new((-(height * slope) - root) * inverse_norm, (height - root * slope) * inverse_norm);
    let parts = [larger, smaller].map(|point| (point.x - from.x) * inverse);
    let is_on = parts.map(|part| (-TOLERANCE..=1.0 + TOLERANCE).contains(&part));
    let positions = if along.x < 0.0 { [larger, smaller] } else { [smaller, larger] };
    let [first, second] = if is_steep { positions.map(Vec2::yx) } else { positions };
    let (first, second) = ((first, parts[0]), (second, parts[1]));
    match is_on {
        [true, true] => Overlap::Both(first, second),
        [true, false] => Overlap::First(first),
        [false, true] => Overlap::Second(second),
        [false, false] if (start.xy() - center).length_squared() < circle.radius * circle.radius => Overlap::Inside,
        [false, false] => Overlap::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(x: f32, radius: f32) -> Sphere {
        Sphere { center: Vec3::new(x, 0.0, 0.0), radius }
    }

    #[test]
    fn tangents_touch_both_circles() {
        let (from, to) = (circle(0.0, 1.0), circle(4.0, 1.0));
        let [same, crossed] = tangents(&from, &to, Side::Left).collect::<Vec<_>>()[..] else { panic!("two lines") };
        // With a turn to the left, the circle is to the left of the line.
        assert_eq!((same.exit, same.entry, same.side), (Vec2::NEG_Y, Vec2::NEG_Y, Side::Left));
        assert_eq!((crossed.entry, crossed.side), (-crossed.exit, Side::Right));
        assert!((crossed.exit - Vec2::new(0.5, -0.75_f32.sqrt())).length() < 1e-6);
        // Circles that overlap have nothing between them, and equal ones no direction.
        assert_eq!(tangents(&from, &circle(1.0, 1.0), Side::Left).count(), 1);
        assert_eq!(tangents(&from, &from, Side::Left).count(), 0);
    }

    #[test]
    fn segments_cross_circles() {
        let overlap = |from: f32, to: f32| overlap(&circle(0.0, 2.0), [from, to].map(|x| Vec3::new(x, 0.0, 7.0)));
        // Of these ten units, the circle begins after three and ends after seven.
        assert_eq!(overlap(5.0, -5.0), Overlap::Both((Vec2::X, 0.3), (Vec2::NEG_X, 0.7)));
        assert_eq!(overlap(5.0, 0.0), Overlap::First((Vec2::X, 0.6)));
        assert_eq!(overlap(0.0, -5.0), Overlap::Second((Vec2::NEG_X, 0.4)));
        assert_eq!((overlap(1.0, -1.0), overlap(5.0, 3.0)), (Overlap::Inside, Overlap::None));
        // This one leaves the circle at its right, but the original says left.
        assert_eq!(overlap(0.0, 5.0), Overlap::First((Vec2::NEG_X, 0.4)));
    }
}
