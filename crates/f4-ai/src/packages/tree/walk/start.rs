//! Where people are who appear in the middle of a package, because the game has just loaded them.

use f4_world::ReferenceKey;

use super::{
    escort::{self, Escort, Escorter, Targets},
    patrol::{self, Patrol, Patroller, Visit},
    wander::{self, Wander},
};
use crate::packages::{
    places::{Area, Kind, Surroundings},
    tree::Outcome,
};

/// Somebody who appears.
pub trait Newcomer {
    /// Is on a horse at once, if they can ride and there is one.
    fn ride_at_once(&mut self);

    /// Whether they are in a cell that is high up, for those who fly.
    fn is_in_sky(&self) -> bool;

    /// Takes a free place at furniture, and gives its number if there is one.
    fn take_seat(&mut self, furniture: ReferenceKey) -> Option<u32>;

    /// Is at that place at once.
    fn sit_at_once(&mut self, furniture: ReferenceKey, seat: u32);
}

/// Lets somebody appear who follows or escorts others.
pub fn appear(rides: bool, person: &mut impl Newcomer) {
    if rides {
        person.ride_at_once();
    }
}

impl Escort {
    /// The area where somebody appears who escorts others: where they bring them. If they have not begun, they do.
    pub fn start<W: Surroundings>(
        &mut self,
        scene: &escort::Scene<'_, W>,
        goal: impl FnOnce() -> Option<Area>,
        targets: impl FnOnce() -> Targets,
        escorter: &mut impl Escorter,
    ) -> Option<Area> {
        if self.goal(scene.world).is_none() && !self.has_begun {
            self.begin(scene, goal, targets, escorter);
        }
        self.goal(scene.world).copied()
    }
}

impl Wander {
    /// The area where somebody appears who wanders. If they have not begun, they do.
    pub fn start<W: Surroundings>(
        &mut self,
        scene: &wander::Scene<'_, W>,
        area: impl FnOnce() -> Option<Area>,
    ) -> Option<Area> {
        if self.begin(scene, area) { self.area } else { None }
    }
}

impl Patrol {
    /// The point where somebody appears who is on patrol, and whether they can be put to a safer place close to it. That
    /// does not fit points in the sky. If they have not begun, they do.
    pub fn start<W: Surroundings, P: Patroller>(
        &mut self,
        scene: &patrol::Scene<'_, W>,
        first: impl FnOnce() -> Option<ReferenceKey>,
        patroller: &mut P,
    ) -> Option<(ReferenceKey, bool)> {
        self.begin(&mut Visit { scene, patroller, outcome: Outcome::Continues }, first);
        let point = self.route.current()?;
        let post = patroller.post(point)?;
        Some((point, !post.is_in_sky))
    }

    /// Lets somebody appear who is on patrol: on a horse, in the air or on furniture, if it has to be.
    pub fn appear<W: Surroundings, P: Patroller + Newcomer>(
        &mut self,
        scene: &patrol::Scene<'_, W>,
        first: impl FnOnce() -> Option<ReferenceKey>,
        patroller: &mut P,
    ) {
        self.begin(&mut Visit { scene, patroller, outcome: Outcome::Continues }, first);
        appear(scene.inputs.rides, patroller);
        self.takes_off = false;
        let post = self.route.current().and_then(|point| Some((point, patroller.post(point)?)));
        let Some((point, post)) = post else { return };
        let sentry = patroller.sentry();
        if post.is_in_sky || (sentry.is_flier && patroller.is_in_sky() && sentry.chosen_furniture.is_none()) {
            self.takes_off = true;
            patroller.take_off();
        } else if post.kind == Kind::Furniture
            && !patroller.on_way().walks
            && let Some(seat) = patroller.take_seat(point)
        {
            self.sits_down = true;
            patroller.sit_down(point);
            patroller.sit_at_once(point, seat);
        }
    }
}
