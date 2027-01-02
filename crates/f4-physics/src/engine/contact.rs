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
//! 4. Of each of the two, the pairs are in the order of their first body and then of their second one.
//! 5. Contacts of the same pair are in the order of their pieces.

mod overlap;
mod pieces;
pub mod solid;
mod touch;

use std::{mem, sync::Arc};

pub use self::{
    pieces::PieceKey,
    touch::{Contact, Plate, Point, PointMemory},
};

use self::{
    pieces::Pieces,
    solid::{Corners, Solid},
    touch::{Piece, Search, Touch},
};
use super::{
    Engine,
    body::{Activity, Body, Drift, Place},
    cells::Link,
    quality::{Care, Quality},
    reach::TOLERANCE,
    touches::Touches,
};
use crate::{
    BodyKey, METER,
    shape::{Bounds, Shape},
};

/// All pairs of bodies that are near each other.
#[derive(Clone, Debug, Default)]
pub struct Contacts {
    /// In the order of their bodies. At least one of each is awake.
    pairs: Vec<Pair>,
    /// Pairs of which both rest, in the same order.
    resting: Vec<Pair>,
    /// What touches in this step.
    found: Vec<Found>,
    pieces: Pieces,
}

/// Two bodies that are near each other.
#[derive(Clone, Debug)]
struct Pair {
    /// Which one is first depends on their shapes, and then on their keys.
    bodies: [BodyKey; 2],
    /// Which one only notices what comes into it, if one does.
    trigger: Option<usize>,
    /// How far both together may still move until they have to be looked at again, in steps of [`Drift::moved`].
    slack: u16,
    /// The pieces that are near each other, in their order.
    touches: Vec<PieceTouch>,
    /// How much both may still turn and move until contacts of several pieces are worked out anew.
    kept: (u8, u16),
}

/// Two pieces that are near each other.
#[derive(Clone, Debug)]
struct PieceTouch {
    pieces: [PieceKey; 2],
    solids: [Arc<Solid>; 2],
    /// How much the two hold on to each other, and how much of their speed they keep.
    grip: Grip,
    touch: Touch,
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
    /// The places of the pair and of the pieces in it.
    place: (usize, usize),
}

impl Contacts {
    /// Takes the corners of the sides of a [`Shape::Convex`] as its file has them, in the order of its sides. Without them,
    /// they are found from the points, which mostly has the same result. It has to come before the shape touches something.
    pub fn know_corners(&mut self, shape: &Arc<Shape>, corners: Vec<Corners>) {
        self.pieces.know_corners(shape, corners);
    }

    /// Lets go of what was worked out for shapes that no body has any more.
    pub(super) fn clean(&mut self) {
        self.pieces.clean();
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
        let (pair, place) = found.place;
        let touch = self.pairs.get_mut(pair).and_then(|pair| pair.touches.get_mut(place));
        if let Some(surface) = touch.and_then(|touch| touch.touch.surface.as_mut()) {
            for (known, new) in surface.points.iter_mut().zip(points) {
                *known = *new;
            }
            surface.sticks = sticks;
        }
    }

    fn touch(&self, found: &Found) -> Option<&Touch> {
        let (pair, place) = found.place;
        Some(&self.pairs.get(pair)?.touches.get(place)?.touch)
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
            self.fate(pair) != Fate::Goes && new.binary_search_by_key(&pair.bodies, |new| new.bodies).is_err()
        });
        let (known, slept): (Vec<_>, Vec<_>) = known.into_iter().partition(|pair| self.fate(pair) == Fate::Stays);
        contacts.resting = merged(mem::take(&mut contacts.resting), slept);
        for pair in &mut gone {
            pair.leave(touches);
        }

        let mut all: Vec<_> =
            known.into_iter().map(|pair| (pair, false)).chain(new.into_iter().map(|pair| (pair, true))).collect();
        all.sort_by_key(|(pair, _)| pair.bodies);
        for (place, (pair, is_new)) in all.iter_mut().enumerate() {
            let first = contacts.found.len();
            self.update_pair(pair, &mut contacts.pieces, &mut contacts.found, touches);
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
        pairs.sort_by_key(|pair| pair.bodies);
        pairs.dedup_by_key(|pair| pair.bodies);
        pairs
    }

    fn new_contact_pair(&self, [one, other]: [BodyKey; 2]) -> Option<Pair> {
        let (one, other) = (one.min(other), one.max(other));
        let shape = |key: BodyKey| Some(&**self.world.form(key)?.0.shape());
        let (one_shape, other_shape) = (shape(one)?, shape(other)?);
        let is_swapped = match (is_solid(one_shape), is_solid(other_shape)) {
            (true, _) => false,
            (false, true) => true,
            // Of two with several pieces, each piece of the first one looks for those of the second.
            (false, false) => match (self.bodies.get(one)?.motion, self.bodies.get(other)?.motion) {
                (None, _) => true,
                (_, None) => false,
                (Some(_), Some(_)) => match (one_shape, other_shape) {
                    (Shape::Compound(ones), Shape::Compound(others)) => others.len() <= ones.len(),
                    (Shape::Compound(_), _) => false,
                    _ => true,
                },
            },
        };
        let bodies = if is_swapped { [other, one] } else { [one, other] };
        let trigger = bodies.iter().position(|body| self.triggers.contains(body));
        Some(Pair { bodies, trigger, slack: 0, touches: Vec::new(), kept: (0, 0) })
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

    /// Looks at a pair again, unless both are still too far apart.
    fn update_pair(&self, pair: &mut Pair, pieces: &mut Pieces, found: &mut Vec<Found>, touches: &mut Touches) {
        let [Some(one), Some(other)] = pair.bodies.map(|key| self.bodies.get(key)) else { return };
        let moved = u32::from(one.drift.moved) + u32::from(other.drift.moved);
        if let Some(slack) = slack_left(pair.slack, moved) {
            pair.slack = slack;
            return;
        }
        pair.slack = 0;

        let care = combined_care(one, other);
        let drops = one.drops_contacts || other.drops_contacts;
        let search = Search {
            seconds: self.seconds,
            tolerance: TOLERANCE,
            linear_only: care.linear_only,
            looks_again: care.welds_motion,
        };
        let solid = |key: BodyKey| self.world.form(key).is_some_and(|(form, _)| is_solid(form.shape()));
        let has_pieces = !pair.bodies.iter().all(|&key| solid(key));
        let is_same = self.find_pieces(pair, [one, other], pieces, touches);

        // Contacts of several pieces stay together or not at all.
        let all_stay = has_pieces && is_same && care.caches && pair.still_keeps(one, other) && !drops;
        if has_pieces && !all_stay {
            pair.kept = (KEPT_TURN, longest_kept_way(one, other));
        }
        let first = found.len();
        for (place, touch) in pair.touches.iter_mut().enumerate() {
            let [first_view, second_view] = self.views(&touch.solids, [one, other]);
            let known = &mut touch.touch;
            let was_there = known.surface.is_some();
            let (contact, is_kept) = if all_stay {
                (known.stay(&first_view, &second_view), true)
            } else {
                if has_pieces && let Some(slack) = slack_left(known.slack, moved) {
                    known.slack = slack;
                    pair.kept.1 = pair.kept.1.min(slack);
                    continue;
                }
                if drops {
                    known.drop_contact();
                }
                let thresholds = [one, other].map(|body| body.radius * KEPT_WAY);
                let kept = if has_pieces || drops || !care.caches {
                    None
                } else {
                    known.keep(&first_view, &second_view, &search, thresholds)
                };
                match kept {
                    Some(contact) => (Some(contact), true),
                    None => (known.update(&first_view, &second_view, &search), false),
                }
            };
            if has_pieces && !all_stay {
                match known.turn_left() {
                    Some(turn) => pair.kept.0 = pair.kept.0.min(turn),
                    None => pair.kept.1 = pair.kept.1.min(known.slack),
                }
            }
            if let Some(trigger) = pair.trigger {
                let pieces = touch.pieces.map(|piece| piece.number());
                let bodies = (pair.bodies[trigger], pair.bodies[1 - trigger]);
                match (was_there, known.surface.is_some()) {
                    (false, true) => touches.enter(bodies.0, bodies.1, in_order(pieces, trigger)),
                    (true, false) => touches.leave(bodies.0, bodies.1, in_order(pieces, trigger)),
                    _ => {}
                }
                continue;
            }
            if let Some(contact) = contact {
                let (bodies, grip) = (pair.bodies, touch.grip);
                let (link, is_fixed) = self.link([one, other]);
                found.push(Found {
                    bodies,
                    pieces: touch.pieces,
                    link,
                    is_fixed,
                    contact,
                    is_kept,
                    grip,
                    place: (0, place),
                });
            }
        }
        if !has_pieces {
            pair.slack = pair.touches.first().map_or(0, |touch| touch.touch.slack);
        }
        debug_assert!(found.len() >= first, "contacts are only added");
    }

    /// Finds the pieces of two bodies that are near each other, and forgets those that are not any more. Returns whether
    /// they are the same as before.
    fn find_pieces(&self, pair: &mut Pair, bodies: [&Body; 2], pieces: &mut Pieces, touches: &mut Touches) -> bool {
        let [Some((first_form, first_scale)), Some((second_form, second_scale))] =
            pair.bodies.map(|key| self.world.form(key))
        else {
            return true;
        };
        if is_solid(first_form.shape()) && is_solid(second_form.shape()) && !pair.touches.is_empty() {
            return true;
        }
        let margin = Drift::meters(f32::from(bodies[0].drift.reach) + f32::from(bodies[1].drift.reach));
        let scales = [first_scale / METER, second_scale / METER];
        let relative = bodies[0].place.seen_from(&bodies[1].place);
        let back = bodies[1].place.seen_from(&bodies[0].place);

        // The pieces of the first one that are near the box of the second one.
        let mut firsts = Vec::new();
        let around = box_at(second_form.bounds(), scales[1], &back).grown(margin);
        first_form.pieces_in(&scaled(around, scales[0].recip()), None, &mut |part, piece| firsts.push((part, piece)));
        let mut keys = Vec::new();
        for first in self.piece_keys(pieces, first_form.shape(), firsts) {
            let Some(solid) = pieces.solid(first_form.shape(), first_scale, first) else { continue };
            let points = solid.solid.points.iter().map(|&point| relative.point(point));
            let around = Bounds::around(points).grown(solid.solid.radius + margin);
            let mut seconds = Vec::new();
            let bounds = scaled(around, scales[1].recip());
            second_form.pieces_in(&bounds, None, &mut |part, piece| seconds.push((part, piece)));
            keys.extend(
                self.piece_keys(pieces, second_form.shape(), seconds).into_iter().map(|second| [first, second]),
            );
        }

        let is_same =
            keys.len() == pair.touches.len() && keys.iter().zip(&pair.touches).all(|(key, touch)| *key == touch.pieces);
        if is_same {
            return true;
        }
        let mut old = mem::take(&mut pair.touches).into_iter().peekable();
        for key in keys {
            while let Some(mut gone) = old.next_if(|touch| touch.pieces < key) {
                gone.leave(pair.bodies, pair.trigger, touches);
            }
            if let Some(known) = old.next_if(|touch| touch.pieces == key) {
                pair.touches.push(known);
                continue;
            }
            let first = pieces.solid(first_form.shape(), first_scale, key[0]);
            let second = pieces.solid(second_form.shape(), second_scale, key[1]);
            let (Some(first), Some(second)) = (first, second) else { continue };
            let materials = [first.material, second.material];
            if !self.pieces_collide(pair.bodies, materials) {
                continue;
            }
            let grip = self.grip(pair.bodies, materials);
            let solids = [first.solid, second.solid];
            pair.touches.push(PieceTouch { pieces: key, solids, grip, touch: Touch::default() });
        }
        for mut gone in old {
            gone.leave(pair.bodies, pair.trigger, touches);
        }
        false
    }

    /// The pieces to which some parts of a shape belong, in their order.
    fn piece_keys(&self, pieces: &mut Pieces, shape: &Arc<Shape>, parts: Vec<(Option<u32>, u32)>) -> Vec<PieceKey> {
        let mut keys: Vec<_> = parts.into_iter().map(|(part, piece)| pieces.key(shape, part, piece)).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// Whether pieces of some materials collide. Only those of characters can have filters of their own.
    fn pieces_collide(&self, bodies: [BodyKey; 2], materials: [u16; 2]) -> bool {
        let filter = |index: usize| self.world.filter_of(bodies[index], materials[index]);
        filter(0).zip(filter(1)).is_some_and(|(one, other)| self.world.layers().collide(one, other))
    }

    fn grip(&self, bodies: [BodyKey; 2], materials: [u16; 2]) -> Grip {
        let [one, other] = [0, 1].map(|index| {
            let all = self.world.materials(bodies[index]);
            all.get(usize::from(materials[index])).or(all.first()).copied().unwrap_or_default()
        });
        Grip { friction: one.friction.min(other.friction), bounce: one.bounce.max(other.bounce) }
    }

    /// Pieces of two bodies, as contacts see them.
    fn views<'a>(&'a self, solids: &'a [Arc<Solid>; 2], bodies: [&Body; 2]) -> [Piece<'a>; 2] {
        [0, 1].map(|index| {
            let (solid, body) = (&*solids[index], bodies[index]);
            let motion = body.motion.and_then(|motion| self.motions.get(motion));
            Piece { solid, place: body.place, motion, drift: body.drift, reach: body.radius }
        })
    }

    /// The cells of two bodies, and whether one of them never moves. That one counts as being in the cell of the other.
    fn link(&self, bodies: [&Body; 2]) -> (Link, bool) {
        let [one, other] = bodies.map(|body| Some(self.motions.get(body.motion?)?.cell));
        match (one, other) {
            (Some(one), Some(other)) => ((one.min(other), one.max(other)), false),
            (one, other) => {
                let cell = one.or(other).unwrap_or_default();
                ((cell, cell), true)
            }
        }
    }
}

/// The most that something may turn while its contacts stay as they are, if it has several pieces.
const KEPT_TURN: u8 = 50;

/// The part of its size that a body may move while its contacts stay as they are.
const KEPT_WAY: f32 = 0.1;

impl Pair {
    /// Lets a trigger know that nothing touches it any more.
    fn leave(&mut self, touches: &mut Touches) {
        for touch in &mut self.touches {
            touch.leave(self.bodies, self.trigger, touches);
        }
    }

    /// Whether the contacts of several pieces can stay as they are after both bodies have moved.
    fn still_keeps(&mut self, one: &Body, other: &Body) -> bool {
        let turned = u16::from(one.drift.turned) + u16::from(other.drift.turned);
        let moved = u32::from(one.drift.moved) + u32::from(other.drift.moved);
        let turn = u16::from(self.kept.0).saturating_sub(turned) as u8;
        if turn == 0 {
            return false;
        }
        self.kept = (turn, u32::from(self.kept.1).saturating_sub(moved) as u16);
        self.kept.1 > 0
    }
}

impl PieceTouch {
    fn leave(&mut self, bodies: [BodyKey; 2], trigger: Option<usize>, touches: &mut Touches) {
        if let (Some(trigger), Some(_)) = (trigger, self.touch.surface.take()) {
            let pieces = self.pieces.map(|piece| piece.number());
            touches.leave(bodies[trigger], bodies[1 - trigger], in_order(pieces, trigger));
        }
    }
}

/// The pieces of a trigger and of what touches it, in this order.
fn in_order(pieces: [u32; 2], trigger: usize) -> [u32; 2] {
    [pieces[trigger], pieces[1 - trigger]]
}

/// Puts two lists of pairs together, each of which is in the order of its bodies.
fn merged(mut some: Vec<Pair>, others: Vec<Pair>) -> Vec<Pair> {
    if !others.is_empty() {
        some.extend(others);
        some.sort_by_key(|pair| pair.bodies);
    }
    some
}

/// How much of a slack is left after both together moved some steps. There is none if the next step could use it up.
fn slack_left(slack: u16, moved: u32) -> Option<u16> {
    let left = u32::from(slack).checked_sub(moved)?;
    (left > moved).then_some(left as u16)
}

/// How far two bodies may move while the contacts of their pieces stay as they are, in steps of [`Drift::moved`].
fn longest_kept_way(one: &Body, other: &Body) -> u16 {
    let reach = Drift::meters(f32::from(one.drift.reach) + f32::from(other.drift.reach));
    let moving = [one, other].into_iter().filter(|body| body.motion.is_some());
    Drift::steps(moving.map(|body| body.radius * KEPT_WAY).fold(reach, f32::min))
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

/// The box around another one that is at a place.
fn box_at(bounds: &Bounds, scale: f32, place: &Place) -> Bounds {
    if bounds.is_empty() {
        return Bounds::EMPTY;
    }
    Bounds::around(bounds.corners().map(|corner| place.point(corner * scale)))
}

fn scaled(bounds: Bounds, scale: f32) -> Bounds {
    Bounds { min: bounds.min * scale, max: bounds.max * scale }
}
