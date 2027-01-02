//! Somebody goes along with a leader, and not just behind them.

use f4_core::random::Random;
use glam::Vec3;

use super::{Companion, FACING, Follow, LeadingPerson, ahead::where_soon, near::Frame};
use crate::packages::tree::walk::order::{Aim, Order, Where};

/// Where the three are from each other: the follower, the leader, and where the leader goes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Triangle {
    pub to_goal: Vec3,
    pub from_leader_to_goal: Vec3,
    pub to_leader: Vec3,
    /// The distance between the follower and the leader, squared.
    pub apart: f32,
    /// The distances at least and at most, squared.
    pub least: f32,
    pub most: f32,
}

impl Triangle {
    /// Whether the follower is close to the leader, and in their way.
    pub fn is_ahead(&self) -> bool {
        self.apart < self.least && self.to_leader.dot(self.from_leader_to_goal) < 0.0
    }
}

impl Follow {
    /// Goes along with the leader. Says whether the frame goes on.
    pub(super) fn accompany(
        &mut self,
        frame: &mut Frame<'_>,
        person: &LeadingPerson,
        is_ahead: &mut bool,
        companion: &mut impl Companion,
        random: &mut Random,
    ) -> bool {
        let Frame { leader, follower, settings, zones, .. } = *frame;
        let leader_walks = person.is_walking();
        let mut goal = frame.target;
        if self.is_leader_free && leader_walks {
            goal = where_soon(&person.body, settings.seconds_ahead, zones.least);
        }
        let to_leader = leader.place.position - follower.place.position;
        let triangle = Triangle {
            to_goal: goal - follower.place.position,
            from_leader_to_goal: goal - leader.place.position,
            to_leader,
            apart: to_leader.length_squared(),
            least: zones.least * zones.least,
            most: zones.most * zones.most,
        };
        if self.is_leader_free {
            self.look_ahead(frame, person, goal, &triangle, is_ahead, companion);
        }

        let ends_near_target = frame.needs_way
            && self.way.is_some()
            && companion.order_mut().is_some_and(|order| order.goal.is_close(&frame.target(), zones.least));
        let walks_freely = self.is_leader_free && leader_walks;
        let Triangle { to_goal, from_leader_to_goal, apart, least, most, .. } = triangle;
        let is_in_range = apart <= most && (apart >= least || (walks_freely && !frame.is_done && self.way.is_some()));
        if is_in_range && ends_near_target {
            return true;
        }
        let is_behind = to_goal.length_squared() >= from_leader_to_goal.length_squared() && apart >= least;
        if !is_behind && !walks_freely {
            self.stay(&triangle, settings.room_part, companion);
            return true;
        }
        if !frame.needs_way || companion.mount(self.inputs.rides) {
            return true;
        }
        if !self.waits_no_longer(frame, person, &triangle, companion, random) {
            return false;
        }
        self.drop_next(companion);
        let end = Where { position: goal, ..leader.place };
        let radius = if self.is_leader_free { follower.path_radius } else { zones.least };
        let faces_leader = !self.is_leader_free && (!leader_walks || zones.squared <= most);
        let start_heading = follower.is_walking().then_some(follower.body.angles.z);
        let order = Order {
            start_heading,
            goes_on: most >= apart,
            ..beside_order(end, person, &triangle, radius, Some(faces_leader))
        };
        companion.set_gait(frame.gait(person));
        self.way = companion.go(&order);
        self.delay = None;
        self.way.is_some()
    }

    /// Stands still, as somebody is near enough. They go on if they are close in front of a leader who comes this way.
    fn stay(&mut self, triangle: &Triangle, room_part: f32, companion: &mut impl Companion) {
        let makes_room = self.is_leader_free
            && triangle.apart < triangle.least * room_part
            && triangle.to_goal.dot(triangle.to_leader) < 0.0;
        if !makes_room {
            companion.stop();
            self.way = None;
        }
        self.drop_next(companion);
        self.delay = None;
    }

    /// Whether somebody sets out now. Who is near a leader who begins to walk waits for a moment, unless that one is
    /// about to bump into them.
    fn waits_no_longer(
        &mut self,
        frame: &Frame<'_>,
        person: &LeadingPerson,
        triangle: &Triangle,
        companion: &mut impl Companion,
        random: &mut Random,
    ) -> bool {
        let Frame { leader, follower, settings, seconds, .. } = frame;
        if !companion.may_search() {
            return false;
        }
        if !self.is_leader_free || triangle.apart > triangle.most || self.way.is_some() {
            return true;
        }
        if !person.is_walking() {
            self.delay = None;
            return false;
        }
        let way = triangle.from_leader_to_goal * settings.bump_part;
        let bumps = meets(leader.place.position, way, follower.place.position, follower.path_radius);
        let mut sets_out = false;
        let delay = match self.delay {
            Some(delay) => {
                sets_out = delay - seconds <= 0.0;
                delay - seconds
            }
            None if person.pace() > 1.0 => settings.least_delay,
            None => (settings.most_delay - settings.least_delay) * random.unit() + settings.least_delay,
        };
        self.delay = Some(delay).filter(|_| !bumps);
        sets_out || bumps
    }
}

/// What is asked for when somebody goes along with a leader. They stop a little before the goal.
///
/// `faces_leader` is nothing if it does not matter where they look at the end. Otherwise they look at the leader, or
/// where that one goes.
pub(super) fn beside_order(
    end: Where,
    person: &LeadingPerson,
    triangle: &Triangle,
    radius: f32,
    faces_leader: Option<bool>,
) -> Order {
    /// How far before the goal they stop.
    const BEFORE: f32 = 10.0;

    let position = end.position - f4_core::maths::direction(triangle.to_goal) * BEFORE;
    let at = |faces_leader| {
        if faces_leader {
            f4_navigation::Facing::Toward(person.body.position)
        } else {
            f4_navigation::Facing::Heading(person.body.motion.direction.z)
        }
    };
    Order {
        aim: faces_leader.map(|faces_leader| Aim { at: at(faces_leader), tolerance: Some(FACING) }),
        ignores: Some(person.mover),
        is_soft: person.is_walking(),
        ..Order::new(Where { position, ..end }, radius)
    }
}

/// Whether somebody who goes a way comes into a circle on the ground, now or later on the same line.
fn meets(start: Vec3, way: Vec3, center: Vec3, radius: f32) -> bool {
    let (way, offset) = (way.truncate(), (start - center).truncate());
    let (a, b, c) = (way.length_squared(), 2.0 * offset.dot(way), offset.length_squared() - radius * radius);
    let discriminant = b * b - 4.0 * a * c;
    discriminant > 0.0 && (-b - discriminant.sqrt()) * (1.0 / (2.0 * a)) >= 0.0
}
