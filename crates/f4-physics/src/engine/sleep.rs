//! When bodies come to rest, and who rests with whom.
//!
//! What rests costs nothing: no solver moves it, and nobody looks where it touches something. So everything that stands
//! still [for long enough](Motion::watch) rests, until something [wakes](super::Engine::wake_marked) it: a
//! [change](crate::Change) of one of its bodies, or something awake that comes near one.
//!
//! Bodies rest in groups, which are [islands](super::islands). Two belong to the same one if they move by themselves and
//! are near enough to touch each other, or if a joint holds them. An island rests only as a whole, and wakes as a whole. So
//! a pile lies still when the last piece of it does, and moves when somebody takes one away. What never moves, and what
//! only the game moves, connects nothing: two things on the same floor know nothing of each other.
//!
//! # Order
//!
//! - Islands are made in the order of their first motions, by the [cells](super::Engine::cells) of the solver. Their
//!   motions are in the same order, and the bodies of each in that of [`Motion::bodies`].
//! - Who listens hears of bodies that [wake](super::Engine::roused) before the contacts of a step are solved, and of those
//!   that [rest](super::Engine::rested) after all else, both in these orders.

mod groups;
mod stillness;

use glam::Vec3;
use slotmap::SecondaryMap;

pub use self::stillness::Seen;

use self::groups::Groups;
use super::{Engine, MotionKey, body::Activity, motion::Motion};
use crate::BodyKey;

impl Engine {
    /// Lets all groups rest that have stood still, or of which somebody [wants](crate::Change::Sleep) it. `joined` are the
    /// bodies that joints hold together.
    pub(super) fn lay_to_rest(&mut self, joined: &[[BodyKey; 2]]) {
        self.rested.clear();
        let awake: Vec<MotionKey> = self.moving.iter().flatten().copied().collect();
        let can_rest = |key: &MotionKey| self.motions.get(*key).is_some_and(|motion| motion.rest.is_enough());
        if self.tired.is_empty() && !awake.iter().any(can_rest) {
            return;
        }

        let places: SecondaryMap<MotionKey, usize> =
            awake.iter().enumerate().map(|(place, &motion)| (motion, place)).collect();
        let place_of = |body: BodyKey| places.get(self.bodies.get(body)?.motion?).copied();
        let mut groups = Groups::new(awake.len());
        let near = self.contacts.pairs().filter(|pair| pair.iter().all(|&body| self.moves_by_itself(body)));
        for [one, other] in near.chain(joined.iter().copied()) {
            if let (Some(one), Some(other)) = (place_of(one), place_of(other)) {
                groups.join(one, other);
            }
        }
        let wanted: Vec<_> = self.tired.iter().filter_map(|&body| Some(groups.first(place_of(body)?))).collect();

        for group in groups.all() {
            let is_wanted = group.first().is_some_and(|first| wanted.contains(first));
            let motions: Vec<_> = group.into_iter().map(|place| awake[place]).collect();
            let may_rest = |motion: &Motion| {
                if is_wanted { motion.rest.sights.is_some() } else { motion.rest.is_enough() }
            };
            if motions.iter().all(|&key| self.motions.get(key).is_some_and(may_rest)) {
                self.rest_together(&motions);
            }
        }
    }

    /// Whether a body moves as it is pushed, and not only as the game wants.
    fn moves_by_itself(&self, body: BodyKey) -> bool {
        self.motion_of(body).is_some_and(|(_, motion)| !motion.is_keyframed())
    }

    /// Puts motions that are awake into a new island.
    fn rest_together(&mut self, motions: &[MotionKey]) {
        let island = self.islands.add();
        for &key in motions {
            let Some(motion) = self.motions.get_mut(key) else { continue };
            motion.stop();
            let bodies = motion.bodies.clone();
            self.stop_motion(key);
            self.islands.join(island, &bodies);
            for key in bodies {
                let Some(body) = self.bodies.get_mut(key) else { continue };
                body.activity = Activity::Resting(island);
                // Its cells were those of the next step, which it does not take. What is near it was found by the last ones.
                body.bounds = body.last_bounds;
                self.surround(key);
                self.rested.push(key);
            }
        }
    }

    /// Lets two bodies rest and wake together from now on, because something holds them together. If only one of them rests,
    /// it wakes.
    pub fn tie(&mut self, bodies: [BodyKey; 2]) {
        let [one, other] = bodies.map(|key| self.bodies.get(key).map(|body| body.activity));
        match (one, other) {
            (Some(Activity::Resting(one)), Some(Activity::Resting(other))) => self.islands.connect(one, other),
            (Some(Activity::Resting(_)), Some(Activity::Awake(_))) => self.mark(bodies[0]),
            (Some(Activity::Awake(_)), Some(Activity::Resting(_))) => self.mark(bodies[1]),
            _ => {}
        }
    }

    /// The bodies that came to rest in the last step, in the order in which the original tells the game.
    pub fn rested(&self) -> &[BodyKey] {
        &self.rested
    }

    /// The bodies that woke before the contacts of the last step were found, in the order in which the original tells the
    /// game. That also has those which something woke between two steps.
    pub fn roused(&self) -> &[BodyKey] {
        &self.roused
    }
}

impl Motion {
    /// Takes its speed away as it comes to rest. That of its last step stays.
    fn stop(&mut self) {
        self.velocity = Vec3::ZERO;
        self.spin = Vec3::ZERO;
        self.rest.disturb();
    }
}
