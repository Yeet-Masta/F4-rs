//! Contacts with triangles that lie inside a surface, where only their front counts.
//!
//! Something that slides over a floor of many triangles must not catch on the edges between them. So the normal of a
//! contact is that of the triangle, and its points are the corners of the body over it.

use glam::Vec3;

use super::{
    overlap::{Overlap, Picked},
    solid::{ANGLE_STEPS, Face, Solid},
    touch::{ACCURACY, Contact, Piece, Plate, Point, PointMemory, Search, Surface, Touch},
};
use crate::engine::body::Drift;

/// A triangle, or two on one plane, as seen from a body.
#[derive(Clone, Copy, Debug)]
struct Front {
    /// Points to the side on which contacts count.
    normal: Vec3,
    /// How far it is from the origin, along the normal.
    distance: f32,
    /// For each edge, the direction away from the middle, and how far the edge is from the origin.
    edges: [(Vec3, f32); 4],
}

/// The corners of a side that are over a [`Front`].
#[derive(Clone, Copy, Debug)]
struct Over {
    /// Their places on the side.
    corners: [u8; super::solid::MOST_CORNERS],
    count: usize,
    /// The place of the one that is the nearest to the front, among these corners.
    nearest: usize,
    /// How far the nearest corner that is not over it is away from it.
    missed: f32,
}

/// A point that touched the front, which the corner of a side belongs to.
pub type Mark = u8;

impl Front {
    fn new(plate: &Solid, piece: &Piece, first: &Piece) -> Option<Self> {
        let place = piece.place.seen_from(&first.place);
        let corner = |at: usize| plate.points.get(at).or(plate.points.first()).map(|&corner| place.point(corner));
        let [a, b, c, d] = [corner(0)?, corner(1)?, corner(2)?, corner(3)?];
        let normal = (b - a).cross(c - b).normalize_or_zero();
        let edges = [(a, b), (b, c), (c, d), (d, a)].map(|(from, to)| {
            let away = (to - from).cross(normal).normalize_or_zero();
            (away, away.dot(from))
        });
        Some(Self { normal, distance: normal.dot(a), edges })
    }

    /// How far a point is above it.
    fn above(&self, point: Vec3) -> f32 {
        self.normal.dot(point) - self.distance
    }

    /// The corners of a side that are over it now, or are after they moved by `way`.
    fn under(&self, corners: &[Vec3], way: Vec3) -> Over {
        let mut over = Over { corners: [0; super::solid::MOST_CORNERS], count: 0, nearest: 0, missed: f32::INFINITY };
        let mut lowest = f32::INFINITY;
        for (at, &corner) in corners.iter().enumerate() {
            let height = self.above(corner);
            // What is higher or deeper may be a little farther out.
            let tolerance = height.abs() * 0.25 + f32::EPSILON;
            let beyond = self.edges.map(|(away, distance)| {
                let now = away.dot(corner) - distance;
                now.min(now + away.dot(way))
            });
            if beyond.iter().all(|&beyond| beyond < tolerance) {
                if height < lowest {
                    (lowest, over.nearest) = (height, over.count);
                }
                over.corners[over.count] = at as u8;
                over.count += 1;
            } else {
                over.missed = over.missed.min(beyond.into_iter().fold(f32::NEG_INFINITY, f32::max));
            }
        }
        over
    }
}

impl Touch {
    /// Looks where a solid touches a triangle inside of a surface, and remembers it.
    pub fn update_inside(&mut self, first: &Piece, second: &Piece, search: &Search) -> Option<Contact> {
        let front = Front::new(second.solid, second, first)?;
        let velocity = |piece: &Piece| piece.motion.map_or(Vec3::ZERO, |motion| motion.velocity);
        let to_first = first.place.rotation.transpose();
        let way = to_first * (velocity(first) - velocity(second)) * search.seconds;

        let turned = u16::from(first.drift.turned) + u16::from(second.drift.turned);
        let known = self.surface.as_ref().and_then(Surface::side);
        let mut nearest = (Vec3::ZERO, f32::NEG_INFINITY);
        let is_new = self.surface.is_none();
        let turn = self.surface.as_ref().map_or(0, |surface| surface.turn_after(turned));
        let normal = first.place.rotation * front.normal;
        let face = match known.filter(|_| turn > 0) {
            Some(face) => {
                if let Some(surface) = &mut self.surface {
                    surface.set_turn(turn);
                }
                face
            }
            None => {
                let (face, turn, point) = self.look_inside(&front, first, second)?;
                nearest = point;
                self.surface.get_or_insert_with(|| Surface::new(normal)).set_turn(turn);
                face
            }
        };
        let polygon = first.solid.polygon(Face::Side(face));
        let over = front.under(polygon.corners(), way);
        if over.count == 0 {
            self.slack = Drift::steps(over.missed);
            self.surface = None;
            return None;
        }
        let surface = self.surface.as_mut()?;
        let (picked, start) = surface.pick_inside(&front, polygon.corners(), polygon.normal, &over);
        let is_new_side = known != Some(face);
        surface.note_choice(over.count > Overlap::MOST);
        surface.take_inside(face, &picked, start, is_new_side);

        let radii = first.solid.radius + second.solid.radius;
        let mut points = [Point::default(); Overlap::MOST];
        for (point, &corner) in points.iter_mut().zip(picked.corners()) {
            let corner = polygon.corners()[usize::from(corner)];
            let height = front.above(corner);
            let position = first.place.point(corner - front.normal * (height - second.solid.radius));
            *point = Point { position, distance: height - radii };
        }
        let mut contact = Contact::new(normal, points, picked.corners().len());
        contact.nearest = nearest;
        contact.plate = Some(Plate { normal, corners: 0 });
        contact.is_new = is_new;
        contact.is_new_side = is_new_side || is_new;
        surface.contact = contact;
        Some(contact)
    }

    /// Finds the side of a solid that is the nearest to a front, by how much both may turn until it is another one, and the
    /// nearest point in the world with its distance. There is none if both are too far apart, or if the solid is behind it.
    fn look_inside(&mut self, front: &Front, first: &Piece, second: &Piece) -> Option<(u16, u8, (Vec3, f32))> {
        /// How deep a point is at least taken to be, so that the side is found on which it lies.
        const DEPTH: f32 = 0.001;

        let radii = first.solid.radius + second.solid.radius;
        let reach = Drift::meters(f32::from(first.drift.reach) + f32::from(second.drift.reach));
        let limit = reach + radii;
        let lowest = first.solid.farthest(-front.normal);
        let (distance, highest) = (front.above(lowest), front.above(first.solid.farthest(front.normal)));
        // Two thirds of it may be behind.
        let middle = highest + distance * 2.0;
        if distance > limit || middle < 0.0 {
            self.slack = Drift::steps((distance - limit).max(-middle));
            self.surface = None;
            return None;
        }
        self.slack = 0;
        let inside = lowest - front.normal * (DEPTH - distance.min(0.0) + first.solid.radius);
        let face = first.solid.side_beyond(inside);
        let side = &first.solid.sides[usize::from(face)];
        let turned = (side.normal.cross(front.normal).length() * ANGLE_STEPS) as i32;
        let part = i32::from(side.spread >> 2);
        let turn = part.max(i32::from(side.spread) - turned) + part;
        let point = first.place.point(lowest - front.normal * distance);
        Some((face, turn.min(u8::MAX.into()) as u8, (point, distance)))
    }
}

impl Surface {
    /// The corners of a side that become points, if more are over a triangle than there can be, and the one that the next
    /// step begins with.
    fn pick_inside(&self, front: &Front, corners: &[Vec3], normal: Vec3, over: &Over) -> (Picked, Option<Mark>) {
        let mut all = over.corners;
        let all = &mut all[..over.count];
        let mut picked = Picked::default();
        if all.len() <= Overlap::MOST {
            let start = (all.len() == Overlap::MOST).then(|| all[over.nearest]);
            all.iter().for_each(|&corner| picked.push(corner));
            return (picked, start);
        }
        let corner = |at: u8| corners[usize::from(at)];
        let height = |at: u8| front.above(corner(at));
        let start = all[over.nearest];
        // The old ones stay as long as they are all there, and the one that was the nearest still is about that.
        if let Some(old) = self.start()
            && self.marks().iter().all(|mark| all.contains(mark))
            && height(old) < height(start) + ACCURACY
        {
            let mut marks = [0; Overlap::MOST];
            marks.copy_from_slice(self.marks());
            marks.sort_unstable();
            marks.iter().for_each(|&mark| picked.push(mark));
            return (picked, Some(old));
        }
        all.swap(0, over.nearest);
        let away = |at: u8| corner(at).distance_squared(corner(start));
        let first_best = |value: &dyn Fn(u8) -> f32, all: &[u8]| {
            (0..all.len()).reduce(|best, at| if value(all[at]) > value(all[best]) { at } else { best })
        };
        if let Some(farthest) = first_best(&away, &all[1..]) {
            all.swap(1, farthest + 1);
        }
        let across = (corner(all[1]) - corner(start)).cross(normal);
        let aside = |at: u8| (corner(at) - corner(start)).dot(across) / (height(at) - height(start) + ACCURACY);
        picked.push(start);
        picked.push(all[1]);
        for sign in [-1.0, 1.0] {
            if let Some(best) = first_best(&|at| aside(at) * sign, &all[2..]) {
                picked.push(all[best + 2]);
            }
        }
        (picked, Some(start))
    }

    /// Takes the points on a side, with what is remembered of those that were there before.
    fn take_inside(&mut self, face: u16, picked: &Picked, start: Option<Mark>, is_new_side: bool) {
        let (old, count) = (self.points, self.marks().len());
        let mut marks = [0; Overlap::MOST];
        marks[..count].copy_from_slice(self.marks());
        // The original numbers the old points by their corners and not by their order.
        marks[..count].sort_unstable();
        let mut points = [PointMemory::default(); Overlap::MOST];
        for (at, (point, corner)) in points.iter_mut().zip(picked.corners()).enumerate() {
            if is_new_side {
                // Another side takes over how hard each point pushed, but not the distances.
                point.impulse = if at < count { old[at].impulse } else { 0.0 };
            } else if let Some(known) = marks[..count].iter().position(|mark| mark == corner) {
                *point = old[known];
            }
        }
        self.set_side(face, picked, start, points);
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;
    use crate::{METER, Shape, engine::body::Place};

    /// A block whose sides are two meters long, over the middle of a triangle.
    fn touch(height: f32, place: Vec3) -> Option<Contact> {
        let block = Solid::new(&Shape::block(Vec3::ONE * METER), 1.0).unwrap();
        let plate =
            Solid::plate(&[Vec3::new(-9.0, -9.0, 0.0), Vec3::new(9.0, -9.0, 0.0), Vec3::new(0.0, 9.0, 0.0)], 0.0);
        let drift = Drift { reach: Drift::steps(0.05), ..Drift::default() };
        let piece = |solid, position| Piece {
            solid,
            place: Place { rotation: Mat3::IDENTITY, position },
            motion: None,
            drift,
            reach: 1.0,
        };
        let search = Search { seconds: 0.01, tolerance: 0.05, linear_only: false, looks_again: false };
        Touch::default().update_inside(
            &piece(&block, place + Vec3::Z * (1.0 + height)),
            &piece(&plate, Vec3::ZERO),
            &search,
        )
    }

    #[test]
    fn corners_over_a_triangle_touch_it() {
        let contact = touch(-0.01, Vec3::ZERO).unwrap();
        assert_eq!((contact.normal, contact.points().len()), (Vec3::Z, 4));
        for point in contact.points() {
            assert!((point.distance + 0.01).abs() < 1e-5 && point.position.z.abs() < 1e-5, "{point:?}");
        }
        // Half of the block is beyond the edge.
        assert_eq!(touch(0.0, Vec3::new(0.0, -9.0, 0.0)).unwrap().points().len(), 2);
        assert_eq!(touch(0.0, Vec3::new(0.0, -11.0, 0.0)), None);
        assert_eq!(touch(0.2, Vec3::ZERO), None);
    }

    #[test]
    fn what_is_mostly_behind_a_triangle_does_not_touch_it() {
        assert!(touch(-0.6, Vec3::ZERO).is_some());
        assert_eq!(touch(-0.7, Vec3::ZERO), None);
    }
}
