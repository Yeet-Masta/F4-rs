//! Where two capsules touch.
//!
//! Capsules that lie beside each other touch along a line, and would roll about if they touched at one point only. So there
//! are up to two more points, at the ends of what they have beside each other.

use glam::Vec3;

use super::{
    solid::{across, rim_of_capsule},
    touch::Point,
};
use crate::{METER, shape::Shape};

/// Everything that is near a line, in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    pub ends: [Vec3; 2],
    pub radius: f32,
}

/// A point at which two capsules touch or are near each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    /// It is on the surface of the second one.
    pub point: Point,
    /// The direction from the second one to the first.
    pub normal: Vec3,
    /// Which one it is: 0 for the nearest point of all, and then 1 and 2 for both ends.
    pub mark: u8,
}

/// Points that are solved as one contact, with the normal that they share.
#[derive(Clone, Debug, PartialEq)]
pub struct Together {
    pub normal: Vec3,
    pub points: Vec<Near>,
}

impl Capsule {
    /// A shape in some size, if it is a capsule.
    pub fn new(shape: &Shape, scale: f32) -> Option<Self> {
        let &Shape::Capsule { ends, radius } = shape else { return None };
        let size = scale / METER;
        Some(Self { ends: ends.map(|end| end * size), radius: rim_of_capsule(radius * size) })
    }

    /// The same capsule with other ends.
    pub fn map(self, place: impl Fn(Vec3) -> Vec3) -> Self {
        Self { ends: self.ends.map(place), ..self }
    }

    /// From its first end to the other one.
    fn way(&self) -> Vec3 {
        self.ends[1] - self.ends[0]
    }
}

/// The points at which two capsules are nearer to each other than `within`.
pub fn near(first: Capsule, second: Capsule, within: f32) -> Vec<Near> {
    /// Lines that are less parallel than this touch in one point. It is the square of the sine of their angle.
    const ACROSS: f32 = 0.2;

    // Both go the same way.
    let first = if first.way().dot(second.way()) < 0.0 {
        Capsule { ends: [first.ends[1], first.ends[0]], ..first }
    } else {
        first
    };
    let [one, other] = [first, second].map(|capsule| capsule.way());
    let (shared, squares) = (one.dot(other), [one, other].map(Vec3::length_squared));
    let places = nearest(&first, &second);
    let [on_first, on_second] = [first.ends[0] + one * places[0], second.ends[0] + other * places[1]];
    let mut found = Vec::with_capacity(3);
    let sides = Sides { radii: [first.radius, second.radius], within };
    let Some(nearest) = sides.near(on_first, on_second, across(one).0, 0) else { return found };
    found.push(nearest);
    if (squares[0] * squares[1] - shared * shared).abs() > ACROSS * squares[0] * squares[1] {
        return found;
    }
    for (end, mark) in [(0, 1), (1, 2)] {
        // The nearest point is already there.
        if places.contains(&(end as f32)) {
            continue;
        }
        let ends = [first.ends[end], second.ends[end]];
        let ways = if end == 0 { [one, other] } else { [-one, -other] };
        let Some([on_first, on_second]) = beside(ends, ways) else { continue };
        found.extend(sides.near(on_first, on_second, nearest.normal, mark));
    }
    found
}

/// How thick both are, and how near they have to be.
#[derive(Clone, Copy, Debug)]
struct Sides {
    radii: [f32; 2],
    within: f32,
}

impl Sides {
    /// What two points on the lines say about the surfaces, if these are near enough. `normal` is taken if they are the
    /// same.
    fn near(&self, on_first: Vec3, on_second: Vec3, normal: Vec3, mark: u8) -> Option<Near> {
        let apart = on_first - on_second;
        let length = apart.length();
        let normal = if length < f32::EPSILON { normal } else { apart / length };
        let distance = length - (self.radii[0] + self.radii[1]);
        let position = on_second + normal * self.radii[1];
        (distance < self.within).then_some(Near { point: Point { position, distance }, normal, mark })
    }
}

/// Where the lines of two capsules are the nearest to each other, from 0 at the first end to 1 at the other one.
fn nearest(first: &Capsule, second: &Capsule) -> [f32; 2] {
    let (one, other, between) = (first.way(), second.way(), second.ends[0] - first.ends[0]);
    let shared = one.dot(other);
    let (along_one, along_other) = (one.dot(between), other.dot(between));
    let (square, other_square) = (one.length_squared(), other.length_squared());
    let both = square * other_square;
    let spread = (both - shared * shared).abs();
    let on_first = along_one * other_square - along_other * shared;
    let place = if on_first * spread >= spread * spread {
        1.0
    } else if on_first <= 0.0 {
        0.0
    } else if spread > (both + shared * shared) * (f32::EPSILON * 8.0) {
        on_first / spread
    } else {
        // They are parallel, so each place is as good as another.
        1.0
    };
    let on_second = place * shared - along_other;
    let end = if on_second >= other_square {
        1.0
    } else if on_second <= 0.0 {
        0.0
    } else {
        return [place, on_second / other_square];
    };
    // Beyond the end of the second one, the first has another point that is nearer.
    [((end * shared + along_one) / square).clamp(0.0, 1.0), end]
}

/// Two points beside each other at the ends of two lines that go along `ways` from there. One of both is an end. There are
/// none if one line begins where the other one is over.
fn beside(ends: [Vec3; 2], ways: [Vec3; 2]) -> Option<[Vec3; 2]> {
    let [first, second] = ends;
    let [one, other] = ways;
    // How far each end is along the other line, as a part of that.
    let on_second = (first - second).dot(other) / other.length_squared();
    let on_first = (second - first).dot(one) / one.length_squared();
    if on_first > 1.0 || on_second > 1.0 {
        return None;
    }
    let goes_on = [on_first > 0.0, on_second > 0.0];
    Some(match goes_on {
        [false, false] => ends,
        [true, false] => [first + one * on_first, second],
        [false, true] => [first, second + other * on_second],
        // Each end is beside the other line. The one that is less far along it moves.
        [true, true] => {
            let (way, other_way) = (on_first * one.length(), on_second * other.length());
            if other_way > way { [first + one * on_first, second] } else { [first, second + other * on_second] }
        }
    })
}

/// Puts points together whose normals are about the same.
pub fn together(points: impl IntoIterator<Item = Near>) -> Vec<Together> {
    /// The cosine of how far normals may be apart.
    const SAME: f32 = 0.95;

    let mut all: Vec<Together> = Vec::new();
    for near in points {
        // The normal is the sum of all so far until they are complete.
        match all.last_mut() {
            Some(last) if near.normal.dot(last.normal) >= SAME * last.points.len() as f32 => {
                last.normal += near.normal;
                last.points.push(near);
            }
            _ => all.push(Together { normal: near.normal, points: vec![near] }),
        }
    }
    for together in &mut all {
        together.normal = together.normal.normalize();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A capsule along x, which begins at some place.
    fn capsule(start: Vec3, length: f32) -> Capsule {
        Capsule { ends: [start, start + Vec3::X * length], radius: 0.25 }
    }

    fn places(points: &[Near]) -> Vec<(Vec3, f32, u8)> {
        points.iter().map(|near| (near.point.position, near.point.distance, near.mark)).collect()
    }

    #[test]
    fn what_lies_on_each_other_touches_at_both_ends() {
        let (upper, lower) = (capsule(Vec3::new(1.0, 0.0, 0.5), 4.0), capsule(Vec3::ZERO, 3.0));
        let points = near(upper, lower, 0.01);
        // They share the piece from 1 to 3. The nearest point is at one end of it.
        let found = places(&points);
        assert_eq!(found, [(Vec3::new(3.0, 0.0, 0.25), 0.0, 0), (Vec3::new(1.0, 0.0, 0.25), 0.0, 1)]);
        assert!(points.iter().all(|near| near.normal == Vec3::Z));
        // It does not matter which way one of them goes.
        let turned = Capsule { ends: [upper.ends[1], upper.ends[0]], ..upper };
        assert_eq!(near(turned, lower, 0.01), points);
    }

    #[test]
    fn what_lies_across_touches_once() {
        let upper = Capsule { ends: [Vec3::new(1.0, -1.0, 0.45), Vec3::new(1.0, 1.0, 0.45)], radius: 0.25 };
        let points = near(upper, capsule(Vec3::ZERO, 3.0), 0.01);
        assert_eq!(points.len(), 1);
        assert!((points[0].point.distance + 0.05).abs() < 1e-6, "{points:?}");
        assert!(points[0].point.position.abs_diff_eq(Vec3::new(1.0, 0.0, 0.25), 1e-6), "{points:?}");
    }

    #[test]
    fn what_is_beside_the_end_touches_there() {
        // The ends are 0.3 apart along the line and 0.4 across it.
        let points = near(capsule(Vec3::new(3.3, 0.4, 0.0), 2.0), capsule(Vec3::ZERO, 3.0), 0.01);
        assert_eq!(points.len(), 1, "{points:?}");
        assert!(points[0].normal.abs_diff_eq(Vec3::new(0.6, 0.8, 0.0), 1e-5) && points[0].point.distance.abs() < 1e-6);
        assert!(near(capsule(Vec3::new(3.5, 0.4, 0.0), 2.0), capsule(Vec3::ZERO, 3.0), 0.01).is_empty());
    }

    #[test]
    fn what_is_in_each_other_is_pushed_to_the_side() {
        let points = near(capsule(Vec3::ZERO, 3.0), capsule(Vec3::ZERO, 3.0), 0.01);
        assert!(!points.is_empty() && points.iter().all(|near| near.normal.dot(Vec3::X) == 0.0), "{points:?}");
        assert!(points.iter().all(|near| near.point.distance == -0.5));
    }

    #[test]
    fn only_points_with_about_the_same_normal_are_together() {
        let near = |normal: Vec3, mark| Near { point: Point::default(), normal: normal.normalize(), mark };
        let all = together([near(Vec3::Z, 0), near(Vec3::new(0.1, 0.0, 1.0), 1), near(Vec3::X, 2)]);
        let marks: Vec<Vec<_>> =
            all.iter().map(|together| together.points.iter().map(|near| near.mark).collect()).collect();
        assert_eq!(marks, [vec![0, 1], vec![2]]);
        assert!(all[0].normal.abs_diff_eq(Vec3::new(0.05, 0.0, 1.0).normalize(), 1e-3), "{all:?}");
    }
}
