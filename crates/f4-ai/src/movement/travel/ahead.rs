//! Looking for the next path while somebody is still on the last one. Then they go on without a stop.

use f4_forms::{FormId, navmesh::Place};
use f4_navigation::{
    Location, Meshes, PathBuilder, PathPoint,
    controller::trip::Answer,
    follow::{Course, track::Mark},
    requests::{RequestSettings, Requests, Ticket, Urgency},
};
use glam::Vec3;

use super::{
    goer::{self, Keys},
    line::{Purpose, Wanted},
};
use crate::movement::controller::Errand;

/// The path that somebody has asked for ahead of time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ahead {
    ticket: Option<Ticket>,
    /// Whether nothing was found yet. That stays so if a search fails, until they ask again.
    waits: bool,
    found: Option<(Errand, Course)>,
}

/// Where somebody will be on their path, if they can stand there with so much room around them. `position` is where the
/// path leads, `last` the last point of it that is loaded, and `space` the cell around that.
pub fn start(
    builder: &PathBuilder<'_>,
    position: Vec3,
    last: &PathPoint,
    space: Place,
    radius: f32,
) -> Option<Location> {
    let place = builder.place_beside(last, position, space)?;
    builder.has_ground_around(place, radius).then_some(place)
}

impl Ahead {
    /// Asks for a path that begins where somebody will be. What they asked for ahead of time before is forgotten.
    /// Gives the errand back if nobody can search for it. Then they can only ask for it as usual, from where they are.
    pub fn ask(
        &mut self,
        (who, keys): (FormId, Keys),
        errand: Errand,
        start: Option<(Vec3, Place)>,
        line: &mut Requests<Wanted>,
        settings: &RequestSettings,
    ) -> Result<(), Errand> {
        let Some((position, place)) = start else { return Err(errand) };
        let later = goer::anew(&errand, position, place);
        let wanted = Wanted { who, purpose: Purpose::Later, errand: later, keys };
        let Some(ticket) = line.ask(wanted, Urgency::Usual, settings) else { return Err(errand) };
        if let Some(old) = self.ticket.replace(ticket) {
            line.cancel(old);
        }
        (self.waits, self.found) = (true, None);
        Ok(())
    }

    /// Whether they have asked for a path that is not there yet. Who got no path waits on, as in the original.
    pub fn waits(&self) -> bool {
        self.waits
    }

    /// Hears the answer to a request. One to an earlier request is ignored.
    pub fn hear(&mut self, ticket: Ticket, errand: Errand, answer: Answer<Course>) {
        if self.ticket != Some(ticket) {
            return;
        }
        self.ticket = None;
        if let Answer::Found(course) = answer {
            (self.waits, self.found) = (false, Some((errand, course)));
        }
    }

    /// Takes the path that was found, as it is.
    pub fn take(&mut self) -> Option<(Errand, Course)> {
        self.found.take()
    }

    /// Takes the path that was found, and lets it begin on the one that they are on, at the place where they are. So they
    /// can go over to it with [`Controller::follow`](crate::movement::controller::Controller::follow) at once.
    pub fn take_over(&mut self, now: Option<(&Course, Mark)>, meshes: &Meshes) -> Option<(Errand, Course)> {
        let (errand, mut course) = self.take()?;
        if let Some((old, mark)) = now {
            course.path.join(&old.path, mark, meshes);
        }
        Some((errand, course))
    }
}
