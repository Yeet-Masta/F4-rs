//! The next way of somebody who goes along with a leader that follows no way, such as the player.
//!
//! Nobody knows where such a leader goes. So people go to where the leader will soon be if they go on like now, and have
//! the next way ready before they get there. If the leader turns away, the next way leads away from the present one.

use std::f32::consts::{PI, TAU};

use f4_core::maths;
use f4_navigation::{
    Facing, Path, PathPoint,
    follow::track::{Mark, Nearness, Track, Way},
    walk::{Body, angles, speed},
};
use glam::{Quat, Vec3};

use super::{
    Companion, Follow, FollowSettings, LeadingPerson, SearchKey,
    beside::{Triangle, beside_order},
    near::Frame,
};
use crate::packages::tree::walk::order::{Order, Where};

/// A way that is made ready.
#[derive(Clone, Debug, PartialEq)]
pub struct Next {
    /// What was asked for.
    pub order: Order,
    /// The search for it, until there is an answer.
    pub search: Option<SearchKey>,
    /// The way, once it is found.
    pub path: Option<Path>,
    /// The place of the present way from which it leads away. Without it, it begins at the end.
    pub joins_at: Option<Mark>,
}

/// From this angle on, the leader goes another way, in radians.
const ANOTHER_WAY: f32 = PI / 12.0;

impl Follow {
    /// Notes whether the leader follows a way.
    pub(super) fn set_leader_free(&mut self, is_free: bool, companion: &mut impl Companion) {
        if self.is_leader_free && !is_free {
            self.drop_next(companion);
            self.delay = None;
        }
        self.is_leader_free = is_free;
    }

    /// Forgets the next way. So they stop at the end of the present one.
    pub(super) fn drop_next(&mut self, companion: &mut impl Companion) {
        self.next = None;
        if self.way.is_some()
            && let Some(order) = companion.order_mut()
        {
            (order.end_pace, order.goes_on) = (0.0, false);
        }
    }

    /// Looks for the next way, and takes it if it is time for that.
    pub(super) fn look_ahead(
        &mut self,
        frame: &mut Frame<'_>,
        person: &LeadingPerson,
        goal: Vec3,
        triangle: &Triangle,
        is_ahead: &mut bool,
        companion: &mut impl Companion,
    ) {
        if let Some(next) = &self.next
            && (companion.mount(self.inputs.rides) || !next.is_good(person, triangle.least))
        {
            self.drop_next(companion);
        }
        self.take_answer(frame, companion);
        if self.way.is_none() {
            return;
        }
        *is_ahead = triangle.is_ahead();
        if frame.is_done {
            frame.needs_way = match self.next.take() {
                Some(next) if next.path.is_some() => {
                    // There is nothing left of the old way that it could lead away from.
                    self.change_to(Next { joins_at: None, ..next }, companion);
                    false
                }
                next => {
                    self.next = next;
                    !frame.waits
                }
            };
        } else if self.next.is_none() {
            self.next = self.plan(frame, person, goal, triangle, *is_ahead, companion);
        }
    }

    /// Takes the answer to the last search, if there is one.
    fn take_answer(&mut self, frame: &mut Frame<'_>, companion: &mut impl Companion) {
        let Some(next) = &mut self.next else { return };
        let Some(answer) = next.search.and_then(|search| companion.prepared(search)) else { return };
        let Some(path) = answer else {
            self.drop_next(companion);
            return;
        };
        (next.path, next.search) = (Some(path), None);
        let leads_away = next.joins_at.is_some() && self.way.is_some() && !frame.is_done;
        if leads_away && let Some(next) = self.next.take() {
            self.change_to(next, companion);
            frame.needs_way = false;
        }
        if self.way.is_some()
            && let Some(order) = companion.order_mut()
        {
            order.goes_on = true;
        }
    }

    fn change_to(&mut self, mut next: Next, companion: &mut impl Companion) {
        (next.order.end_pace, next.order.goes_on) = (0.0, false);
        self.way = Some(companion.change_to(next));
    }

    /// Asks for the next way, if the present one is nearly over, or the leader goes somewhere else.
    fn plan(
        &self,
        frame: &Frame<'_>,
        person: &LeadingPerson,
        goal: Vec3,
        triangle: &Triangle,
        is_ahead: bool,
        companion: &mut impl Companion,
    ) -> Option<Next> {
        /// How much is left of a way at least, in game units.
        const LEAST_LEFT: f32 = 10.0;

        let Frame { leader, follower, settings, zones, .. } = *frame;
        let own = *companion.order_mut()?;
        let body = &follower.body;
        let (current, wanted) = (body.motion.speed, body.at_pace(companion.way_pace()));
        let is_fast = (wanted - current).abs() < settings.speed_slack * wanted;
        let braking = speed::acceleration(&body.speeds, follower.acceleration);
        let left = companion.way_left().unwrap_or(f32::MAX);
        let to_stop = speed::Change::to_stop(if is_fast { current } else { wanted }, braking);
        let to_stop = to_stop.filter(|_| braking > 0.0).map_or(left, |change| change.distance);
        let is_almost_there =
            is_fast && to_stop.max(settings.look_ahead) * settings.readiness > (left - zones.least).max(LEAST_LEFT);

        let soon = || if is_fast { where_soon(&person.body, left / current, zones.least) } else { goal };
        let leads_away = !is_almost_there
            && !is_ahead
            && companion.way_end().is_some_and(|end| {
                turns_away(leader.place.position, end, companion.points(), triangle)
                    && goes_elsewhere(soon(), end, person, triangle, companion)
            });
        if !is_almost_there && !leads_away {
            return None;
        }
        let end = Where { position: soon(), ..leader.place };
        let radius = if triangle.apart <= triangle.most { follower.path_radius } else { zones.least };
        let leader_walks = person.is_walking();
        let faces_leader = (settings.always_faces || leader_walks).then_some(!leader_walks);
        let mut order = Order { starts_moving: true, ..beside_order(end, person, triangle, radius, faces_leader) };
        if leader_walks {
            order.end_pace = 1.0;
        }
        let mut joins_at = None;
        if is_almost_there {
            order.start = Some(own.goal);
            order.start_heading = match own.aim.map(|aim| aim.at) {
                None => None,
                Some(Facing::Heading(heading)) => Some(heading),
                Some(Facing::Toward(_)) => companion.points().last().and_then(|last| maths::heading(last.tangent)),
            };
        } else {
            let (position, direction) = companion.after(to_stop).unwrap_or((follower.place.position, triangle.to_goal));
            joins_at = Some(companion.place_on_way());
            order.start = Some(Where { position, ..follower.place });
            order.start_heading = maths::heading(direction);
        }
        Some(Next { search: Some(companion.prepare(&order)), order, path: None, joins_at })
    }
}

/// Whether the leader is no longer where the way of a follower ends, nor straight behind that.
fn turns_away(leader: Vec3, end: Vec3, points: &[PathPoint], triangle: &Triangle) -> bool {
    if (end - leader).length_squared() <= triangle.least {
        return false;
    }
    match points.last().map(|last| last.tangent).filter(|&tangent| is_level(tangent)) {
        Some(tangent) => distance_from_line(leader, end, tangent) > triangle.most,
        None => true,
    }
}

/// Whether the leader will soon be somewhere else than the way of a follower leads.
fn goes_elsewhere(
    soon: Vec3,
    end: Vec3,
    person: &LeadingPerson,
    triangle: &Triangle,
    companion: &impl Companion,
) -> bool {
    if (end - soon).length_squared() <= triangle.least {
        return false;
    }
    let Some((mark, direction)) = companion.closest_on_way(soon) else { return false };
    let is_at_end = mark >= Track::new(companion.points()).end();
    is_at_end || differs(direction, person)
}

/// Whether a way leads somewhere else than the leader goes.
///
/// The original takes the three angles of the leader for a direction. Only the heading is not 0, and it counts as height.
/// So the answer has nothing to do with where the leader really goes, and is nearly always yes.
fn differs(direction: Vec3, person: &LeadingPerson) -> bool {
    angles::between(direction, Vec3::Z * person.body.motion.direction.z) > ANOTHER_WAY
}

impl Next {
    /// Whether the way still fits to what the leader does.
    fn is_good(&self, person: &LeadingPerson, least_squared: f32) -> bool {
        let Some(path) = &self.path else {
            // Who walks has another place to look at than who stands.
            return match self.order.aim.map(|aim| aim.at) {
                None => true,
                Some(Facing::Heading(_)) => person.is_walking(),
                Some(Facing::Toward(_)) => !person.is_walking(),
            };
        };
        let Some(last) = path.points.last().filter(|last| is_level(last.tangent)) else { return true };
        let leader = person.body.position;
        if (last.position - leader).length_squared() <= least_squared
            || distance_from_line(leader, last.position, last.tangent) <= least_squared
        {
            return true;
        }
        let track = Track::new(&path.points);
        let mark = track.closest(leader, 0.0, Nearness::Straight).mark;
        track.tangent(mark).is_none_or(|direction| mark != track.end() && !differs(direction, person))
    }

    /// How fast the leader could be at most where the next way begins, and how fast they sprint. The first is nothing if
    /// it leads straight on, and nothing at all is known if one of the two ways does not say where it leads.
    pub(super) fn fastest_start(
        &self,
        person: &LeadingPerson,
        points: &[PathPoint],
        settings: &FollowSettings,
    ) -> Option<(Option<f32>, f32)> {
        let track = Track::new(&self.path.as_ref()?.points);
        let end = points.last().filter(|last| is_level(last.tangent))?;
        let place = track.at_distance(0.0, settings.look_ahead, Way::Ahead, 1.0)?.mark;
        let Body { speeds, motion, turn, .. } = &person.body;
        let turning =
            [turn.z, speed::turn_acceleration(speeds, motion.speed, 1.0), speed::fastest_sprinting_turn(speeds).z];
        let heading = maths::heading(end.tangent)?;
        let fastest = track.fastest_to(place, heading, settings.look_ahead, turning);
        Some((fastest, speed::sprinting(speeds)))
    }
}

/// Whether a direction is known and not just up or down.
fn is_level(direction: Vec3) -> bool {
    direction.x != 0.0 || direction.y != 0.0
}

/// How far a point is from a line, squared.
fn distance_from_line(point: Vec3, start: Vec3, direction: Vec3) -> f32 {
    let along = (point - start).dot(direction) / direction.length_squared();
    (point - (direction * along + start)).length_squared()
}

/// Where somebody will be in some seconds if they go on and turn as they do now.
///
/// Who is slow counts as if they went at least `least` units until then. Who stands does not go anywhere.
pub(super) fn where_soon(body: &Body, seconds: f32, least: f32) -> Vec3 {
    /// Who turns slower than one degree per second goes straight on. This is in radians.
    const STRAIGHT: f32 = PI / 180.0;

    if seconds <= 0.0 {
        return body.position;
    }
    let pace = body.motion.speed.max(least / seconds);
    if pace < speed::SLOWEST {
        return body.position;
    }
    let heading = Vec3::new(0.0, 0.0, body.motion.direction.z);
    let way = (angles::direction(heading) * pace).with_z(0.0);
    let turn = body.turn.z;
    if turn.abs() < STRAIGHT {
        return body.position + way * seconds;
    }
    // They walk on a circle.
    let to_center = maths::direction(Vec3::new(way.y, -way.x, 0.0) * turn.signum());
    let radius = pace / turn.abs();
    let center = body.position + to_center * radius;
    let angle = (turn * seconds) % TAU;
    center - Quat::from_rotation_z(-angle) * to_center * radius
}
