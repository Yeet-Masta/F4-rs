//! The search for the distance between two solids of any kind.
//!
//! All differences between a point of one solid and a point of the other make up a solid as well. The two touch if that
//! one has the origin in it, and its distance from the origin is the distance between them. Nobody has to build it: it is
//! enough to ask for its farthest point in a direction. The search goes from one such point to the next, and keeps the up
//! to four of them that are nearest to the origin. This is known as the algorithm of Gilbert, Johnson and Keerthi.
//!
//! Here, `farthest` is the function that gives that point of the solid of differences.

use f4_core::maths::{Plane, direction};
use glam::Vec3;

use super::{Segment, lines::on_segment};

/// So many steps are enough. What is not clear then counts as it looks.
const MOST_STEPS: usize = 20;

/// The distance between two solids, which is 0 if they touch.
pub(super) fn distance(farthest: impl Fn(Vec3) -> Vec3) -> f32 {
    /// A distance up to this counts as none.
    const TOUCHING: f64 = 0.01;
    /// The search ends when it cannot get nearer than by this part of the distance.
    const PRECISION: f32 = 0.0001;

    let mut nearest = farthest(Vec3::X);
    let mut corners = Corners::new(nearest);
    let mut distance = f32::MAX;
    // No point of the solid is nearer to the origin than this.
    let mut at_least = 0.0_f32;
    for _ in 0..MOST_STEPS {
        let corner = farthest(-nearest);
        corners.push(corner);
        distance = nearest.length();
        at_least = at_least.max(nearest.dot(corner) / distance);
        if f64::from(distance) < TOUCHING || distance < distance * PRECISION + at_least {
            break;
        }
        let Some(nearer) = corners.nearest_to_origin() else {
            return 0.0;
        };
        nearest = nearer;
    }
    if f64::from(distance) > TOUCHING { distance } else { 0.0 }
}

/// Whether two solids have a point in common.
pub(super) fn is_overlapping(farthest: impl Fn(Vec3) -> Vec3) -> bool {
    let first = farthest(Vec3::X);
    let mut corners = Corners::new(first);
    let mut towards = -first;
    for _ in 0..MOST_STEPS {
        let corner = farthest(towards);
        corners.push(corner);
        if corner.dot(towards) < 0.0 {
            return false;
        }
        let Some(next) = corners.towards_origin() else {
            return true;
        };
        towards = next;
    }
    false
}

/// Up to four points of the solid: a point, a line, a triangle or a pyramid.
struct Corners {
    points: [Vec3; 4],
    count: usize,
}

impl Corners {
    fn new(point: Vec3) -> Self {
        Self { points: [point, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO], count: 1 }
    }

    /// Adds a point. There are never four yet: each step takes one away from a pyramid.
    fn push(&mut self, point: Vec3) {
        self.points[self.count] = point;
        self.count += 1;
    }

    /// Takes a point away, and keeps the order of the others.
    fn remove(&mut self, index: usize) {
        self.points[index..self.count].rotate_left(1);
        self.count -= 1;
    }

    /// The point nearest to the origin, or nothing if the origin is inside. Of a pyramid, only the face on which that
    /// point lies is kept.
    fn nearest_to_origin(&mut self) -> Option<Vec3> {
        let [a, b, c, _] = self.points;
        match self.count {
            4 => self.nearest_face(),
            3 => Some(nearest_on_triangle([a, b, c])),
            _ => Some(Segment::between(a, b).nearest_to(Vec3::ZERO)),
        }
    }

    fn nearest_face(&mut self) -> Option<Vec3> {
        let [a, b, c, d] = self.points;
        // Which way around the corners are decides on which side of a face the inside is.
        let turn = if (b - a).dot((c - b).cross(d - b)) >= 0.0 { 1.0 } else { -1.0 };
        let faces = [
            (Plane::at(direction((c - a).cross((b - a) * turn)), a), [a, c, b], 3),
            (Plane::at(direction((b - a).cross((d - a) * turn)), b), [a, b, d], 2),
            (Plane::at(direction((d - a).cross((c - a) * turn)), c), [a, d, c], 1),
            (Plane::at(direction((c - b).cross((d - b) * turn)), d), [b, c, d], 0),
        ];
        let mut nearest = None;
        let mut least = f32::MAX;
        for (plane, face, opposite) in faces {
            if plane.distance <= 0.0 {
                let point = nearest_on_triangle(face);
                let distance_squared = point.length_squared();
                if distance_squared < least {
                    least = distance_squared;
                    nearest = Some((point, opposite));
                }
            }
        }
        let (point, opposite) = nearest?;
        self.remove(opposite);
        Some(point)
    }

    /// Where to look for the next point, or nothing if the origin is inside. Keeps only the points that are on the side
    /// of the origin.
    fn towards_origin(&mut self) -> Option<Vec3> {
        if self.count == 4 {
            let [d, c, b, a] = self.points;
            let faces = [(0, b - a, c - a), (2, c - a, d - a), (1, d - a, b - a)];
            let (opposite, ..) = faces.into_iter().find(|(_, one, other)| one.cross(*other).dot(-a) > 0.0)?;
            self.remove(opposite);
        }
        Some(if self.count == 3 { self.search_from_triangle() } else { self.search_from_line() })
    }

    fn search_from_triangle(&mut self) -> Vec3 {
        let [c, b, a, _] = self.points;
        let (to_b, to_c, to_origin) = (b - a, c - a, -a);
        let normal = to_b.cross(to_c);
        if normal.cross(to_c).dot(to_origin) > 0.0 {
            if to_c.dot(to_origin) > 0.0 {
                self.remove(1);
                return to_c.cross(to_origin).cross(to_c);
            }
        } else if to_b.cross(normal).dot(to_origin) <= 0.0 {
            return if normal.dot(to_origin) > 0.0 {
                normal
            } else {
                self.points.swap(0, 1);
                -normal
            };
        }
        self.remove(0);
        self.search_from_line()
    }

    fn search_from_line(&mut self) -> Vec3 {
        let [b, a, ..] = self.points;
        let (to_b, to_origin) = (b - a, -a);
        if to_b.dot(to_origin) > 0.0 {
            to_b.cross(to_origin).cross(to_b)
        } else {
            self.remove(0);
            to_origin
        }
    }
}

/// The point of a triangle that is nearest to the origin.
///
/// The game has two errors here, beyond the corners `a` and `b`. Where both edges at `a` are candidates, it only looks at
/// the one to `b`. And beyond `b`, it takes the place on the edge to `b` from the edge to `c`. The point that it then
/// gives is on the triangle, but may not be the nearest.
fn nearest_on_triangle([a, b, c]: [Vec3; 3]) -> Vec3 {
    let (to_b, to_c) = (b - a, c - a);
    let (b_squared, c_squared, common) = (to_b.length_squared(), to_c.length_squared(), to_b.dot(to_c));
    let (b_along, c_along) = (to_b.dot(a), to_c.dot(a));
    let on_far_edge = |to_b_part: f32| (to_b_part, 1.0 - to_b_part);
    let far_edge_squared = b_squared - 2.0 * common + c_squared;

    // How far the nearest point of the plane is towards `b` and towards `c`, times the size of the triangle.
    let size = b_squared * c_squared - common * common;
    let b_part = common * c_along - c_squared * b_along;
    let c_part = common * b_along - b_squared * c_along;
    let (b_part, c_part) = if b_part + c_part < size {
        if b_part >= 0.0 && c_part >= 0.0 {
            let scale = 1.0 / size;
            (b_part * scale, c_part * scale)
        } else if c_part >= 0.0 {
            (0.0, on_segment(-c_along / c_squared))
        } else {
            (on_segment(-b_along / b_squared), 0.0)
        }
    } else if b_part < 0.0 {
        if common + b_along > c_squared + c_along {
            on_far_edge(on_segment((common + b_along - c_squared - c_along) / far_edge_squared))
        } else {
            (0.0, on_segment(-c_along / c_squared))
        }
    } else if c_part >= 0.0 || b_squared + b_along > common + c_along {
        on_far_edge(on_segment((c_squared + c_along - common - b_along) / far_edge_squared))
    } else {
        (on_segment(-c_along / c_squared), 0.0)
    };
    a + to_b * b_part + to_c * c_part
}
