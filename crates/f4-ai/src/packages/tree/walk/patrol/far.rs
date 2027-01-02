//! Patrols where the player is not close. There, the game only looks after people now and then.

use f4_world::ReferenceKey;

use super::{Patrol, Patroller, Visit};
use crate::packages::{
    places::Surroundings,
    tree::{
        Outcome,
        walk::{order::Order, route::Stage},
    },
};

impl Patrol {
    pub(super) fn go_on_far<W: Surroundings, P: Patroller>(
        &mut self,
        visit: &mut Visit<'_, W, P>,
        first: impl FnOnce() -> Option<ReferenceKey>,
    ) {
        /// If the player sleeps for longer than so many hours, nobody goes on.
        const MOST_HOURS: u32 = 24;
        const HOUR: u32 = 3600;
        /// How often somebody can set out, arrive or leave at once.
        const MOST_STEPS: u32 = 10_000;

        if self.ahead.is_searching {
            self.forget_ahead(visit);
        }
        let mut first = Some(first);
        let mut left = visit.scene.seconds_since;
        let goes_on = visit.scene.player_sleeps.div_ceil(HOUR) <= MOST_HOURS;
        // If all ways are refused, nobody would ever stop to go around without using any time.
        let mut steps = 0..MOST_STEPS;
        while goes_on && left > 0.0 && steps.next().is_some() {
            match self.route.stage {
                Stage::Stays => left = self.stay_far(left, visit),
                Stage::Travels => left = self.travel_far(left, visit),
                Stage::Begins | Stage::SetsOut => {
                    if self.route.stage == Stage::Begins
                        && let Some(first) = first.take()
                    {
                        self.begin(visit, first);
                    }
                    if !self.route.has_points() {
                        break;
                    }
                    self.set_out_far(visit);
                    if visit.outcome != Outcome::Continues {
                        break;
                    }
                }
            }
        }
        self.fly_far(visit);
    }

    /// Flies if the current point is in the sky, and does not otherwise.
    fn fly_far<W, P: Patroller>(&self, visit: &mut Visit<'_, W, P>) {
        let sentry = visit.patroller.sentry();
        if sentry.is_deleted || !sentry.is_flier {
            return;
        }
        let is_in_sky = self.current(visit).is_some_and(|(_, post)| post.is_in_sky);
        if is_in_sky && !sentry.is_flying() {
            visit.patroller.take_off();
        } else if !is_in_sky && sentry.is_flying() {
            visit.patroller.stop_flying();
        }
    }

    /// Sets out for the current point. While the player sleeps, nobody needs a way.
    fn set_out_far<W: Surroundings, P: Patroller>(&mut self, visit: &mut Visit<'_, W, P>) {
        let Some((point, post)) = self.current(visit) else {
            visit.outcome = Outcome::Failed;
            return;
        };
        visit.patroller.set_target(point);
        if visit.scene.player_sleeps == 0 && !visit.patroller.mount(visit.scene.inputs.rides) {
            let order = Order { aim: post.aim(visit.scene.settings.marker_angle), ..post.order_far(visit.patroller) };
            self.way = Some(visit.patroller.ask(&order));
        }
        self.route.stage = Stage::Travels;
    }

    /// Goes on to the current point, and gives how many seconds are left then.
    fn travel_far<W: Surroundings, P: Patroller>(&mut self, seconds: f32, visit: &mut Visit<'_, W, P>) -> f32 {
        let Some((point, post)) = self.current(visit) else {
            visit.outcome = Outcome::Failed;
            return 0.0;
        };
        let player_sleeps = visit.scene.player_sleeps > 0;
        if !player_sleeps && visit.patroller.on_way().has_failed {
            self.set_out_far(visit);
            return 0.0;
        }
        self.set_speed(&post, None, visit);
        if !player_sleeps {
            if !visit.patroller.on_way().is_done {
                return 0.0;
            }
            self.arrive_far();
            return seconds;
        }
        let place = visit.patroller.sentry().place;
        let distance = if place.space == post.place.space {
            Some(place.position.distance(post.place.position))
        } else {
            visit.patroller.distance_through_doors(point)
        };
        let Some(distance) = distance else { return 0.0 };
        self.arrive_far();
        let speed = visit.patroller.speed().max(1.0);
        if visit.patroller.warp_to(point) { seconds - distance / speed } else { 0.0 }
    }

    fn arrive_far(&mut self) {
        (self.route.seconds_there, self.route.stage) = (0.0, Stage::Stays);
    }

    /// Stays at the current point, and gives how many seconds are left after that.
    fn stay_far<W: Surroundings, P: Patroller>(&mut self, seconds: f32, visit: &mut Visit<'_, W, P>) -> f32 {
        /// Points that are closer than this count as one.
        const SAME: f32 = 0.001;

        let Some((point, post)) = self.current(visit) else {
            visit.outcome = Outcome::Failed;
            return 0.0;
        };
        let inputs = visit.scene.inputs;
        let seconds_there = post.seconds_there(inputs.seconds_at_points, visit.scene.settings.seconds_at_furniture);
        let wait = (seconds_there - self.route.seconds_there).max(0.0);
        let mut left = seconds - wait;
        if left <= 0.0 {
            self.route.seconds_there += seconds;
            return left;
        }
        if !self.route.advance(inputs.repeats, false, visit.patroller) {
            self.is_done = true;
            visit.outcome = Outcome::Succeeded;
            return 0.0;
        }
        // Otherwise this would never end.
        let next = self.current(visit);
        if next.is_some_and(|(_, next)| next.place.position.distance_squared(post.place.position) < SAME) {
            left = 0.0;
        }
        if self.route.current() == Some(point) {
            self.arrive_far();
            if wait <= 0.0 {
                left = 0.0;
            }
        } else {
            self.set_out_far(visit);
        }
        left
    }
}
