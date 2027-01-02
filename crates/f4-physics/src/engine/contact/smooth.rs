//! Makes the edges between triangles smooth for things that must not catch on them: people with real bodies, and what is
//! thrown.
//!
//! Where somebody walks over a floor of many triangles, they also touch the edge of the next one from the side, and would be
//! stopped there. So the direction of such a contact is taken from what touches better beside it, or from what the body would
//! meet on its way.

use glam::Vec3;

use super::touch::{Contact, Piece};
use crate::distance::{self, Start};

/// Who comes together more slowly than this does not meet anything on the way, in meters a second.
const SLOW: f32 = 1.0 / 15.0;

/// Which part of the room at an edge has to be left if both only come together on their way.
const AHEAD: f32 = 0.5;

/// A contact of a piece with another one that is near it.
pub(super) struct Meeting<'a> {
    pub second: Piece<'a>,
    pub contact: &'a mut Contact,
    /// How many corners of the second piece were the nearest: 1 for a corner, 2 for an edge and 3 for a side.
    pub corners: usize,
}

/// How contacts are made smooth.
#[derive(Clone, Copy, Debug)]
pub(super) struct Smoothing {
    /// How long a step is, in seconds.
    pub seconds: f32,
    /// How much room there may be at an edge, in meters.
    pub tolerance: f32,
}

/// How a piece moves, seen from the other one.
struct Motion {
    direction: Vec3,
    speed: f32,
    /// How far it can come until the next step, with the half of its size along the way.
    longest: f32,
    /// How much room there may be at an edge.
    tolerance: f32,
}

/// What is known of a contact while it is compared with the others.
struct Side {
    /// Its place among the meetings.
    place: usize,
    /// The direction that it gets.
    normal: Vec3,
    /// That of the triangle, if it is one.
    plate: Option<Vec3>,
    corners: usize,
    /// The nearest point.
    point: Vec3,
    /// The place of the one that it took its direction from.
    master: Option<usize>,
    /// What comes first has less. All whole sides come before everything else.
    rank: f32,
}

/// What comes of looking along the way of a piece.
enum Ahead {
    /// It meets the other one in this direction.
    Meets(Vec3),
    /// It does not come so far.
    TooFar,
    /// Nothing can be said.
    Unknown,
}

/// Makes the edges smooth between all that one piece touches of another body.
pub(super) fn smooth(first: &Piece, meetings: &mut [Meeting], smoothing: Smoothing) {
    let Some(second) = meetings.first().map(|meeting| meeting.second) else { return };
    let motion = Motion::new(first, &second, smoothing);
    let mut sides: Vec<_> =
        meetings.iter().enumerate().map(|(place, meeting)| Side::new(place, meeting, smoothing.tolerance)).collect();
    sides.sort_by(|one, other| one.rank.total_cmp(&other.rank));
    let whole = sides.iter().filter(|side| side.corners == 3).count();

    for index in 0..sides.len() {
        if let (Some(motion), None) = (&motion, sides[index].master)
            && follow(first, &mut meetings[sides[index].place], &mut sides[index], motion)
        {
            continue;
        }
        let (before, after) = sides.split_at_mut((index + 1).max(whole));
        before[index].lead(index, after, smoothing.tolerance);
    }
    for Side { place, normal, .. } in sides {
        let contact = &mut meetings[place].contact;
        if contact.normal != normal {
            contact.turn_to(normal, first.solid.radius);
        }
    }
}

/// The same for two bodies that are one solid each. There is nothing beside them from which they could learn.
pub(super) fn smooth_alone(first: &Piece, meeting: &mut Meeting, smoothing: Smoothing) {
    let Some(motion) = Motion::new(first, &meeting.second, smoothing) else { return };
    let distance = meeting.contact.distance();
    if let Ahead::Meets(normal) = motion.ahead(first, meeting, smoothing.tolerance) {
        meeting.contact.turn_to(normal, first.solid.radius);
    }
    meeting.contact.is_ahead = distance > smoothing.tolerance * AHEAD;
}

/// Gives a contact the direction of what the piece meets on its way. Returns whether others cannot learn from it.
fn follow(first: &Piece, meeting: &mut Meeting, side: &mut Side, motion: &Motion) -> bool {
    /// How near a direction is to that of a triangle if it counts as the same, as a cosine.
    const SAME: f32 = 1.0 - 1.0 / 15.0;

    let distance = meeting.contact.distance();
    let has_room = distance > motion.tolerance * 0.25;
    let tolerance = if side.plate.is_some() { f32::EPSILON } else { motion.tolerance };
    match motion.ahead(first, meeting, tolerance) {
        Ahead::Meets(normal) => {
            let is_on_side = side.plate.is_some_and(|plate| normal.dot(plate) > SAME);
            if !has_room && !is_on_side {
                return false;
            }
            side.normal = normal;
            meeting.contact.is_ahead |= distance > motion.tolerance * AHEAD;
            meeting.contact.is_ahead || !is_on_side
        }
        Ahead::TooFar if has_room => {
            meeting.contact.is_ahead = true;
            true
        }
        Ahead::TooFar | Ahead::Unknown => false,
    }
}

impl Side {
    fn new(place: usize, meeting: &Meeting, tolerance: f32) -> Self {
        /// What points the same way as its triangle, as a cosine.
        const SAME: f32 = 1.0 - 1.0 / 255.0;

        let contact = &*meeting.contact;
        let plate = contact.plate.map(|plate| plate.normal);
        let along = plate.map_or(0.0, |plate| contact.normal.dot(plate));
        let (normal, corners) = match plate {
            Some(plate) if along > SAME => (plate, 3),
            _ if meeting.corners == 3 && along < 0.0 => (contact.normal, 0),
            _ => (contact.normal, meeting.corners),
        };
        let (point, distance) = contact.nearest;
        let rank = if corners == 3 { f32::NEG_INFINITY } else { distance - tolerance / 7.0 * along };
        Self { place, normal, plate, corners, point, master: None, rank }
    }

    /// Gives its direction to those of `others` that are beside it, where that fits better.
    fn lead(&self, index: usize, others: &mut [Self], tolerance: f32) {
        let limit = self.point.dot(self.normal) + tolerance;
        let own_plate = self.plate.unwrap_or(Vec3::ZERO);
        for other in others.iter_mut().filter(|other| other.master.is_none()) {
            let Some(plate) = other.plate else { continue };
            if self.normal.dot(other.point) > limit || !other.is_beside(plate, own_plate) {
                continue;
            }
            other.master = Some(index);
            let (own, of_plate) = (self.normal.dot(other.normal), self.normal.dot(plate));
            if own > plate.dot(other.normal) {
                other.normal = self.normal;
            } else if of_plate > own {
                other.normal = plate;
            }
        }
    }

    /// Whether another triangle can be the neighbor at the edge or the corner that is the nearest.
    fn is_beside(&self, plate: Vec3, other: Vec3) -> bool {
        match self.corners {
            1 => plate.dot(other).powi(2) >= 0.5,
            2 => plate.cross(self.normal).dot(other).powi(2) <= 1.0 / 255.0,
            _ => true,
        }
    }
}

impl Motion {
    /// There is none if both hardly move.
    fn new(first: &Piece, second: &Piece, Smoothing { seconds, tolerance }: Smoothing) -> Option<Self> {
        let velocity = |piece: &Piece| piece.motion.map_or(Vec3::ZERO, |motion| motion.velocity);
        let way = velocity(first) - velocity(second);
        let speed = way.length();
        if speed < SLOW {
            return None;
        }
        let direction = way / speed;
        let in_first = first.place.rotation.transpose() * direction;
        let along = first.solid.points.iter().map(|point| point.dot(in_first));
        let (least, most) =
            along.fold((f32::INFINITY, f32::NEG_INFINITY), |(least, most), at| (least.min(at), most.max(at)));
        let longest = (most - least) * 0.5 + seconds * speed + tolerance + first.solid.radius;
        Some(Self { direction, speed, longest, tolerance })
    }

    /// Looks where the piece meets the other one if it goes on.
    fn ahead(&self, first: &Piece, meeting: &Meeting, tolerance: f32) -> Ahead {
        /// The original looks at most so often.
        const MOST_LOOKS: usize = 6;

        let (old, distance) = (meeting.contact.normal, meeting.contact.nearest.1);
        let coming = |normal: Vec3| -self.direction.dot(normal);
        if distance < -tolerance || coming(old) * self.speed < SLOW {
            return Ahead::Unknown;
        }
        if distance / coming(old) + tolerance > self.longest {
            return Ahead::TooFar;
        }
        let radii = first.solid.radius + meeting.second.solid.radius;
        // How much deeper than their radii both may come before that counts as a meeting.
        let depth = (tolerance - (radii - distance).max(0.0) - radii).max(0.0);
        let radii = (radii - depth).max(0.0);

        let place = meeting.second.place.seen_from(&first.place);
        let to_first = first.place.rotation.transpose();
        let (mut normal, mut gone, mut left) = (old, 0.0, distance - radii);
        let mut looks = 0;
        while looks < MOST_LOOKS && coming(normal) * self.speed >= SLOW {
            gone = (gone + depth + left / coming(normal)).min(self.longest);
            let moved = to_first * self.direction * gone;
            let points: Vec<_> = meeting.second.solid.points.iter().map(|&point| place.point(point) - moved).collect();
            let closest = distance::between(&first.solid.points, &points, &mut Start::default());
            looks += 1;
            normal = first.place.rotation * -closest.normal;
            let now = closest.distance - radii;
            if now <= 0.0 || now > left || gone >= self.longest {
                break;
            }
            left = now;
        }
        if looks == 0 { Ahead::Unknown } else { Ahead::Meets(self.against(normal, old)) }
    }

    /// A direction that does not let the piece go on faster than it does. `instead` is taken if nothing is left of it.
    fn against(&self, normal: Vec3, instead: Vec3) -> Vec3 {
        /// The square of a length that is nothing.
        const NOTHING: f32 = 0.001;

        let along = normal.dot(self.direction);
        if along <= 0.0 {
            return normal;
        }
        let normal = normal - self.direction * along;
        if normal.length_squared() < NOTHING { instead } else { normal.normalize() }
    }
}
