//! Patrols close to the player.

use f4_world::ReferenceKey;

use super::{Patrol, Patroller, Visit, point::Post};
use crate::{
    life::Flight,
    packages::{
        places::{Kind, Surroundings},
        tree::{
            Outcome, Turn,
            walk::{order::Order, route::Stage},
        },
    },
};

impl Patrol {
    pub(super) fn go_on_near<W: Surroundings, P: Patroller>(
        &mut self,
        visit: &mut Visit<'_, W, P>,
        first: impl FnOnce() -> Option<ReferenceKey>,
        turn: &mut Turn,
    ) {
        let sentry = visit.patroller.sentry();
        if !sentry.is_busy_with_furniture && !sentry.can_move {
            return;
        }
        if self.takes_off {
            if sentry.can_take_off {
                if sentry.has_model {
                    visit.patroller.take_off();
                    self.takes_off = false;
                }
                return;
            }
            self.takes_off = false;
        }
        if self.is_done {
            self.stay(visit);
        } else if self.sits_down {
            self.go_on_sitting_down(visit);
        } else if !self.patrol(visit, first) {
            return;
        }
        if !self.passes {
            turn.controls_speed_at_goal = true;
        }
    }

    /// Goes on with using furniture. Once somebody is on it, they have arrived.
    fn go_on_sitting_down<W: Surroundings, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        let sentry = visit.patroller.sentry();
        if sentry.is_seated && self.is_at_furniture(sentry.furniture, visit) {
            self.sits_down = false;
            self.arrive(visit);
        } else {
            visit.patroller.go_on_sitting_down();
            self.way = visit.patroller.way();
        }
    }

    /// Whether furniture is the current point. Nobody is at none, if the point is gone as well.
    fn is_at_furniture<W, P: Patroller>(&self, furniture: Option<ReferenceKey>, _: &Visit<'_, W, P>) -> bool {
        self.route.current() == furniture
    }

    /// Goes on with the patrol itself. Says whether nothing else has to be done first.
    fn patrol<W: Surroundings, P: Patroller>(
        &mut self,
        visit: &mut Visit<'_, W, P>,
        first: impl FnOnce() -> Option<ReferenceKey>,
    ) -> bool {
        if self.route.stage == Stage::Begins {
            self.begin(visit, first);
            if self.route.has_points() {
                self.route.stage = Stage::SetsOut;
            }
        }
        let sentry = visit.patroller.sentry();
        if sentry.is_on_furniture && !self.is_at_furniture(sentry.chosen_furniture, visit) {
            visit.patroller.get_up();
            return true;
        }
        if self.way.is_some() && visit.patroller.on_way().walks && !visit.patroller.is_way_valid() {
            return true;
        }
        if self.route.stage != Stage::SetsOut {
            let way = visit.patroller.way();
            if way.is_none() || way != self.way {
                self.set_out(true, visit);
            }
        }
        if sentry.is_flier && self.has_to_fly_otherwise(visit) {
            return false;
        }
        if self.route.has_points() {
            match self.route.stage {
                Stage::SetsOut => self.begin_to_travel(visit),
                Stage::Travels => self.travel(visit),
                Stage::Stays => self.stay(visit),
                Stage::Begins => {}
            }
        }
        true
    }

    /// Takes off for a point in the sky, or lands for one on the ground, and says whether that has to be done first.
    fn has_to_fly_otherwise<W, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) -> bool {
        let Some((point, post)) = self.current(visit) else { return false };
        let sentry = visit.patroller.sentry();
        let is_right = if post.is_in_sky { sentry.flight == Flight::Cruising } else { !sentry.is_flying() };
        if is_right {
            return false;
        }
        self.route.stage = Stage::SetsOut;
        if sentry.flight == Flight::Cruising {
            visit.patroller.land_at(point);
        } else {
            visit.patroller.get_up();
        }
        true
    }

    /// Goes to the current point, unless somebody is already there. Then it takes the next one, once the way to it is known.
    fn begin_to_travel<W: Surroundings, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        let repeats = visit.scene.inputs.repeats;
        if let Some(current) = self.current(visit)
            && self.is_at_point(current, visit)
        {
            if self.ahead.is_searching {
                if self.take_answers(&current.1, repeats, visit) && self.ahead.path.is_none() {
                    return;
                }
            } else {
                self.look_further(repeats, visit);
                if self.ahead.is_searching {
                    return;
                }
            }
            if self.ahead.path.is_none() && self.passes_by(&current.1, visit) {
                self.route.advance(repeats, true, visit.patroller);
            }
        }
        if self.ahead.path.is_none() {
            self.set_out(false, visit);
            return;
        }
        self.take_way_ahead(visit);
        self.forget_ahead(visit);
        if self.route.advance(repeats, false, visit.patroller) {
            self.look_further(repeats, visit);
        }
    }

    /// Sets out for the current point. If it has to be, this does not ask whether there is time for another search.
    pub(super) fn set_out<W: Surroundings, P: Patroller>(&mut self, has_to: bool, visit: &mut Visit<'_, W, P>) {
        let has_passed = std::mem::take(&mut self.passes);
        self.leave_marker(visit);
        if visit.patroller.mount(visit.scene.inputs.rides)
            || visit.patroller.sentry().is_taking_off_or_landing()
            || !(has_to || visit.patroller.may_set_out())
        {
            return;
        }
        let Some((point, post)) = self.current(visit) else {
            visit.outcome = Outcome::Failed;
            return;
        };
        visit.patroller.set_target(point);
        visit.patroller.count_search();
        let sentry = visit.patroller.sentry();
        let aim = if sentry.looks_at_something { None } else { post.aim(visit.scene.settings.marker_angle) };
        self.passes = self.passes_by(&post, visit);
        let order = Order {
            aim,
            start_heading: has_passed.then_some(sentry.heading),
            ..post.order(self.radius_of_point(visit), visit.patroller)
        };
        self.route.stage = Stage::Travels;
        let way = visit.patroller.ask(&order);
        self.way = Some(way);
        self.set_speed(&post, self.passes.then_some(way), visit);
    }

    /// Goes on to the current point.
    fn travel<W: Surroundings, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        let on_way = visit.patroller.on_way();
        if visit.patroller.way() == self.way && on_way.has_failed {
            self.set_out(false, visit);
            return;
        }
        let current = self.current(visit);
        if let Some((point, post)) = current {
            self.set_speed(&post, None, visit);
            if post.kind == Kind::Furniture {
                self.sits_down = true;
                visit.patroller.sit_down(point);
                return;
            }
        }
        match current {
            Some(current) if self.passes => self.pass(current, on_way.is_done, visit),
            _ if on_way.is_done => self.arrive(visit),
            _ => {}
        }
    }

    /// Goes on behind a point without stopping, if the way there is known in time.
    fn pass<W: Surroundings, P: Patroller>(
        &mut self,
        current: (ReferenceKey, Post),
        is_there: bool,
        visit: &mut Visit<'_, W, P>,
    ) {
        let repeats = visit.scene.inputs.repeats;
        let was_useful = self.take_answers(&current.1, repeats, visit);
        let mut sets_out = false;
        let mut is_over = false;
        // Who is there has to go on at once. Who is only close still has time, if something is known of the way.
        let is_late = if is_there {
            self.ahead.path.is_none()
        } else {
            self.ahead.next.is_none() && self.is_at_point(current, visit)
        };
        if is_there && self.ahead.path.is_some() && self.route.advance(repeats, false, visit.patroller) {
            self.take_way_ahead(visit);
            sets_out = true;
        } else if is_late {
            if self.route.advance(repeats, true, visit.patroller) {
                self.set_out(false, visit);
                sets_out = true;
            } else if is_there {
                (self.is_done, is_over) = (true, true);
                visit.outcome = Outcome::Succeeded;
            }
        }
        if sets_out || is_over || !was_useful {
            self.forget_ahead(visit);
        }
        if sets_out {
            self.look_further(repeats, visit);
        }
    }

    /// Begins to stay at the current point.
    fn arrive<W, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        (self.route.seconds_there, self.route.stage) = (0.0, Stage::Stays);
        visit.patroller.look_ahead();
        if self.current(visit).is_none_or(|(_, post)| post.kind != Kind::IdleMarker) {
            visit.patroller.forget_pause();
        }
    }

    /// Stays at the current point, and goes on when it is time.
    fn stay<W: Surroundings, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        let inputs = visit.scene.inputs;
        let Some((point, post)) = self.current(visit) else {
            if self.route.advance(inputs.repeats, false, visit.patroller) {
                self.set_out(false, visit);
            } else {
                self.finish(visit);
            }
            return;
        };
        if visit.patroller.way() != self.way {
            self.way = None;
        }
        if !self.is_still_there(&post, visit) {
            self.is_done = false;
            self.set_out(false, visit);
            return;
        }
        let seconds = post.seconds_there(inputs.seconds_at_points, visit.scene.settings.seconds_at_furniture);
        if (seconds > 0.0 || self.is_done) && post.kind == Kind::IdleMarker {
            if !std::mem::replace(&mut self.uses_marker, true) {
                visit.patroller.begin_marker(point);
            }
            visit.patroller.use_marker();
            visit.patroller.keep_idle();
            self.way = visit.patroller.way();
        }
        if self.is_done {
            visit.outcome = Outcome::Succeeded;
            return;
        }
        let was_useful = self.take_answers(&post, inputs.repeats, visit);
        let mut looks_further = self.route.seconds_there <= 0.0;
        self.route.seconds_there += visit.scene.seconds;
        if seconds <= self.route.seconds_there && !self.ahead.is_searching {
            looks_further |= self.leave(point, visit);
        }
        if looks_further || !was_useful {
            self.forget_ahead(visit);
        }
        if looks_further {
            // The original passes on whether they ride, and not whether they go on forever.
            self.look_further(inputs.rides, visit);
        }
    }

    /// Goes on to the next point. Says whether that is on a way that was ready.
    fn leave<W: Surroundings, P: Patroller>(&mut self, from: ReferenceKey, visit: &mut Visit<'_, W, P>) -> bool {
        if !self.route.advance(visit.scene.inputs.repeats, false, visit.patroller) {
            self.finish(visit);
            return false;
        }
        self.leave_marker(visit);
        if self.route.current() == Some(from) {
            self.arrive(visit);
            self.is_done = true;
        } else if self.ahead.path.is_some() {
            self.take_way_ahead(visit);
            return true;
        } else {
            self.set_out(false, visit);
        }
        false
    }

    /// Whether somebody is still at the point to which they have gone.
    fn is_still_there<W: Surroundings, P: Patroller>(&self, post: &Post, visit: &Visit<'_, W, P>) -> bool {
        let sentry = visit.patroller.sentry();
        let Some(way) = self.way else { return false };
        if sentry.is_flying() {
            return false;
        }
        if sentry.is_busy_with_furniture && self.is_at_furniture(sentry.furniture, visit) {
            return true;
        }
        let distance = self.radius_of_point(visit) + visit.scene.settings.slack;
        visit.patroller.order(way).is_some_and(|order| order.goal.is_close(&post.place, distance))
    }

    /// Notes that somebody is at the end of their patrol.
    fn finish<W, P>(&mut self, visit: &mut Visit<'_, W, P>) {
        self.is_done = true;
        visit.outcome = Outcome::Succeeded;
    }

    /// Ends what somebody does at an idle marker, if they do.
    pub(super) fn leave_marker<W, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        if std::mem::take(&mut self.uses_marker) {
            visit.patroller.leave_marker();
        }
    }
}
