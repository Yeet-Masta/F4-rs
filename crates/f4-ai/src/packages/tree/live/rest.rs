//! Sitting down and lying down.

use f4_world::ReferenceKey;

use super::{Deed, Habits, Posture, Resident, Target, UseOrder, Walk, WalkManner, between};
use crate::{
    life::Flight,
    packages::{
        choose::Closeness,
        places::{Area, Fixed, Kind},
        tree::Outcome,
    },
};

/// Somebody who sits or sleeps, or is on the way there.
///
/// `P` is a way, and `U` what is remembered while they use the furniture.
#[derive(Clone, Debug, PartialEq)]
pub struct Rest<P, U> {
    /// Where.
    pub target: Target,
    /// Whether they sleep, and not only sit.
    pub sleeps: bool,
    /// Whether they take a place that somebody else has reserved. They do after they found none.
    pub ignores_reservations: bool,
    /// How they use the furniture, once they have begun.
    pub usage: Option<U>,
    /// Their way, while the game does not look at them closely, or the one that they begin with.
    pub path: Option<P>,
}

impl<P: Clone + PartialEq, U> Rest<P, U> {
    /// Somebody who has not begun.
    pub fn new(target: Target, sleeps: bool) -> Self {
        Self { target, sleeps, ignores_reservations: false, usage: None, path: None }
    }

    /// Goes on for a frame.
    pub fn go_on<R: Resident<Path = P, Use = U>>(&mut self, person: &mut R, habits: &Habits) -> Outcome {
        match person.closeness() {
            Some(Closeness::High | Closeness::MiddleHigh) => self.go_on_nearby(person, habits),
            Some(Closeness::MiddleLow | Closeness::Low) => {
                self.go_on_far_away(person, habits);
                Outcome::Continues
            }
            None => Outcome::Continues,
        }
    }

    /// Takes a way that was found to the furniture.
    pub(super) fn follow<R: Resident<Path = P, Use = U>>(&mut self, path: P, person: &mut R) {
        if let Some(usage) = &mut self.usage {
            person.follow_in_use(usage, path.clone());
        }
        self.path = Some(path);
    }

    fn go_on_nearby<R: Resident<Path = P, Use = U>>(&mut self, person: &mut R, habits: &Habits) -> Outcome {
        let current = person.furniture();
        let rests = matches!(person.rest(), Posture::Sitting | Posture::Sleeping);
        let is_there = |target: Target, person: &R| {
            let occupied = person.occupied_furniture().filter(|&it| person.presence(it).is_some());
            occupied.is_some_and(|it| target.is(it, person))
        };
        if rests && is_there(self.target, person) {
            person.act(Deed::FinishAction);
            if self.sleeps {
                person.act(Deed::CloseEyes);
            }
            return Outcome::Succeeded;
        }

        let furniture = loop {
            let found = self.target.reference(person);
            if let Some(found) = found.filter(|&found| self.is_free(found, current, person)) {
                break found;
            }
            if !self.target.go_on(person) {
                self.ignores_reservations = true;
                self.give_up(person);
                return Outcome::Failed;
            }
        };
        person.act(Deed::Target(Some(furniture)));
        let outcome = if rests && is_there(self.target, person) {
            Outcome::Succeeded
        } else {
            self.use_furniture(person, habits);
            person.act(Deed::Target(Some(furniture)));
            Outcome::Continues
        };
        if person.furniture().is_none() {
            self.give_up(person);
            return if outcome == Outcome::Succeeded { outcome } else { Outcome::Failed };
        }
        if person.has_path_failed() {
            let path_there = self.usage.as_ref().map(|usage| person.path_of_use(usage));
            if path_there.is_some_and(|path| path == person.path()) {
                person.act(Deed::ForgetPath);
                person.act(Deed::GiveUpPath);
            }
        }
        outcome
    }

    /// Whether the person can have a place there.
    fn is_free(&self, furniture: ReferenceKey, current: Option<ReferenceKey>, person: &impl Resident) -> bool {
        (current == Some(furniture) || person.free_place(furniture, !self.ignores_reservations).is_some())
            && person.presence(furniture).is_some_and(|presence| presence.kind == Kind::Furniture)
            && person.may_use(furniture, false)
            && !person.is_disabled(furniture)
    }

    fn give_up(&mut self, person: &mut impl Resident<Path = P>) {
        self.usage = None;
        person.act(Deed::GiveUpPath);
    }

    /// Goes to the furniture and uses it.
    fn use_furniture<R: Resident<Path = P, Use = U>>(&mut self, person: &mut R, habits: &Habits) {
        /// How many times further away somebody who flies can be.
        const IN_THE_AIR: f32 = 10.0;

        if let Some(usage) = &mut self.usage {
            person.go_on_use(usage);
            return;
        }
        if person.is_entering_furniture() {
            return;
        }
        let Some(furniture) = self.target.reference(person) else { return };
        let Some(presence) = person.presence(furniture) else { return };
        let current = person.furniture();
        let is_exact = if current == Some(furniture) && person.place_in_furniture().is_some() {
            true
        } else {
            if current.is_some() {
                person.act(Deed::ForgetFurniture);
            }
            person.act(Deed::ChooseFurniture(furniture));
            person.closeness() == Some(Closeness::High) && person.choose_place()
        };
        let (position, heading) = if is_exact { person.way_in() } else { (presence.position, 0.0) };
        let flies = !matches!(person.flight(), Flight::None | Flight::Perching);
        let radius = if flies { habits.arrival.marker * IN_THE_AIR } else { habits.arrival.marker };
        let area = Fixed::new(position, presence.space, Some(heading), radius, &habits.nearness);
        let order = UseOrder { target: self.target, area: Area::Fixed(area), is_exact, path: self.path.clone() };
        let mut usage = person.begin_use(order);
        person.act(Deed::Remember(presence.position));
        person.go_on_use(&mut usage);
        self.usage = Some(usage);
        if is_exact && let Some(place) = person.place_in_furniture() {
            person.reserve(furniture, place, true);
        }
    }

    /// Goes there without using it, as nobody sees it.
    fn go_on_far_away<R: Resident<Path = P, Use = U>>(&mut self, person: &mut R, habits: &Habits) {
        if person.furniture().is_some_and(|current| self.target.is(current, person)) {
            return;
        }
        person.act(Deed::Pose(Posture::Up));
        let furniture = self.target.reference(person);
        if self.path.is_some() && (self.path != person.path() || !person.is_walking()) {
            self.path = None;
        }
        let Some(furniture) = furniture else { return };
        let Some(presence) = person.presence(furniture).filter(|presence| presence.kind == Kind::Furniture) else {
            return;
        };
        if self.path.is_some() {
            return;
        }
        let reach = habits.arrival.marker;
        let is_far = between(furniture, person.me(), person).is_none_or(|way| way.length_squared() > reach * reach);
        if is_far {
            let lands = person.can_fly() && person.is_perch(furniture);
            if lands {
                person.act(Deed::Fly(Flight::Cruising));
            }
            self.path = Some(person.go(&Walk {
                position: presence.position,
                space: presence.space,
                radius: habits.arrival.marker,
                is_area: false,
                facing: lands.then_some((presence.angle.z, 0.0)),
                manner: if lands { WalkManner::Land(furniture) } else { WalkManner::ToFurniture },
            }));
        } else {
            if person.always_flies() && person.is_perch(furniture) {
                person.act(Deed::Fly(Flight::Perching));
            }
            if !person.wears_power_armor() && !person.is_disabled(furniture) && person.is_power_armor(furniture) {
                person.act(Deed::EnterPowerArmor(furniture));
            }
        }
    }
}
