//! Where two solid pieces touch, with what is remembered of that from step to step.

use glam::Vec3;

use super::{
    nearest::{self, Nearest},
    overlap::{Overlap, Picked},
    solid::{ANGLE_STEPS, Face, Kind, Solid},
};
use crate::{
    distance,
    engine::{
        body::{Drift, Place},
        motion::Motion,
        packed::PackedDirection,
        solver::Memory,
    },
};

/// How exact the distances of contacts are, in meters. Points within it count as equally near.
pub const ACCURACY: f32 = 0.005;

/// A solid piece of a body, as contacts see it.
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    /// Its shape.
    pub solid: &'a Solid,
    /// Where it is.
    pub place: Place,
    /// What moves its body.
    pub motion: Option<&'a Motion>,
    /// How far its body has moved and turned, and how far it can come in the next step.
    pub drift: Drift,
    /// How far its body reaches from its center.
    pub reach: f32,
}

/// How contacts of two pieces are looked for.
#[derive(Clone, Copy, Debug)]
pub struct Search {
    /// How long the step is, in seconds.
    pub seconds: f32,
    /// How far around each body things are noticed, in meters. Both share it.
    pub tolerance: f32,
    /// Whether a contact is left out if the nearest points do not come together in this step.
    pub linear_only: bool,
    /// Whether the sides that touch are always looked for anew.
    pub looks_again: bool,
}

/// What is known about two pieces from the last step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touch {
    /// How far both together may still move until they have to be looked at again, in steps of [`Drift::moved`].
    pub slack: u16,
    /// How they touch, if they do.
    pub surface: Option<Surface>,
    /// Where they were the nearest when somebody looked.
    start: nearest::Start,
    /// The same if they were in each other.
    inside: distance::Start,
}

/// How two pieces touch each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    /// The sides that lie on each other. Something round has none.
    faces: Option<[Face; 2]>,
    /// The corner of the first one that was the nearest to a triangle inside of a surface, if there are four points.
    start: Option<u8>,
    /// From the second to the first, in the world.
    normal: PackedDirection,
    /// By how much both together may still turn until the sides are looked for anew, in steps of [`Drift::turned`].
    turn: u8,
    /// The same for taking the contact as it is.
    kept_turn: u8,
    /// How far both together may still move until the contact is worked out anew. It is 0 if that is not known yet.
    kept_way: u16,
    /// The places of the points among the corners that both sides have in common. Those without a point repeat the first.
    corners: [u8; Overlap::MOST],
    /// How many points there are.
    count: usize,
    /// What the solver remembers of each point.
    pub points: [PointMemory; Overlap::MOST],
    /// Whether nothing slid in the last step, as the solver says. As long as that is so, the contact can stay however far
    /// both move together.
    pub sticks: bool,
    /// What else the solver remembers.
    pub memory: Memory,
    /// The contact as it was last worked out.
    pub contact: Contact,
}

/// What the solver remembers of a point of a contact.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointMemory {
    /// How hard the two were pushed apart there.
    pub impulse: f32,
    /// What is added to the distance, so that a point that takes the place of others does not push at once.
    pub offset: f32,
    /// What distance was left for the solver in the last step.
    pub last: f32,
}

/// Which corner of which sides a point of a contact is. The same corner has the same mark in the next step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The sides that touch. Something round has none.
    pub faces: Option<[Face; 2]>,
    /// Its place among the corners that both have in common.
    pub corner: u8,
}

/// Points at which two pieces touch, in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// The direction from the second to the first.
    pub normal: Vec3,
    /// The points, on the surface of the second one.
    points: [Point; Overlap::MOST],
    count: usize,
    /// The point that is the nearest, and how far both are apart there. The distance does not count their radii if it was
    /// looked for in this step.
    pub nearest: (Vec3, f32),
    /// The side of a triangle that the second one is, if it is one.
    pub plate: Option<Plate>,
    /// Whether they did not touch in the last step.
    pub is_new: bool,
    /// Whether other sides touch than in the last step.
    pub is_new_side: bool,
}

/// A point at which two pieces touch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Where it is, in meters.
    pub position: Vec3,
    /// How far the surfaces are apart there. It is negative if they are in each other.
    pub distance: f32,
}

/// A triangle, or two that are about on one plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    /// Points away from its front, in the world.
    pub normal: Vec3,
    /// How many corners it has.
    pub corners: u8,
}

/// The nearest points of two pieces, as they are in this step.
#[derive(Clone, Copy, Debug)]
struct Closest {
    /// From the second to the first, in the first one.
    normal: Vec3,
    /// The point of the first one without its radius, in the first one.
    point: Vec3,
    /// How far both are apart without their radii.
    distance: f32,
}

impl Contact {
    /// A contact at some points.
    pub(super) fn new(normal: Vec3, points: [Point; Overlap::MOST], count: usize) -> Self {
        let nearest = (Vec3::ZERO, f32::NEG_INFINITY);
        Self { normal, points, count, nearest, plate: None, is_new: true, is_new_side: true }
    }

    /// A contact of two capsules.
    pub(super) fn of_capsules(normal: Vec3, points: impl Iterator<Item = Point>, is_new: bool) -> Self {
        let mut all = [Point::default(); Overlap::MOST];
        let count = points.zip(&mut all).map(|(point, place)| *place = point).count();
        Self { is_new, is_new_side: is_new, ..Self::new(normal, all, count) }
    }

    /// The points.
    pub fn points(&self) -> &[Point] {
        &self.points[..self.count]
    }

    /// How far the surfaces are apart where they are the nearest.
    pub fn distance(&self) -> f32 {
        self.points().iter().map(|point| point.distance).fold(f32::INFINITY, f32::min)
    }
}

impl Touch {
    /// A touch of which all is known.
    pub(super) fn of(surface: Surface) -> Self {
        Self { surface: Some(surface), ..Self::default() }
    }

    /// Looks where two pieces touch, and remembers it. What is left from the last step saves work.
    pub fn update(&mut self, first: &Piece, second: &Piece, search: &Search) -> Option<Contact> {
        let is_round = [first, second].iter().any(|piece| piece.solid.kind == Kind::Ball);
        let known = self.surface.as_ref().and_then(|surface| surface.faces);
        if let (Some(faces), Some(surface)) = (known, &mut self.surface)
            && !search.looks_again
        {
            let turned = u16::from(first.drift.turned) + u16::from(second.drift.turned);
            surface.turn = u16::from(surface.turn).saturating_sub(turned) as u8;
            if surface.turn > 0 {
                let normal = surface.normal.get();
                let in_first = first.place.rotation.transpose() * normal;
                if let Some(contact) = surface.overlap(first, second, faces, [normal, in_first], None) {
                    return Some(contact);
                }
            }
        }
        let Some(closest) = self.look(first, second, search) else {
            self.surface = None;
            return None;
        };
        let normal = first.place.rotation * closest.normal;
        let is_new = self.surface.is_none();
        let surface = self.surface.get_or_insert_with(|| Surface::new(normal));
        surface.normal = PackedDirection::new(normal);
        if !is_round {
            let nearest = surface.find_faces(first, second, &closest, known);
            let (normals, looked_for) = ([normal, closest.normal], Some((nearest.1, closest.distance)));
            if let Some(mut contact) = surface.overlap(first, second, nearest.0, normals, looked_for) {
                contact.is_new = is_new;
                contact.is_new_side |= is_new;
                surface.contact = contact;
                return Some(contact);
            }
            // The sides do not lie over each other at all. They are looked for again in the next step.
            surface.faces = None;
            surface.turn = 0;
        }
        let contact = surface.single(first, second, normal, &closest, is_new);
        Some(contact)
    }

    /// Finds the nearest points, unless the pieces are too far apart to touch in the next step.
    fn look(&mut self, first: &Piece, second: &Piece, search: &Search) -> Option<Closest> {
        let relative = second.place.seen_from(&first.place);
        let radii = first.solid.radius + second.solid.radius;
        let way = f32::from(first.drift.reach) + f32::from(second.drift.reach);
        let limit = Drift::meters(way) + radii;
        let pieces = [&first.solid.points[..], &second.solid.points[..]];
        let (normal, on_first, distance) = match nearest::search(pieces, &relative, limit, &mut self.start) {
            Nearest::Apart { normal, point, distance } => (normal, point, distance),
            Nearest::TooFar(distance) => {
                self.slack = Drift::steps(distance - limit);
                return None;
            }
            Nearest::Inside => {
                let moved: Vec<_> = second.solid.points.iter().map(|&point| relative.point(point)).collect();
                let closest = distance::between(&first.solid.points, &moved, &mut self.inside);
                (-closest.normal, closest.point, closest.distance)
            }
        };
        if distance >= limit {
            self.slack = Drift::steps(distance - limit);
            return None;
        }
        self.slack = 0;
        if search.linear_only && distance > search.tolerance + radii {
            let point = first.place.point(on_first);
            let velocity = |piece: &Piece| piece.motion.map_or(Vec3::ZERO, |motion| motion.velocity_at(point));
            let approach = (velocity(second) - velocity(first)).dot(first.place.rotation * normal);
            if distance > (approach * search.seconds).max(0.0) + search.tolerance + radii {
                return None;
            }
        }
        Some(Closest { normal, point: on_first, distance })
    }

    /// Whether the contact of the last step can stay as it is, and if so, that contact.
    ///
    /// `thresholds` is how far each body may move for that, in meters.
    pub fn keep(&mut self, first: &Piece, second: &Piece, search: &Search, thresholds: [f32; 2]) -> Option<Contact> {
        let surface = self.surface.as_mut()?;
        let turned = u16::from(first.drift.turned) + u16::from(second.drift.turned);
        let turn = u16::from(surface.turn.min(surface.kept_turn)).saturating_sub(turned) as u8;
        if turn == 0 {
            surface.kept_way = 0;
            return None;
        }
        if !surface.sticks {
            let velocity = |piece: &Piece| piece.motion.map_or(Vec3::ZERO, |motion| motion.last_velocity);
            let way = Drift::steps((velocity(first) - velocity(second)).length() * search.seconds);
            if surface.kept_way == 0 {
                surface.kept_way = Drift::steps(thresholds[0].min(thresholds[1]));
            }
            surface.kept_way = surface.kept_way.saturating_sub(way).saturating_sub(1);
            if surface.kept_way == 0 {
                return None;
            }
        }
        surface.turn = turn;
        Some(Contact { is_new: false, is_new_side: false, ..surface.contact })
    }
}

impl Touch {
    /// The contact of the last step as it is, after both moved a little.
    pub fn stay(&mut self, first: &Piece, second: &Piece) -> Option<Contact> {
        let moved = first.drift.moved.saturating_add(second.drift.moved);
        self.slack = self.slack.saturating_sub(moved);
        let surface = self.surface.as_mut()?;
        let turned = u16::from(first.drift.turned) + u16::from(second.drift.turned);
        surface.turn = u16::from(surface.turn).saturating_sub(turned) as u8;
        Some(Contact { is_new: false, is_new_side: false, ..surface.contact })
    }

    /// By how much both may turn until the contact has to be worked out anew, if they touch.
    pub fn turn_left(&self) -> Option<u8> {
        self.surface.as_ref().map(|surface| surface.turn.min(surface.kept_turn))
    }

    /// Says that the contact cannot stay as it is in the next step.
    pub fn drop_contact(&mut self) {
        if let Some(surface) = &mut self.surface {
            surface.kept_way = 0;
        }
    }
}

impl Surface {
    pub(super) fn new(normal: Vec3) -> Self {
        let contact = Contact::new(normal, [Point::default(); Overlap::MOST], 0);
        Self {
            faces: None,
            start: None,
            normal: PackedDirection::new(normal),
            turn: 0,
            kept_turn: 0,
            kept_way: 0,
            corners: [0; Overlap::MOST],
            count: 0,
            points: [PointMemory::default(); Overlap::MOST],
            sticks: false,
            memory: Memory::default(),
            contact,
        }
    }

    /// Takes the points of two capsules, each with its mark and what the solver remembers of it.
    pub(super) fn set_ends(&mut self, contact: Contact, points: &[(u8, PointMemory)]) {
        for (place, &(mark, memory)) in points.iter().enumerate().take(Overlap::MOST) {
            self.corners[place] = mark;
            self.points[place] = memory;
        }
        self.normal = PackedDirection::new(contact.normal);
        self.count = contact.count;
        self.contact = contact;
    }

    /// The side of the first one that touches.
    pub(super) fn side(&self) -> Option<u16> {
        match self.faces?[0] {
            Face::Side(side) => Some(side),
            Face::Corners(_) => None,
        }
    }

    /// By how much both may still turn after they have turned.
    pub(super) fn turn_after(&self, turned: u16) -> u8 {
        u16::from(self.turn).saturating_sub(turned) as u8
    }

    pub(super) fn set_turn(&mut self, turn: u8) {
        self.turn = turn;
    }

    /// Notes whether the side had more corners over a triangle than there are points.
    pub(super) fn note_choice(&mut self, had_more: bool) {
        self.kept_turn = if had_more { MANY_TURN } else { FEW_TURN };
    }

    /// The corner that was the nearest to a triangle inside of a surface, if there were four points.
    pub(super) fn start(&self) -> Option<u8> {
        self.start
    }

    /// Which corner each point is.
    pub fn point_marks(&self) -> [Option<Mark>; Overlap::MOST] {
        let mut marks = [None; Overlap::MOST];
        for (mark, &corner) in marks.iter_mut().zip(self.marks()) {
            *mark = Some(Mark { faces: self.faces, corner });
        }
        marks
    }

    /// The corners that became points.
    pub(super) fn marks(&self) -> &[u8] {
        &self.corners[..self.count]
    }

    /// Takes the points on a side of the first one that touches a triangle inside of a surface.
    pub(super) fn set_side(
        &mut self,
        side: u16,
        picked: &Picked,
        start: Option<u8>,
        points: [PointMemory; Overlap::MOST],
    ) {
        self.faces = Some([Face::Side(side), Face::Side(0)]);
        self.start = start;
        self.take(picked);
        self.points = points;
    }

    /// Finds the sides that touch, and returns the nearest point of the second piece in the world with them.
    fn find_faces(
        &mut self,
        first: &Piece,
        second: &Piece,
        closest: &Closest,
        known: Option<[Face; 2]>,
    ) -> ([Face; 2], Vec3) {
        let on_second = first.place.point(closest.point - closest.normal * closest.distance);
        let normal = first.place.rotation * closest.normal;
        let normal_in_second = second.place.rotation.transpose() * normal;
        let [known_first, known_second] = known.map_or([None; 2], |faces| faces.map(Some));
        let (one, one_spread) = first.solid.touching(-closest.normal, closest.point, known_first);
        let (other, other_spread) =
            second.solid.touching(normal_in_second, second.place.local(on_second), known_second);
        self.turn = turn_left(
            (one_spread, first.solid.polygon(one).normal, closest.normal),
            (other_spread, second.solid.polygon(other).normal, normal_in_second),
        );
        ([one, other], on_second)
    }

    /// Works out the contact from two sides that lie over each other. There is none if they do not, or if other sides may
    /// be nearer.
    ///
    /// `normals` points from the second to the first, in the world and in the first one. `looked_for` is the nearest point
    /// and its distance, if the sides were looked for in this step.
    fn overlap(
        &mut self,
        first: &Piece,
        second: &Piece,
        faces: [Face; 2],
        [normal, normal_in_first]: [Vec3; 2],
        looked_for: Option<(Vec3, f32)>,
    ) -> Option<Contact> {
        let [one, other] = [first.solid.polygon(faces[0]), second.solid.polygon(faces[1])];
        let overlap = Overlap::new(&one, &other, &second.place.seen_from(&first.place), normal_in_first);

        let has_other_faces = self.faces != Some(faces);
        let mut offsets = None;
        if has_other_faces {
            let picked = overlap.pick(ACCURACY);
            self.kept_turn = kept_turn(&overlap);
            offsets = Some(self.begin_side(&picked));
        } else {
            let closest = overlap.closest();
            if looked_for.is_none() && ACCURACY + overlap.nearest < closest {
                return None;
            }
            if self.still_fits(&overlap, closest) {
                self.put_loaded_first();
            } else {
                let picked = overlap.pick(ACCURACY);
                self.kept_turn = kept_turn(&overlap);
                self.match_points(&overlap, picked, first.reach.min(second.reach));
            }
        }
        self.faces = Some(faces);
        if self.count == 0 {
            return None;
        }

        let radii = first.solid.radius + second.solid.radius;
        let mut points = [Point::default(); Overlap::MOST];
        for (point, &corner) in points.iter_mut().zip(&self.corners) {
            let place = overlap.point(corner) + normal_in_first * second.solid.radius;
            *point = Point { position: first.place.point(place), distance: overlap.distance(corner) - radii };
        }
        if let Some((offset, least)) = offsets {
            for (memory, point) in self.points.iter_mut().zip(&points) {
                (memory.offset, memory.last) = (offset, (point.distance - offset).max(least));
            }
        }
        let lowest =
            points.iter().copied().reduce(|one, other| if other.distance < one.distance { other } else { one });
        let lowest = lowest.map_or((Vec3::ZERO, 0.0), |point| (point.position, point.distance));
        self.contact = Contact {
            normal,
            points,
            count: self.count,
            nearest: looked_for.unwrap_or(lowest),
            plate: second.plate(),
            is_new: false,
            is_new_side: has_other_faces,
        };
        Some(self.contact)
    }

    /// Takes the first points on another side. What the old ones pushed is spread over them.
    ///
    /// Returns what goes into their memory: the offset, and the least distance that was left.
    fn begin_side(&mut self, picked: &Picked) -> (f32, f32) {
        let old = &self.points[..self.count];
        let total: f32 = old.iter().map(|point| point.impulse).sum();
        let deepest = old.iter().fold(None::<&PointMemory>, |deepest, point| {
            let least = deepest.map_or(0.0, |deepest| deepest.last);
            if point.last < least { Some(point) } else { deepest }
        });
        let deepest = deepest.or(old.first()).copied().unwrap_or_default();
        self.take(picked);
        self.points = [PointMemory::default(); Overlap::MOST];
        for point in &mut self.points[..self.count] {
            point.impulse = total / self.count as f32;
        }
        (deepest.offset, deepest.last)
    }

    /// Takes some corners for the points.
    fn take(&mut self, picked: &Picked) {
        self.count = picked.corners().len();
        let first = picked.corners().first().copied().unwrap_or_default();
        self.corners = [first; Overlap::MOST];
        self.corners[..self.count].copy_from_slice(picked.corners());
    }

    /// Whether the points of the last step still stand for the whole. A corner that is gone is exchanged for its neighbor.
    fn still_fits(&mut self, overlap: &Overlap, closest: f32) -> bool {
        let old = self.corners;
        for corner in &mut self.corners {
            if overlap.corner(*corner).is_none() {
                let Some(instead) = overlap.instead_of(*corner) else { return false };
                *corner = instead;
            }
        }
        // The original looks at the distances of the old corners here, also of those that were exchanged.
        let nearest = old.iter().map(|&corner| overlap.distance(corner)).fold(f32::INFINITY, f32::min);
        nearest < closest + ACCURACY
    }

    /// Lets the solver begin with the points that pushed in the last step.
    ///
    /// The original takes the order the wrong way round if more than two have to move, so that another point comes first.
    /// It is kept, as the order changes what the solver does.
    fn put_loaded_first(&mut self) {
        let order = loaded_first(&self.points[..self.count]);
        let (points, corners) = (self.points, self.corners);
        for (old, &new) in order.iter().enumerate() {
            (self.points[new], self.corners[new]) = (points[old], corners[old]);
        }
    }

    /// Takes other points on the same sides, and keeps what is remembered of those that are still there or near.
    fn match_points(&mut self, overlap: &Overlap, mut picked: Picked, reach: f32) {
        /// How near a new point has to be to take the place of an old one, compared with the size of the smaller body.
        const NEAR: f32 = 1.0 / 15.0;

        let (old, old_corners) = (self.points, self.corners);
        let mut kept = Picked::default();
        let mut points = [PointMemory::default(); Overlap::MOST];
        for &index in &loaded_first(&old[..self.count])[..self.count] {
            let corner = old_corners[index];
            let same = picked.corners().iter().position(|&new| new == corner);
            let near = |&new: &u8| overlap.distance_between(corner, new) < (reach * NEAR).powi(2);
            let Some(at) = same.or_else(|| picked.corners().iter().position(near)) else { continue };
            points[kept.corners().len()] = old[index];
            kept.push(picked.swap_remove(at));
        }
        for &corner in picked.corners() {
            kept.push(corner);
        }
        self.take(&kept);
        self.points = points;
    }

    /// A contact in one point, for what is round or only touches with an edge.
    fn single(&mut self, first: &Piece, second: &Piece, normal: Vec3, closest: &Closest, is_new: bool) -> Contact {
        let radii = first.solid.radius + second.solid.radius;
        let on_second = closest.point - closest.normal * (closest.distance - second.solid.radius);
        let position = first.place.point(on_second);
        let point = Point { position, distance: closest.distance - radii };
        self.count = self.count.max(1);
        self.contact = Contact {
            normal,
            points: [point; Overlap::MOST],
            count: 1,
            nearest: (position, closest.distance),
            plate: second.plate(),
            is_new,
            is_new_side: is_new,
        };
        self.contact
    }
}

impl Piece<'_> {
    /// Where the front of a triangle points to. Only what comes from there touches it. Nothing else has a front.
    pub fn front(&self) -> Option<Vec3> {
        self.plate().map(|plate| plate.normal)
    }

    /// What a triangle is like in the world.
    fn plate(&self) -> Option<Plate> {
        let Kind::Plate = self.solid.kind else { return None };
        let normal = self.solid.sides.first()?.normal;
        Some(Plate { normal: self.place.rotation * normal, corners: self.solid.points.len() as u8 })
    }
}

/// The order in which points are taken: those that pushed in the last step come first.
///
/// The places behind the last point stay as they are.
fn loaded_first(points: &[PointMemory]) -> [usize; Overlap::MOST] {
    let mut order = [0, 1, 2, 3];
    order[..points.len()].sort_by_key(|&index| points[index].impulse <= 0.0);
    order
}

/// By how much two sides may turn until others may touch, in steps of [`Drift::turned`]. Each has its spread, its
/// normal, and the direction in which the other one is.
fn turn_left(first: (u8, Vec3, Vec3), second: (u8, Vec3, Vec3)) -> u8 {
    let left = |(spread, normal, direction): (u8, Vec3, Vec3)| {
        i32::from(spread) - (normal.cross(direction).length() * ANGLE_STEPS) as i32
    };
    let least = i32::from(first.0.min(second.0));
    // A part of it is given in any case, so that what lies on an edge is not looked at in each step.
    ((least + 3 + least.max(left(first).min(left(second)) * 4)) >> 2) as u8
}

/// By how much two sides may turn until their points are worked out anew. With more corners than points, it matters
/// sooner which ones are taken.
fn kept_turn(overlap: &Overlap) -> u8 {
    if overlap.count() > Overlap::MOST { MANY_TURN } else { FEW_TURN }
}

/// By how much two sides may turn that have no more corners in common than there are points.
const FEW_TURN: u8 = 51;
/// The same if they have more.
const MANY_TURN: u8 = 5;
