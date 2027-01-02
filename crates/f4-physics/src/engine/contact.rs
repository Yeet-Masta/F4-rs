//! Contacts of bodies that touch, with what is remembered of them from step to step.
//!
//! [`Contacts`] knows all pairs of bodies that are near each other, and where they touched. Each step adds the pairs that
//! came near, forgets those that are apart, and looks at the others. What did not move much is not looked at.
//!
//! # Order
//!
//! The solver takes contacts one after the other, so their order changes what comes out. It is as in the original:
//!
//! 1. Contacts between two bodies that move come first, and then those with what never moves.
//! 2. Of both, each [link](super::cells::Link) between two cells has its own, in the order of their cells. The solver works
//!    off the links in [rounds](super::cells::rounds).
//! 3. In a link, pairs that were known before come before those that are new in this step.
//! 4. Of each of the two, the pairs are in the order of their second body and then of their first one.
//! 5. Contacts of the same pair are in the order of their pieces.

mod near;
mod overlap;
mod pair;
pub mod pieces;
mod plate;
pub mod solid;
mod touch;

use std::{mem, sync::Arc};

pub use self::{
    pieces::{PieceKey, Seams},
    touch::{Contact, Mark, Plate, Point, PointMemory},
};

use self::{
    pair::{Output, Pair},
    pieces::{Pieces, digits},
    solid::Corners,
    touch::{Surface, Touch},
};
use super::{
    Engine,
    body::{Activity, Body},
    cells::Link,
    quality::{Care, Quality},
    touches::Touches,
};
use crate::{BodyKey, query::Hit, shape::Shape};

/// All pairs of bodies that are near each other.
#[derive(Clone, Debug, Default)]
pub struct Contacts {
    /// In the order of their bodies. At least one of each is awake.
    pairs: Vec<Pair>,
    /// Pairs of which both rest, in the same order.
    resting: Vec<Pair>,
    /// What touches in this step.
    pub(super) found: Vec<Found>,
    pieces: Pieces,
}

/// How two surfaces act on each other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grip {
    /// How much they hold on to each other. Of two materials, the lower one counts.
    pub friction: f32,
    /// How much of their speed they keep when they hit each other. Here the higher one counts.
    pub bounce: f32,
}

/// A contact between two bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// The bodies.
    pub bodies: [BodyKey; 2],
    /// Which of their pieces touch.
    pub pieces: [PieceKey; 2],
    /// The cells of the solver that they belong to, the lower one first. What never moves has none of its own.
    pub link: Link,
    /// Whether one of them never moves.
    pub is_fixed: bool,
    /// Where they touch. Its normal points from the second body to the first one.
    pub contact: Contact,
    /// Whether it was taken over from the last step as it was, since nothing moved much.
    pub is_kept: bool,
    /// How their surfaces act on each other.
    pub grip: Grip,
    /// The places of the pair and of its pieces.
    place: (usize, usize, usize),
}

impl Contacts {
    /// Takes the corners of the sides of a [`Shape::Convex`] as its file has them, in the order of its sides. Without them,
    /// they are found from the points, which mostly has the same result. It has to come before the shape touches something.
    pub fn know_corners(&mut self, shape: &Arc<Shape>, corners: Vec<Corners>) {
        self.pieces.know_corners(shape, corners);
    }

    /// Takes what the file of a [`Shape::Mesh`] says about its triangles. Without it, no triangle lies inside of a surface,
    /// and those that belong together are found from their corners. It has to come before the shape touches something.
    pub fn know_seams(&mut self, shape: &Arc<Shape>, seams: Seams) {
        self.pieces.know_seams(shape, seams);
    }

    /// Lets go of what was worked out for shapes that no body has any more.
    pub(super) fn clean(&mut self) {
        self.pieces.clean();
    }

    /// Which piece of a body a question has hit. Two triangles can be one.
    pub(super) fn piece_of(&mut self, shape: &Arc<Shape>, hit: &Hit) -> PieceKey {
        let triangles = |shape: &Shape| match shape {
            Shape::Mesh(mesh) => mesh.triangles.len() as u32,
            _ => 0,
        };
        let piece = match (hit.triangle, hit.solid) {
            (Some(triangle), _) => triangle,
            (None, None) => 0,
            (None, Some(solid)) => {
                let part = hit.part.and_then(|part| match &**shape {
                    Shape::Compound(parts) => parts.get(part as usize).map(|part| &*part.shape),
                    _ => None,
                });
                triangles(part.unwrap_or(shape)) + solid
            }
        };
        self.pieces.key(shape, hit.part, piece)
    }

    /// What touches in this step, in the order in which the solver takes it. Triggers touch nothing.
    pub fn found(&self) -> &[Found] {
        &self.found
    }

    /// What the solver remembers of the points of a contact that was found in this step, in the order of these points.
    pub fn memory(&self, found: &Found) -> &[PointMemory] {
        let count = found.contact.points().len();
        self.touch(found).and_then(|touch| touch.surface.as_ref()).map_or(&[], |surface| &surface.points[..count])
    }

    /// Lets the next step know what the solver did at the points of a contact that was found in this step. `sticks` says
    /// that nothing slid there.
    pub fn remember(&mut self, found: &Found, points: &[PointMemory], sticks: bool) {
        if let Some(surface) = self.surface_mut(found) {
            for (known, new) in surface.points.iter_mut().zip(points) {
                *known = *new;
            }
            surface.sticks = sticks;
        }
    }

    /// All that is remembered of a contact that was found in this step.
    pub(super) fn surface_mut(&mut self, found: &Found) -> Option<&mut Surface> {
        let (pair, first, second) = found.place;
        self.pairs.get_mut(pair)?.touch_mut(first, second)?.surface.as_mut()
    }

    fn touch(&self, found: &Found) -> Option<&Touch> {
        let (pair, first, second) = found.place;
        self.pairs.get(pair)?.touch(first, second)
    }

    /// The pairs of bodies that are known to be near each other, without those that rest.
    pub fn pairs(&self) -> impl ExactSizeIterator<Item = [BodyKey; 2]> {
        self.pairs.iter().map(|pair| pair.bodies)
    }

    /// The pairs of bodies that are near each other and rest.
    pub fn resting(&self) -> impl ExactSizeIterator<Item = [BodyKey; 2]> {
        self.resting.iter().map(|pair| pair.bodies)
    }
}

/// What becomes of a pair in a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Its contacts are looked at.
    Stays,
    /// Nothing happens until one of both wakes.
    Rests,
    /// It is forgotten with all that was known.
    Goes,
}

impl Engine {
    /// What touches what.
    pub fn contacts(&self) -> &Contacts {
        &self.contacts
    }

    /// The same, so that a solver can say what it did.
    pub fn contacts_mut(&mut self) -> &mut Contacts {
        &mut self.contacts
    }

    /// Finds all contacts of a step: first the pairs that came near each other, which wakes what rests there, and then
    /// where they touch.
    pub(super) fn find_contacts(&mut self, touches: &mut Touches) {
        let near = self.find_pairs();
        self.remember_bounds();
        self.wake_touched(&near);

        let mut contacts = mem::take(&mut self.contacts);
        contacts.found.clear();
        let new = self.new_contact_pairs(near);
        // Those of which one is awake again come to the others.
        let (resting, woken) =
            mem::take(&mut contacts.resting).into_iter().partition(|pair| self.fate(pair) == Fate::Rests);
        contacts.resting = resting;
        let known = merged(mem::take(&mut contacts.pairs), woken);
        // A pair that is asked for anew forgets what it knew.
        let (known, mut gone): (Vec<_>, Vec<_>) = known.into_iter().partition(|pair| {
            self.fate(pair) != Fate::Goes && new.binary_search_by_key(&pair.order(), Pair::order).is_err()
        });
        let (known, slept): (Vec<_>, Vec<_>) = known.into_iter().partition(|pair| self.fate(pair) == Fate::Stays);
        contacts.resting = merged(mem::take(&mut contacts.resting), slept);
        for pair in &mut gone {
            pair.leave(touches);
        }

        let mut all: Vec<_> =
            known.into_iter().map(|pair| (pair, false)).chain(new.into_iter().map(|pair| (pair, true))).collect();
        all.sort_by_key(|(pair, _)| pair.order());
        for (place, (pair, is_new)) in all.iter_mut().enumerate() {
            let first = contacts.found.len();
            let output = &mut Output { pieces: &mut contacts.pieces, found: &mut contacts.found, touches };
            self.update_pair(pair, output);
            for found in &mut contacts.found[first..] {
                found.place.0 = place;
            }
            // Until they are sorted, new ones are known by their fate.
            *is_new = *is_new && contacts.found.len() > first;
        }
        contacts.found.sort_by_key(|found| (found.is_fixed, found.link, all[found.place.0].1, found.place));
        contacts.pairs = all.into_iter().map(|(pair, _)| pair).collect();
        self.contacts = contacts;
    }

    /// Pairs without any memory: those that came near each other, and those that something [asked](Self::new_pairs) for.
    fn new_contact_pairs(&self, near: Vec<[BodyKey; 2]>) -> Vec<Pair> {
        let is_added = |key: BodyKey| self.bodies.get(key).is_some_and(|body| body.is_added);
        let asked = self
            .new_pairs
            .iter()
            .filter(|[one, other]| is_added(*one) && is_added(*other) && self.can_touch(*one, *other));
        let mut pairs: Vec<_> = near.iter().chain(asked).filter_map(|&bodies| self.new_contact_pair(bodies)).collect();
        pairs.sort_by_key(Pair::order);
        pairs.dedup_by_key(|pair| pair.order());
        pairs
    }

    fn new_contact_pair(&self, [one, other]: [BodyKey; 2]) -> Option<Pair> {
        let (one, other) = (one.min(other), one.max(other));
        let shape = |key: BodyKey| Some(&**self.world.form(key)?.0.shape());
        let (one_shape, other_shape) = (shape(one)?, shape(other)?);
        let has_motion = |key: BodyKey| self.bodies.get(key).is_some_and(|body| body.motion.is_some());
        let is_swapped = match (is_solid(one_shape), is_solid(other_shape)) {
            (true, _) => false,
            (false, true) => true,
            // Of two with several pieces, each piece of the first one looks for those of the second.
            (false, false) => match [one, other].map(has_motion) {
                [false, true] => true,
                [true, true] => match (one_shape, other_shape) {
                    (Shape::Compound(_), Shape::Compound(_)) => digits(other_shape) <= digits(one_shape),
                    (Shape::Compound(_), _) => false,
                    _ => true,
                },
                [_, false] => false,
            },
        };
        let bodies = if is_swapped { [other, one] } else { [one, other] };
        let trigger = bodies.iter().position(|body| self.triggers.contains(body));
        Some(Pair::new(bodies, trigger))
    }

    fn fate(&self, pair: &Pair) -> Fate {
        let [Some(one), Some(other)] = pair.bodies.map(|key| self.bodies.get(key).filter(|body| body.is_added)) else {
            return Fate::Goes;
        };
        if one.needs_contacts
            || other.needs_contacts
            || one.motion == other.motion
            || !one.bounds.touches(&other.bounds)
        {
            return Fate::Goes;
        }
        let is_awake = |body: &Body| matches!(body.activity, Activity::Awake(_));
        if is_awake(one) || is_awake(other) { Fate::Stays } else { Fate::Rests }
    }
}

/// Puts two lists of pairs together, each of which is in the order of its bodies.
fn merged(mut some: Vec<Pair>, others: Vec<Pair>) -> Vec<Pair> {
    if !others.is_empty() {
        some.extend(others);
        some.sort_by_key(Pair::order);
    }
    some
}

/// How much care is taken with the contacts of two bodies.
fn combined_care(one: &Body, other: &Body) -> Care {
    let (more, less) = if one.quality.priority() >= other.quality.priority() { (one, other) } else { (other, one) };
    let care = more.quality.care();
    // Nothing is left out where something meets what never moves.
    Care { linear_only: care.linear_only && less.quality != Quality::Fixed, ..care }
}

/// Whether a shape is one solid piece.
fn is_solid(shape: &Shape) -> bool {
    match shape {
        Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } => true,
        Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => false,
    }
}
