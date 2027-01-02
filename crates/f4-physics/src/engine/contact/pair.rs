//! Two bodies that are near each other, and where their pieces touch.

use std::{mem, sync::Arc};

use super::{
    Found, Grip,
    capsules::{self, Capsule, Together},
    combined_care, is_solid,
    near::{Seekers, room_around},
    pieces::{Found as FoundPiece, PieceKey, Pieces},
    solid::Solid,
    touch::{Contact, Piece, PointMemory, Search, Surface, Touch},
};
use crate::{
    BodyKey,
    engine::{
        Engine,
        body::{Body, Drift},
        cells::Link,
        reach::TOLERANCE,
        touches::Touches,
    },
    shape::Bounds,
};

/// The most that something may turn while its contacts stay as they are, if it has several pieces.
const KEPT_TURN: u8 = 50;

/// The part of its size that a body may move while its contacts stay as they are.
const KEPT_WAY: f32 = 0.1;

/// Two bodies that are near each other.
#[derive(Clone, Debug)]
pub struct Pair {
    /// Which one is first depends on their shapes, and then on their keys.
    pub bodies: [BodyKey; 2],
    /// Which one only notices what comes into it, if one does.
    pub trigger: Option<usize>,
    /// Whether that one [notices boxes](Body::notices_boxes), and has noticed the other one.
    is_near: bool,
    /// How far both together may still move until they have to be looked at again, in steps of [`Drift::moved`].
    slack: u16,
    /// The pieces of the first one, in their order. Of a solid body, that is one.
    groups: Vec<Group>,
}

/// A piece of the first body, with what it touches.
#[derive(Clone, Debug)]
struct Group {
    key: PieceKey,
    solid: Arc<Solid>,
    /// The place of its material in the list of the body.
    material: u16,
    /// As long as its box stays in this one, the same pieces of the second body are near. It is in the space of that one.
    free: Bounds,
    /// How often that may still be taken for granted.
    trust: u8,
    /// How far both may still move until something can be near, if nothing is.
    slack: u16,
    kept: Kept,
    /// The pieces of the second body that are near it, in their order.
    touches: Vec<PieceTouch>,
}

/// How much two bodies may still turn and move until contacts of several pieces are worked out anew.
#[derive(Clone, Copy, Debug, Default)]
struct Kept {
    turn: u8,
    way: u16,
}

/// A piece of the second body that is near one of the first.
#[derive(Clone, Debug)]
struct PieceTouch {
    key: PieceKey,
    solid: Arc<Solid>,
    /// The places of both materials in the lists of their bodies.
    materials: [u16; 2],
    /// Whether it is a triangle inside of a surface, and the other piece slides over such.
    slides: bool,
    /// How much the two hold on to each other, and how much of their speed they keep.
    grip: Grip,
    touch: Touch,
    /// Whether one of them is a triangle and the other one is behind it. Then neither stops the other.
    is_behind: bool,
}

/// Where contacts are written to.
pub struct Output<'a> {
    pub pieces: &'a mut Pieces,
    pub found: &'a mut Vec<Found>,
    pub touches: &'a mut Touches,
}

/// Two bodies as they are in this step.
#[derive(Clone, Copy)]
struct Both<'a> {
    keys: [BodyKey; 2],
    trigger: Option<usize>,
    bodies: [&'a Body; 2],
    /// How far both together moved in the last step.
    moved: u32,
    search: Search,
    link: Link,
    is_fixed: bool,
    /// Whether contacts may stay as they are.
    caches: bool,
    /// Whether contacts may not stay this time.
    drops: bool,
}

impl Engine {
    /// Looks at a pair again, unless both are still too far apart.
    pub(super) fn update_pair(&self, pair: &mut Pair, output: &mut Output) {
        let [Some(one), Some(other)] = pair.bodies.map(|key| self.bodies.get(key)) else { return };
        let bodies = [one, other];
        if let Some(trigger) = pair.trigger.filter(|&trigger| bodies[trigger].notices_boxes) {
            if !mem::replace(&mut pair.is_near, true) {
                output.touches.enter(pair.bodies[trigger], pair.bodies[1 - trigger], WHOLE);
            }
            return;
        }
        let moved = u32::from(one.drift.moved) + u32::from(other.drift.moved);
        if let Some(slack) = slack_left(pair.slack, moved) {
            pair.slack = slack;
            return;
        }
        pair.slack = 0;

        let care = combined_care(one, other);
        let search = Search {
            seconds: self.seconds,
            tolerance: TOLERANCE,
            linear_only: care.linear_only,
            looks_again: care.welds_motion,
        };
        let (link, is_fixed) = self.link(bodies);
        let drops = one.drops_contacts || other.drops_contacts;
        let (keys, trigger) = (pair.bodies, pair.trigger);
        let both = Both { keys, trigger, bodies, moved, search, link, is_fixed, caches: care.caches, drops };
        let shapes = pair.bodies.map(|key| self.world.form(key).map(|(form, _)| is_solid(form.shape())));
        if let (None, [Some(first), Some(second)]) = (trigger, pair.bodies.map(|key| self.capsule(key))) {
            self.update_capsules(pair, &both, [first, second], output);
        } else if shapes == [Some(true); 2] {
            self.update_solids(pair, &both, output);
        } else {
            self.update_groups(pair, &both, output);
        }
    }

    /// A body that is a capsule, in its own space.
    pub(super) fn capsule(&self, key: BodyKey) -> Option<Capsule> {
        let (form, scale) = self.world.form(key)?;
        Capsule::new(form.shape(), scale)
    }

    /// Both bodies of a pair, if each is one solid piece.
    fn solids(&self, pair: &Pair, pieces: &mut Pieces) -> Option<[FoundPiece; 2]> {
        let mut piece = |at: usize| {
            let (form, scale) = self.world.form(pair.bodies[at])?;
            pieces.solid(form.shape(), scale, PieceKey::default())
        };
        Some([piece(0)?, piece(1)?])
    }

    /// Looks where two capsules touch. That is done in each step, and there can be several contacts.
    fn update_capsules(&self, pair: &mut Pair, both: &Both, capsules: [Capsule; 2], output: &mut Output) {
        /// How far apart they may be besides how far they can come in a step, in meters.
        const MARGIN: f32 = 1.0 / 255.0;

        let Some([first, second]) = self.solids(pair, output.pieces) else { return };
        if pair.groups.is_empty() {
            pair.groups.push(Group::new(PieceKey::default(), first));
        }
        let Some(group) = pair.groups.first_mut() else { return };
        let mut old = Old::new(mem::take(&mut group.touches));
        let Some(near) = self.new_touch(both, group, PieceKey::default(), second) else { return };

        let [one, other] = both.bodies;
        let relative = one.place.seen_from(&other.place);
        let reach = f32::from(one.drift.reach) + f32::from(other.drift.reach);
        let within = Drift::meters(reach) + MARGIN;
        let points = capsules::near(capsules[0].map(|end| relative.point(end)), capsules[1], within);
        for Together { normal, mut points } in capsules::together(points) {
            let normal = other.place.rotation * normal;
            let mut memories = Vec::with_capacity(points.len());
            let mut known = None;
            for (place, near) in points.iter_mut().enumerate() {
                near.point.position = other.place.point(near.point.position);
                memories.push((near.mark, old.memory(near.mark)));
                // The old contact goes on that the first point belonged to, or the next one behind it.
                if place == 0 {
                    known = old.take();
                }
            }
            let is_new = known.is_none();
            let mut surface = known.unwrap_or_else(|| Surface::new(normal));
            let contact = Contact::of_capsules(normal, points.iter().map(|near| near.point), is_new);
            surface.set_ends(contact, &memories);
            let at = group.touches.len();
            group.touches.push(PieceTouch { touch: Touch::of(surface), ..near.clone() });
            both.tell(group.key, &group.touches[at], !is_new, Some((contact, false)), (0, at), output);
        }
    }

    /// Looks where two solid bodies touch.
    fn update_solids(&self, pair: &mut Pair, both: &Both, output: &mut Output) {
        if pair.groups.is_empty() {
            let Some([first, second]) = self.solids(pair, output.pieces) else { return };
            let mut group = Group::new(PieceKey::default(), first);
            group.touches.extend(self.new_touch(both, &group, PieceKey::default(), second));
            pair.groups.push(group);
        }
        let Some(group) = pair.groups.first_mut() else { return };
        let Group { key, solid, touches, .. } = group;
        // Their materials may not collide.
        let Some(near) = touches.first_mut() else { return };

        let views = self.views([solid, &near.solid], both.bodies);
        let was_there = near.touch.surface.is_some();
        if both.drops {
            near.touch.drop_contact();
        }
        let thresholds = both.bodies.map(|body| body.radius * KEPT_WAY);
        let kept = (both.caches && !both.drops)
            .then(|| near.touch.keep(&views[0], &views[1], &both.search, thresholds))
            .flatten();
        let is_kept = kept.is_some();
        let contact = kept.or_else(|| near.touch.update(&views[0], &views[1], &both.search));
        both.trust_trigger(&mut near.touch);
        pair.slack = near.touch.slack;
        both.tell(*key, near, was_there, contact.map(|contact| (contact, is_kept)), (0, 0), output);
    }

    /// Looks where the pieces of two bodies touch, of which at least one has several.
    fn update_groups(&self, pair: &mut Pair, both: &Both, output: &mut Output) {
        let form = |key| self.world.form(key).map(|(form, scale)| (&**form, scale));
        let [Some(first), Some(second)] = pair.bodies.map(form) else { return };
        let seekers = Seekers::new(self, [first, second], both.bodies);
        let mut old = mem::take(&mut pair.groups).into_iter().peekable();
        for key in seekers.firsts(output.pieces) {
            while let Some(mut gone) = old.next_if(|group| group.key < key) {
                gone.leave(both.keys, both.trigger, output.touches);
            }
            let known = old.next_if(|group| group.key == key);
            let new = || Some(Group::new(key, seekers.piece_of_first(key, output.pieces)?));
            pair.groups.extend(known.or_else(new));
        }
        old.for_each(|mut gone| gone.leave(both.keys, both.trigger, output.touches));
        for (place, group) in pair.groups.iter_mut().enumerate() {
            self.update_group(group, place, both, &seekers, output);
        }
        if let ([group], true) = (&pair.groups[..], is_solid(first.0.shape())) {
            pair.slack = if group.touches.is_empty() { group.slack } else { 0 };
        }
    }

    /// Looks what a piece of the first body touches.
    fn update_group(&self, group: &mut Group, place: usize, both: &Both, seekers: &Seekers, output: &mut Output) {
        if let Some(slack) = slack_left(group.slack, both.moved) {
            group.slack = slack;
            if group.touches.is_empty() {
                return;
            }
        }
        let around = seekers.around(&group.solid);
        let is_same = group.trust > 0 && room_around(&around, &group.free) >= 0.0;
        if is_same {
            group.trust -= 1;
        } else {
            let (keys, free) = seekers.search(&around, output.pieces);
            group.trust = u8::MAX;
            group.free = free;
            group.slack = Drift::steps(room_around(&around, &free));
            self.find_touches(group, keys, both, seekers, output);
        }
        if group.touches.is_empty() {
            return;
        }

        // Contacts of several pieces stay together or not at all.
        let all_stay = is_same && both.caches && group.kept.lasts(both.bodies) && !both.drops;
        if !all_stay {
            group.kept = Kept { turn: KEPT_TURN, way: longest_kept_way(both.bodies) };
        }
        for (at, near) in group.touches.iter_mut().enumerate() {
            let views = self.views([&group.solid, &near.solid], both.bodies);
            let was_there = near.touch.surface.is_some();
            let contact = if all_stay {
                near.touch.stay(&views[0], &views[1]).map(|contact| (contact, true))
            } else {
                let contact = both.update(&mut near.touch, near.slides, &views, &mut group.kept);
                if let Some(contact) = &contact {
                    near.is_behind = both.trigger.is_none() && is_behind(&views, contact);
                    if near.is_behind && contact.distance() > 0.0 {
                        near.touch.slack = Drift::steps(contact.distance());
                    }
                }
                contact.map(|contact| (contact, false))
            };
            both.tell(group.key, near, was_there, contact, (place, at), output);
        }
    }

    /// Takes the pieces that are near one of the first body, and forgets those that are not any more.
    fn find_touches(
        &self,
        group: &mut Group,
        keys: Vec<PieceKey>,
        both: &Both,
        seekers: &Seekers,
        output: &mut Output,
    ) {
        let mut old = mem::take(&mut group.touches).into_iter().peekable();
        let leave = |gone: PieceTouch, touches: &mut Touches| {
            if let (Some(trigger), true) = (both.trigger, gone.touch.surface.is_some()) {
                let [own, other] = [both.keys[trigger], both.keys[1 - trigger]];
                touches.leave(own, other, numbers([group.key, gone.key], trigger));
            }
        };
        let mut touches = Vec::with_capacity(keys.len());
        for key in keys {
            while let Some(gone) = old.next_if(|near| near.key < key) {
                leave(gone, output.touches);
            }
            if let Some(known) = old.next_if(|near| near.key == key) {
                touches.push(known);
            } else if let Some(piece) = seekers.piece_of_second(key, output.pieces) {
                touches.extend(self.new_touch(both, group, key, piece));
            }
        }
        old.for_each(|gone| leave(gone, output.touches));
        group.touches = touches;
    }

    /// Something that came near a piece of the first body. There is none if their materials do not collide.
    fn new_touch(&self, both: &Both, group: &Group, key: PieceKey, piece: FoundPiece) -> Option<PieceTouch> {
        let materials = [group.material, piece.material];
        let [one, other] = both.bodies;
        self.pieces_collide(both.keys, materials).then(|| PieceTouch {
            key,
            slides: combined_care(one, other).interior_triangles && piece.is_interior && group.solid.slides(),
            solid: piece.solid,
            materials,
            grip: self.grip(both.keys, materials),
            touch: Touch::default(),
            is_behind: false,
        })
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
    fn views<'a>(&'a self, solids: [&'a Solid; 2], bodies: [&Body; 2]) -> [Piece<'a>; 2] {
        [0, 1].map(|index| {
            let body = bodies[index];
            let motion = body.motion.and_then(|motion| self.motions.get(motion));
            Piece { solid: solids[index], place: body.place, motion, drift: body.drift, reach: body.radius }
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

/// What two capsules knew of their contacts, which is gone through once.
struct Old {
    /// The contact that is looked at, and those behind it.
    surfaces: std::vec::IntoIter<Surface>,
    current: Option<Surface>,
    /// Which of its points comes next.
    point: usize,
    /// Whether the contact that is looked at goes on as another one already.
    is_taken: bool,
}

impl Old {
    fn new(touches: Vec<PieceTouch>) -> Self {
        let surfaces: Vec<_> = touches.into_iter().filter_map(|near| near.touch.surface).collect();
        let mut surfaces = surfaces.into_iter();
        let current = surfaces.next();
        Self { surfaces, current, point: 0, is_taken: false }
    }

    /// What was remembered of a point, or nothing. Marks have to come in their order.
    fn memory(&mut self, mark: u8) -> PointMemory {
        while let Some(surface) = &self.current {
            let Some(&known) = surface.marks().get(self.point) else {
                self.current = self.surfaces.next();
                (self.point, self.is_taken) = (0, false);
                continue;
            };
            if mark < known {
                break;
            }
            self.point += 1;
            if mark == known {
                return surface.points[self.point - 1];
            }
        }
        PointMemory::default()
    }

    /// The contact that goes on as a new one, if it does not yet.
    fn take(&mut self) -> Option<Surface> {
        let surface = self.current.clone().filter(|_| !self.is_taken);
        self.is_taken = true;
        surface
    }
}

/// Whether one of two that touch is behind the other one, if that is a triangle.
fn is_behind([first, second]: &[Piece; 2], contact: &Contact) -> bool {
    // The normal points to the first one.
    let along = |piece: &Piece| piece.front().map_or(0.0, |front| front.dot(contact.normal));
    along(second) < 0.0 || along(first) > 0.0
}

impl Both<'_> {
    /// Works out the contact of one of several pieces anew, unless they are still too far apart.
    fn update(&self, touch: &mut Touch, slides: bool, views: &[Piece; 2], kept: &mut Kept) -> Option<Contact> {
        if let Some(slack) = slack_left(touch.slack, self.moved) {
            touch.slack = slack;
            kept.way = kept.way.min(slack);
            return None;
        }
        if self.drops {
            touch.drop_contact();
        }
        let contact = if slides {
            touch.update_inside(&views[0], &views[1], &self.search)
        } else {
            touch.update(&views[0], &views[1], &self.search)
        };
        self.trust_trigger(touch);
        match touch.turn_left() {
            Some(turn) => kept.turn = kept.turn.min(turn),
            None => kept.way = kept.way.min(touch.slack),
        }
        contact
    }

    /// What came into a trigger counts as being in it until the boxes of both are apart: the original does not look again
    /// where they are.
    fn trust_trigger(&self, touch: &mut Touch) {
        if self.trigger.is_some() && touch.surface.is_some() {
            touch.slack = u16::MAX;
        }
    }

    /// Gives a contact to the solver, or lets a trigger know of it.
    fn tell(
        &self,
        first: PieceKey,
        near: &PieceTouch,
        was_there: bool,
        contact: Option<(Contact, bool)>,
        place: (usize, usize),
        output: &mut Output,
    ) {
        let pieces = [first, near.key];
        if let Some(trigger) = self.trigger {
            let (own, other) = (self.keys[trigger], self.keys[1 - trigger]);
            match (was_there, near.touch.surface.is_some()) {
                (false, true) => output.touches.enter(own, other, numbers(pieces, trigger)),
                (true, false) => output.touches.leave(own, other, numbers(pieces, trigger)),
                (true, true) | (false, false) => {}
            }
        } else if let Some((contact, is_kept)) = contact.filter(|_| !near.is_behind) {
            output.found.push(Found {
                bodies: self.keys,
                pieces,
                link: self.link,
                is_fixed: self.is_fixed,
                contact,
                is_kept,
                grip: near.grip,
                materials: near.materials,
                place: (0, place.0, place.1),
            });
        }
    }
}

impl Pair {
    /// Two bodies of which nothing is known yet.
    pub fn new(bodies: [BodyKey; 2], trigger: Option<usize>) -> Self {
        Self { bodies, trigger, is_near: false, slack: 0, groups: Vec::new() }
    }

    /// What pairs are sorted by.
    pub fn order(&self) -> [BodyKey; 2] {
        let [first, second] = self.bodies;
        [second, first]
    }

    /// Lets a trigger know that nothing touches it any more.
    pub fn leave(&mut self, touches: &mut Touches) {
        if let Some(trigger) = self.trigger.filter(|_| mem::take(&mut self.is_near)) {
            touches.leave(self.bodies[trigger], self.bodies[1 - trigger], WHOLE);
        }
        for group in &mut self.groups {
            group.leave(self.bodies, self.trigger, touches);
        }
    }

    /// What is remembered of two pieces by their places.
    pub fn touch(&self, group: usize, near: usize) -> Option<&Touch> {
        Some(&self.groups.get(group)?.touches.get(near)?.touch)
    }

    /// The same, to change it.
    pub fn touch_mut(&mut self, group: usize, near: usize) -> Option<&mut Touch> {
        Some(&mut self.groups.get_mut(group)?.touches.get_mut(near)?.touch)
    }
}

impl Group {
    fn new(key: PieceKey, piece: FoundPiece) -> Self {
        Self {
            key,
            solid: piece.solid,
            material: piece.material,
            free: Bounds::EMPTY,
            trust: 0,
            slack: 0,
            kept: Kept::default(),
            touches: Vec::new(),
        }
    }

    fn leave(&mut self, bodies: [BodyKey; 2], trigger: Option<usize>, touches: &mut Touches) {
        let Some(trigger) = trigger else { return };
        for near in &mut self.touches {
            if near.touch.surface.take().is_some() {
                touches.leave(bodies[trigger], bodies[1 - trigger], numbers([self.key, near.key], trigger));
            }
        }
    }
}

impl Kept {
    /// Whether the contacts can stay as they are after both bodies have moved.
    fn lasts(&mut self, bodies: [&Body; 2]) -> bool {
        let turned = bodies.iter().map(|body| u16::from(body.drift.turned)).sum();
        let moved = bodies.iter().map(|body| u32::from(body.drift.moved)).sum();
        let turn = u16::from(self.turn).saturating_sub(turned) as u8;
        if turn == 0 {
            return false;
        }
        *self = Self { turn, way: u32::from(self.way).saturating_sub(moved) as u16 };
        self.way > 0
    }
}

/// Stands for the numbers of pieces where nobody looks at them.
const WHOLE: [u32; 2] = [0; 2];

/// The numbers of the piece of a trigger and of the one that touches it.
fn numbers(pieces: [PieceKey; 2], trigger: usize) -> [u32; 2] {
    [pieces[trigger], pieces[1 - trigger]].map(PieceKey::number)
}

/// How much of a slack is left after both together moved some steps. There is none if the next step could use it up.
fn slack_left(slack: u16, moved: u32) -> Option<u16> {
    let left = u32::from(slack).checked_sub(moved)?;
    (left > moved).then_some(left as u16)
}

/// How far two bodies may move while the contacts of their pieces stay as they are, in steps of [`Drift::moved`].
fn longest_kept_way(bodies: [&Body; 2]) -> u16 {
    let reach = Drift::meters(bodies.iter().map(|body| f32::from(body.drift.reach)).sum());
    let moving = bodies.into_iter().filter(|body| body.motion.is_some());
    Drift::steps(moving.map(|body| body.radius * KEPT_WAY).fold(reach, f32::min))
}
