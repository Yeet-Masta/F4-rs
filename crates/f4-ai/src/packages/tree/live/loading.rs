//! Where people are put who are loaded in the middle of such a procedure, and furniture that they use at once then.

use f4_forms::{Link, cell::Cell};
use f4_world::ReferenceKey;

use super::{
    Deed, Habits, Posture, Resident, Target,
    meal::Food,
    rest::Rest,
    sandbox::{Options, Sandbox, Stage},
};
use crate::{
    life::Flight,
    packages::{
        places::{Area, Kind, Space},
        tree::Outcome,
    },
};

/// Where somebody is put who is loaded in the middle of a package.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whereabouts {
    /// At something in the world.
    At(ReferenceKey),
    /// At what the procedure is about.
    AtTarget(Target),
    /// Somewhere in an area. Indoors, chance decides where that is.
    Within {
        /// The area.
        area: Area,
        /// Whether they only stand where the ground is marked as preferred.
        only_preferred: bool,
    },
}

/// What else one has to know of somebody who is loaded.
pub trait Arrival: Resident {
    /// Whether the person has a model already.
    fn is_drawn(&self) -> bool;
    /// Whether an object has a model already, or is in a cell that is nearly loaded.
    fn is_set_up(&self, object: ReferenceKey) -> bool;
    /// The places of furniture that the person can get out of, and so can be in.
    fn places_to_be_in(&self, furniture: ReferenceKey) -> Vec<u32>;
    /// Uses the first place that nobody else uses, even if they have reserved it.
    fn use_free(&mut self, furniture: ReferenceKey) -> Option<u32>;
    /// Whether the person fights.
    fn fights(&self) -> bool;
    /// Whether people can use furniture while they fight.
    fn is_for_fights(&self, furniture: ReferenceKey) -> bool;
    /// Whether a menu is open that stops the game, such as the one that is shown while it loads.
    fn is_stopped(&self) -> bool;
}

/// Where somebody is put who sits or sleeps, with the first input of the procedure. Nothing if they stay where they
/// are, as those who sit there already.
///
/// Who flies, and wants to sit on a perch, is there.
pub fn whereabouts_at_rest(input: u8, sleeps: bool, person: &mut impl Arrival) -> Option<Whereabouts> {
    let target = Target::Input(input);
    if !sleeps {
        let uses = |furniture: Option<ReferenceKey>, person: &_| {
            furniture.is_some_and(|furniture| target.is(furniture, person))
        };
        if uses(person.occupied_furniture(), person) && person.is_drawn() {
            return None;
        }
        let is_perch =
            |person: &_| target.reference(person).is_some_and(|furniture| Resident::is_perch(person, furniture));
        if person.always_flies() && !uses(person.furniture(), person) && is_perch(person) {
            person.act(Deed::Fly(Flight::Perching));
        }
    }
    Some(Whereabouts::AtTarget(target))
}

impl<P: Clone + PartialEq, U> Rest<P, U> {
    /// Lets somebody sit or lie there at once, as nobody saw how they got there. This is only for those who are loaded
    /// into furniture.
    pub fn settle<R: Arrival<Path = P, Use = U>>(&self, person: &mut R) -> Outcome {
        if self.sleeps && person.is_walking() {
            return Outcome::Continues;
        }
        loop {
            let furniture = self.target.reference(person).filter(|&furniture| can_settle(furniture, person));
            if let Some(furniture) = furniture {
                let is_perch = person.is_perch(furniture);
                let is_set_up = !self.sleeps && is_perch || person.is_set_up(furniture);
                if let Some(place) = find_place(furniture, is_perch, is_set_up, person) {
                    if is_set_up {
                        person.act(Deed::Pose(Posture::Up));
                    }
                    person.act(Deed::ChooseFurniture(furniture));
                    person.act(Deed::Target(Some(furniture)));
                    person.act(if is_set_up {
                        Deed::UseAtOnce { furniture, place }
                    } else {
                        // Their animation comes with the model.
                        Deed::Pose(if self.sleeps { Posture::Sleeping } else { Posture::Sitting })
                    });
                    return Outcome::Continues;
                }
            }
            if !self.target.go_on(person) {
                return Outcome::Failed;
            }
        }
    }
}

fn can_settle(furniture: ReferenceKey, person: &impl Arrival) -> bool {
    let space = |key| person.presence(key).map(|presence| presence.space);
    person.presence(furniture).is_some_and(|presence| presence.kind == Kind::Furniture)
        && !person.is_disabled(furniture)
        && space(furniture) == space(person.me())
        && person.may_use(furniture, false)
}

/// The place that somebody gets: the one that they had, or the first that they can have.
fn find_place(furniture: ReferenceKey, is_perch: bool, is_set_up: bool, person: &mut impl Arrival) -> Option<u32> {
    let own = person.place_in_furniture().filter(|&place| {
        is_set_up && person.furniture() == Some(furniture) && person.user(furniture, place, true) == Some(person.me())
    });
    if own.is_some() {
        own
    } else if is_perch {
        person.use_free(furniture)
    } else {
        reserve_any(furniture, person)
    }
}

fn reserve_any(furniture: ReferenceKey, person: &mut impl Arrival) -> Option<u32> {
    let places = person.places_to_be_in(furniture);
    places.into_iter().find(|&place| person.reserve(furniture, place, true))
}

impl<P: Clone + PartialEq, U, S> Sandbox<P, U, S> {
    /// Says where somebody is put. Nothing if they stay where they are, which those do who rest.
    ///
    /// # Errors
    ///
    /// If there is no area to be in. Then the procedure has failed.
    pub fn whereabouts<R: Arrival<Path = P, Use = U, Stroll = S>>(
        &mut self,
        options: Options,
        area: impl FnOnce() -> Option<Area>,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> Result<Option<Whereabouts>, NoArea> {
        if person.rest() != Posture::Up {
            return Ok(None);
        }
        if self.area(person).is_none() && !self.begin(options, area(), person) {
            return Err(NoArea);
        }
        if person.is_stopped() && (self.chooses_again || self.object_there(person).is_none()) {
            self.choose(None, false, true, food, person, habits);
        }
        let marker = self.object_there(person).filter(|&object| is_a(Kind::IdleMarker, object, person));
        Ok(match (marker, self.area) {
            (Some(marker), _) => Some(Whereabouts::At(marker)),
            (None, Some(area)) => Some(Whereabouts::Within { area, only_preferred: self.options.only_preferred }),
            (None, None) => None,
        })
    }

    /// Lets somebody use furniture at once, if they choose some. This is only for those who are loaded into furniture.
    pub fn settle<R: Arrival<Path = P, Use = U, Stroll = S>>(
        &mut self,
        options: Options,
        area: impl FnOnce() -> Option<Area>,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) {
        if self.area(person).is_none() && !self.begin(options, area(), person) {
            return;
        }
        if !self.chooses_again && self.object_there(person).is_some() {
            return;
        }
        let chosen = self.choose(None, false, true, food, person, habits);
        let chance = chosen.and_then(|chosen| self.chances.get(chosen as usize).copied());
        let Some((furniture, pastime)) = chance.and_then(|chance| Some((chance.object?, chance.pastime?))) else {
            return;
        };
        let can_settle = is_a(Kind::Furniture, furniture, person)
            && person.occupied_furniture() != Some(furniture)
            && self.area.is_some_and(|area| is_in_same_space(&area, person))
            && (!person.fights() || person.is_for_fights(furniture));
        if can_settle && let Some(place) = reserve_any(furniture, person) {
            self.place = place as u8;
            self.begin_doing(pastime, Some(furniture), person, habits);
            person.act(Deed::UseAtOnce { furniture, place });
            self.stage = Stage::Busy;
        }
    }
}

/// There is no area to spend time in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("there is no area to spend time in")]
pub struct NoArea;

fn is_a(kind: Kind, object: ReferenceKey, person: &impl Arrival) -> bool {
    person.presence(object).is_some_and(|presence| presence.kind == kind)
}

/// Whether somebody is in the room of an area. Outdoors, the worlds have to be the same.
fn is_in_same_space(area: &Area, person: &impl Arrival) -> bool {
    let room = |space: Option<Space>| -> Option<Link<Cell>> {
        match space? {
            Space::Room(room) => Some(room),
            Space::World(_) => None,
        }
    };
    let own = person.presence(person.me()).and_then(|presence| presence.space);
    let area_room = room(area.spot(person).and_then(|spot| spot.space));
    match (area_room, room(own)) {
        (None, None) => area.world(person).map(Space::World) == own,
        (one, other) => one == other,
    }
}
