//! The way behind the next point, which is looked for before somebody is there.

use f4_core::maths;
use f4_navigation::{Facing, Path, follow::track::Track, walk::angles::wrapped};

use super::{
    Patrol, Patroller, Visit,
    point::{Post, heading_at_end},
};
use crate::packages::{
    places::Surroundings,
    tree::walk::{
        follow::SearchKey,
        order::{Aim, Order},
    },
};

/// What is known of the way behind the next point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ahead {
    /// Whether searches go on.
    pub is_searching: bool,
    /// The search for a way from this point to the next, which shows in which direction one comes there.
    pub arrival: Option<Sought>,
    /// The search for the way from there to the one after it, which shows in which direction one leaves.
    pub departure: Option<Sought>,
    /// The search for the way to the next point itself. It begins once both directions are known.
    pub next: Option<Sought>,
    /// That way, once it was found.
    pub path: Option<Path>,
}

/// A way that somebody looks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sought {
    /// What is asked for.
    pub order: Order,
    /// The search for it, if it has begun.
    pub search: Option<SearchKey>,
}

impl Sought {
    /// Begins to look for a way.
    fn new(order: Order, patroller: &mut impl Patroller) -> Self {
        Self { order, search: Some(patroller.prepare(&order)) }
    }

    /// Whether an answer is for this.
    fn is(sought: Option<Self>, search: SearchKey) -> bool {
        sought.and_then(|sought| sought.search) == Some(search)
    }
}

impl Ahead {
    /// Begins all searches again that went on when the game was saved.
    pub(super) fn after_loading(&mut self, patroller: &mut impl Patroller) {
        let sought = [&mut self.next, &mut self.arrival, &mut self.departure];
        if self.path.is_none() {
            for sought in sought.into_iter().flatten() {
                *sought = Sought::new(sought.order, patroller);
                self.is_searching = true;
            }
        }
    }
}

impl Patrol {
    /// Begins to look for the way from the current point to the next.
    ///
    /// If somebody does not stop at that one either, they have to go through it in a good direction. Then it takes the ways
    /// before and behind it first.
    pub(super) fn look_further<W: Surroundings, P: Patroller>(&mut self, repeats: bool, visit: &mut Visit<'_, W, P>) {
        if visit.patroller.sentry().is_flying() {
            return;
        }
        let current = self.current(visit);
        let (one, two) = (self.later(1, repeats, visit), self.later(2, repeats, visit));
        let (Some((_, current)), Some((_, one))) = (current, one) else { return };
        let radius = self.radius_of_point(visit);
        let way = self.way.and_then(|way| visit.patroller.order(way));
        let start_heading = way.map(|way| heading_at_end(&way).unwrap_or(current.heading));
        let to_one = Order { start: Some(current.place), start_heading, ..one.order(radius, visit.patroller) };
        if let Some((_, two)) = two
            && self.passes_by(&one, visit)
        {
            let to_two = Order { start: Some(one.place), ..two.order(radius, visit.patroller) };
            self.ahead.is_searching = true;
            self.ahead.arrival = Some(Sought::new(to_one, visit.patroller));
            self.ahead.departure = Some(Sought::new(to_two, visit.patroller));
        } else if let Some(way) = way
            && self.passes_by(&current, visit)
        {
            let aim = Some(Aim { at: Facing::Heading(one.heading), tolerance: None });
            let order = Order { aim, starts_moving: way.end_pace > 0.0, ..to_one };
            self.ahead.is_searching = true;
            self.ahead.next = Some(Sought::new(order, visit.patroller));
        }
    }

    /// Takes the answers of searches. Says whether the last one that came was of use.
    pub(super) fn take_answers<W: Surroundings, P: Patroller>(
        &mut self,
        current: &Post,
        repeats: bool,
        visit: &mut Visit<'_, W, P>,
    ) -> bool {
        let mut was_useful = true;
        while self.ahead.is_searching
            && let Some((search, path)) = visit.patroller.answer()
        {
            let is_arrival = Sought::is(self.ahead.arrival, search);
            if is_arrival || Sought::is(self.ahead.departure, search) {
                was_useful = false;
                let Some(path) = path else { continue };
                // The way that comes to the point ends there, and the other one begins there.
                let direction = Track::new(&path.points).tangent(if is_arrival { 1.0 } else { 0.0 });
                let heading = direction.and_then(|direction| maths::heading(direction.with_z(0.0)));
                was_useful = match self.ahead.next {
                    None => self.choose_heading(current, heading, repeats, visit),
                    Some(next) => heading.is_some_and(|heading| {
                        self.blend_headings(next.order, heading, is_arrival, visit);
                        true
                    }),
                };
                if is_arrival {
                    self.ahead.arrival = None;
                } else {
                    self.ahead.departure = None;
                }
            } else if Sought::is(self.ahead.next, search) && path.is_some() {
                (self.ahead.path, self.ahead.is_searching) = (path, false);
                visit.patroller.cancel_searches();
            }
        }
        was_useful
    }

    /// Notes the first of both directions for the way to the next point. Without one, it is that of the point.
    fn choose_heading<W: Surroundings, P: Patroller>(
        &mut self,
        current: &Post,
        heading: Option<f32>,
        repeats: bool,
        visit: &Visit<'_, W, P>,
    ) -> bool {
        let Some((_, one)) = self.later(1, repeats, visit) else { return false };
        let way = self.way.and_then(|way| visit.patroller.order(way));
        let order = Order {
            start: Some(current.place),
            start_heading: way.map(|way| heading_at_end(&way).unwrap_or(current.heading)),
            aim: Some(Aim { at: Facing::Heading(heading.unwrap_or(one.heading)), tolerance: None }),
            end_pace: 1.0,
            ..one.order(self.radius_of_point(visit), visit.patroller)
        };
        self.ahead.next = Some(Sought { order, search: None });
        true
    }

    /// Looks for the way to the next point, now that both directions are known there. It is halfway between them, unless
    /// they are too different. Then it is the one in which somebody leaves.
    fn blend_headings<W, P: Patroller>(
        &mut self,
        next: Order,
        heading: f32,
        is_arrival: bool,
        visit: &mut Visit<'_, W, P>,
    ) {
        /// Up to which angle there is a middle, in degrees.
        const GREATEST_TURN: f32 = 115.0;

        let known = heading_at_end(&next).unwrap_or(heading);
        let [arrival, departure] = if is_arrival { [heading, known] } else { [known, heading] }.map(wrapped);
        let turn = wrapped(departure - arrival);
        let heading = if turn.abs() < GREATEST_TURN.to_radians() { arrival + turn * 0.5 } else { departure };
        let way = self.way.and_then(|way| visit.patroller.order(way));
        let order = Order {
            aim: Some(Aim { at: Facing::Heading(heading), tolerance: None }),
            starts_moving: way.is_some_and(|way| way.end_pace > 0.0),
            ..next
        };
        self.ahead.next = Some(Sought::new(order, visit.patroller));
    }

    /// Forgets what is known of the way behind the next point.
    pub(super) fn forget_ahead<W, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        if self.ahead.is_searching {
            visit.patroller.cancel_searches();
        }
        self.ahead = Ahead::default();
    }

    /// Takes the way that was made ready, and goes to the current point.
    pub(super) fn take_way_ahead<W: Surroundings, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        self.leave_marker(visit);
        if visit.patroller.mount(visit.scene.inputs.rides) || visit.patroller.sentry().is_taking_off_or_landing() {
            return;
        }
        if let Some(next) = self.ahead.next.take() {
            self.way = Some(visit.patroller.change_to(next.order, self.ahead.path.take()));
        }
        let post = self.current(visit).map(|(_, post)| post);
        if let Some(post) = &post {
            self.passes = self.passes_by(post, visit);
        }
        if let Some(point) = self.route.current() {
            visit.patroller.set_target(point);
        }
        self.set_speed(post.as_ref(), self.way.filter(|_| self.passes), visit);
        self.route.stage = super::Stage::Travels;
    }
}
