//! Who waits for a path, and what becomes of the answer.
//!
//! All who want to go somewhere stand in one line, [`Requests`] of [`Wanted`]. In each frame:
//!
//! 1. The controllers of all people run, and ask through a [`Guide`].
//! 2. [`serve`] finds the paths of the first ones in the line, several at once.
//! 3. Each [`Answer`] goes to [`Controller::take_path`](crate::movement::controller::Controller::take_path), or to
//!    [`Ahead::hear`](super::ahead::Ahead::hear) if it was asked for ahead of time. It counts from the next frame on.
//!
//! Before another place is loaded, [`dismiss`] tells all who still wait that there is no path.

use f4_forms::{FormId, navmesh::Place};
use f4_navigation::{
    Map, Meshes, Outcome, Path, PathSettings, Surroundings,
    controller::trip::Answer,
    follow::Course,
    requests::{Reply, RequestSettings, Requests, Ticket, Urgency},
};
use glam::Vec3;

use super::{
    goer::{self, Keys},
    land::Land,
};
use crate::movement::controller::{Errand, Guides, Terms};

/// For what somebody wants a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// To go there at once. The number is the [round](f4_navigation::controller::trip::Trip::round) of their trip.
    Now(u32),
    /// To go on with it later, from a path that they are still on.
    Later,
}

/// What somebody wants who waits in the line.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    /// Who it is.
    pub who: FormId,
    /// What they want to do with the path.
    pub purpose: Purpose,
    /// What they ask for.
    pub errand: Errand,
    /// Whose keys they have.
    pub keys: Keys,
}

/// What a search says to who asked. A path counts only if it leads anywhere.
pub fn answer(path: Path) -> Answer<Course> {
    /// A path that ends early has to have so many stops.
    const LEAST_STOPS: usize = 2;
    let outcome = path.outcome;
    let course = Course::from(path);
    match outcome {
        Outcome::Complete if course.is_valid() => Answer::Found(course),
        Outcome::Incomplete if course.path.stops.len() >= LEAST_STOPS => Answer::Part(course),
        Outcome::Complete | Outcome::Incomplete | Outcome::Nowhere => Answer::Nothing,
    }
}

/// Finds the paths of at most `most` who wait, the first first. `view` says what is between the meshes as somebody sees
/// it, with these keys. The answers are in the order in which they asked.
pub fn serve<V: Surroundings>(
    line: &mut Requests<Wanted>,
    most: usize,
    (map, meshes, settings): (&Map, &Meshes, &PathSettings),
    view: impl Fn(FormId, Keys) -> V + Sync,
) -> Vec<Reply<Wanted, Answer<Course>>> {
    line.serve(most, |wanted| {
        let surroundings = view(wanted.who, wanted.keys);
        answer(Land { map, meshes, surroundings: &surroundings, settings }.path(&wanted.errand))
    })
}

/// Turns away all who wait, as their meshes are about to go. They hear that there is no path.
pub fn dismiss(line: &mut Requests<Wanted>) -> Vec<Reply<Wanted, Answer<Course>>> {
    let all = line.dismiss().map(|(ticket, wanted)| Reply { ticket, wanted, answer: Answer::Nothing });
    all.collect()
}

/// What somebody remembers of the path that they wait for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    ticket: Option<Ticket>,
    /// Whether the next search is for the same errand as the last one.
    is_same_again: bool,
}

/// Brings the wishes of one person to the line.
pub struct Guide<'a> {
    /// All who wait.
    pub line: &'a mut Requests<Wanted>,
    /// How many can wait.
    pub settings: &'a RequestSettings,
    /// What they remember.
    pub seat: &'a mut Seat,
    /// Who it is.
    pub who: FormId,
    /// Whose keys they have.
    pub keys: Keys,
    /// How soon they need the path. Who flies cannot wait.
    pub urgency: Urgency,
    /// Where they are, or whom they ride.
    pub position: Vec3,
    /// The cell around that.
    pub place: Place,
    /// In which direction they move.
    pub heading: f32,
    /// Whoever wants to change an errand before the same way is searched for again. Only those who keep their distance in
    /// a fight do.
    pub adviser: Option<&'a mut dyn FnMut(&mut Errand)>,
    /// Hears of each new path first.
    pub listener: Option<&'a mut dyn FnMut(&Errand, &Course)>,
}

impl Guides for Guide<'_> {
    /// As in the original, nobody gets the same errand again while they still wait for it. Then it has failed.
    fn search(&mut self, errand: &Errand, round: u32) -> bool {
        let is_same_again = std::mem::take(&mut self.seat.is_same_again);
        // An answer to an earlier search would be ignored, so nobody has to look for it any more.
        let still_waited = self.seat.ticket.take().is_some_and(|ticket| self.line.cancel(ticket));
        if is_same_again && still_waited {
            return false;
        }
        let (who, keys) = (self.who, self.keys);
        let wanted = Wanted { who, purpose: Purpose::Now(round), errand: errand.clone(), keys };
        self.seat.ticket = self.line.ask(wanted, self.urgency, self.settings);
        self.seat.ticket.is_some()
    }

    fn renew(&mut self, errand: &mut Errand) -> bool {
        self.seat.is_same_again = true;
        if let Some(adviser) = &mut self.adviser {
            adviser(errand);
        }
        goer::renew(errand, self.position, self.place, self.heading);
        true
    }

    fn accept(&mut self, errand: &Errand, course: &Course) {
        if let Some(listener) = &mut self.listener {
            listener(errand, course);
        }
    }
}

/// Whether somebody looks for their way again if something has changed, such as a fight that comes closer: they are on
/// one, and do not only halt.
pub fn can_ask_anew(now: Option<&Errand>, is_on_way: bool) -> bool {
    is_on_way && now.is_some_and(|errand| !errand.terms.contains(Terms::IS_HALT))
}
