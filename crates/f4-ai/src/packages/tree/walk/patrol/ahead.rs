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
    pub arrival: Option<SearchKey>,
    /// The search for the way from there to the one after it, which shows in which direction one leaves.
    pub departure: Option<SearchKey>,
    /// What is asked for the way to the next point.
    pub next: Option<Order>,
    /// The search for that way.
    pub search: Option<SearchKey>,
    /// That way, once it was found.
    pub path: Option<Path>,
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
            self.ahead.arrival = Some(visit.patroller.prepare(&to_one));
            self.ahead.departure = Some(visit.patroller.prepare(&to_two));
        } else if let Some(way) = way
            && self.passes_by(&current, visit)
        {
            let aim = Some(Aim { at: Facing::Heading(one.heading), tolerance: None });
            let order = Order { aim, starts_moving: way.end_pace > 0.0, ..to_one };
            self.ahead.is_searching = true;
            self.ahead.search = Some(visit.patroller.prepare(&order));
            self.ahead.next = Some(order);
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
            let search = Some(search);
            let is_arrival = search == self.ahead.arrival;
            if is_arrival || search == self.ahead.departure {
                was_useful = false;
                let Some(path) = path else { continue };
                // The way that comes to the point ends there, and the other one begins there.
                let direction = Track::new(&path.points).tangent(if is_arrival { 1.0 } else { 0.0 });
                let heading = direction.and_then(|direction| maths::heading(direction.with_z(0.0)));
                was_useful = match self.ahead.next {
                    None => self.choose_heading(current, heading, repeats, visit),
                    Some(next) => heading.is_some_and(|heading| {
                        self.blend_headings(next, heading, is_arrival, visit);
                        true
                    }),
                };
                if is_arrival {
                    self.ahead.arrival = None;
                } else {
                    self.ahead.departure = None;
                }
            } else if search == self.ahead.search && path.is_some() {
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
        self.ahead.next = Some(Order {
            start: Some(current.place),
            start_heading: way.map(|way| heading_at_end(&way).unwrap_or(current.heading)),
            aim: Some(Aim { at: Facing::Heading(heading.unwrap_or(one.heading)), tolerance: None }),
            end_pace: 1.0,
            ..one.order(self.radius_of_point(visit), visit.patroller)
        });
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
        self.ahead.search = Some(visit.patroller.prepare(&order));
        self.ahead.next = Some(order);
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
            self.way = Some(visit.patroller.change_to(next, self.ahead.path.take()));
        }
        if let Some((point, post)) = self.current(visit) {
            self.passes = self.passes_by(&post, visit);
            visit.patroller.set_target(point);
            self.set_speed(&post, self.way.filter(|_| self.passes), visit);
        }
        self.route.stage = super::Stage::Travels;
    }
}
