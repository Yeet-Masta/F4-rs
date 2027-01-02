//! What happens to somebody who cannot get through again and again: in the end they are somewhere else, as if they had
//! found a way.
//!
//! 1. Paths fail in one place ([`Warp::fail`]). After some, two searches begin: one back from where somebody wanted to
//!    go, and one ahead for somebody very thin.
//! 2. Both end ([`Found`]). If even somebody thin does not get through, and nothing is wrong with the place where they
//!    stand, they stay. Otherwise they will go to a place on one of both paths.
//! 3. They wait until nobody looks, or for a few seconds. Then they go there ([`Arrival`]).

mod along;
mod ground;

use f4_core::{maths::Sphere, settings::settings};
use f4_forms::{FormId, navmesh::Place};
use f4_navigation::{
    Action, ClosedDoors, Destination, Hazard, HazardKind, Moves, Outcome, Path, Request, Start, Walker,
};
use glam::Vec3;

use self::along::Toward;
pub use self::ground::Ground;
use super::saved::{SavedWithForms, Spot, Stream};
use crate::movement::avoid::neighbors::Crowd;

settings! {
    /// When people warp, and where to.
    pub struct WarpSettings {
        /// Whether anybody does.
        is_on: bool = Ini("bWarpOnConsecutiveFailures:Pathfinding", true),
        /// After so many paths that failed in one place.
        failures: i32 = Ini("iWarpMaxPathFailureCount:Pathfinding", 3),
        /// Who got this far between two of them was not in one place.
        same_place: f32 = Ini("fMinFailureDistance:Pathfinding", 50.0),
        /// Half of the width of somebody who is thin enough for a path through narrow places.
        thin_radius: f32 = Ini("fWarpRequestActorRadius:Pathfinding", 5.0),
        /// How far along a path the new place is.
        distance: f32 = Ini("fWarpPathOffset:Pathfinding", 100.0),
        /// After so many seconds, people warp even if somebody looks.
        patience: f32 = Ini("fWarpMaxTime:Pathfinding", 4.0),
    }
}

/// What warping needs to know about the meshes in a cell.
pub trait Floor {
    /// Whether somebody who moves like this stands on a triangle, or a little below one.
    fn is_on_mesh(&self, position: Vec3, place: Place, moves: Moves) -> bool;

    /// How high the triangle is on which somebody stands.
    fn height(&self, position: Vec3, place: Place, moves: Moves) -> Option<f32>;

    /// The middle of the triangle that is above or below somebody, however far that is.
    fn middle(&self, position: Vec3, place: Place) -> Option<Vec3>;

    /// The closest place on a mesh of the cell.
    fn closest(&self, position: Vec3, place: Place, moves: Moves) -> Option<Vec3>;
}

/// Somebody who may not get through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traveler {
    /// Where they stand. Paths begin here.
    pub position: Vec3,
    /// The same for those who walk. Who swims is a little below the surface.
    pub afloat: Vec3,
    /// The cell around them.
    pub place: Place,
    /// How they can move.
    pub moves: Moves,
    /// Whether their race swims, also if they are not allowed to at the moment.
    pub swims: bool,
    /// Half of their width.
    pub radius: f32,
    /// How tall they are.
    pub height: f32,
}

/// A path that failed.
#[derive(Clone, Copy, Debug)]
pub struct Failure<'a> {
    /// What was asked for.
    pub request: &'a Request,
    /// For whom.
    pub walker: &'a Walker,
    /// What was found of it.
    pub path: Option<&'a Path>,
    /// Whether whoever asked lets them warp.
    pub may_warp: bool,
}

/// A path to look for.
#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    /// What to ask for.
    pub request: Request,
    /// For whom.
    pub walker: Walker,
}

/// The two paths that say where somebody can go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Searches {
    /// Tells these searches from earlier ones, whose results do not count any more.
    pub round: u32,
    /// From the goal, or as far as the last path got toward it, to the one who did not get there.
    pub back: Search,
    /// The same path again for somebody thin who avoids nobody.
    pub ahead: Search,
}

/// What came out of [`Searches`].
#[derive(Clone, Copy, Debug)]
pub struct Found<'a> {
    /// As in [`Searches::round`].
    pub round: u32,
    /// The path to the one who did not get through.
    pub back: &'a Path,
    /// The path for somebody thin.
    pub ahead: &'a Path,
}

/// What warping needs to know in a frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// How long it takes.
    pub seconds: f32,
    /// Whether they talk to the player.
    pub is_talking: bool,
    /// Whether the player sees them.
    pub is_seen: bool,
    /// Which way they look.
    pub angles: Vec3,
    /// Both paths, once they are there.
    pub found: Option<Found<'a>>,
}

/// Somebody is at another place from now on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    /// Where.
    pub spot: Spot,
    /// Which way they look.
    pub angles: Vec3,
}

/// What somebody does about getting through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Nothing is wrong.
    #[default]
    Idle,
    /// Paths fail.
    Fails,
    /// They wait for two paths.
    Searches,
    /// They wait until nobody looks.
    Waits,
    /// They wait, but found another path. They go on waiting if it fails as well.
    Walks,
}

/// How close somebody is to warping.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Warp {
    stage: Stage,
    /// How many paths failed in one place.
    failures: u32,
    last_failure: Spot,
    destination: Spot,
    /// How long they still wait at most.
    seconds_left: f32,
    /// See [`Self::set_urgent`].
    is_urgent: bool,
    /// Whether they never warp, as with some quests.
    pub is_forbidden: bool,
    round: u32,
}

impl Warp {
    /// What they do about it.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Lets them warp when the first path fails, and also while they talk to the player. This ends when they have warped.
    pub fn set_urgent(&mut self, is_urgent: bool) {
        self.is_urgent = is_urgent;
    }

    /// Begins to count again, as the player has sent them elsewhere.
    pub fn forget_failures(&mut self) {
        self.failures = 0;
    }

    /// They follow a new path. With `is_halt`, they were only told to stop.
    pub fn begin_path(&mut self, is_halt: bool) {
        if !is_halt && self.stage == Stage::Waits {
            self.stage = Stage::Walks;
        }
    }

    /// They got to the end of a path. With `is_halt`, they were only told to stop.
    pub fn end_path(&mut self, is_halt: bool) {
        if !is_halt {
            self.reset();
        }
    }

    fn reset(&mut self) {
        if self.stage == Stage::Searches {
            self.round = self.round.wrapping_add(1);
        }
        self.is_urgent = false;
        self.stage = Stage::Idle;
    }

    /// A path failed. After some of them, this gives what to look for.
    pub fn fail(
        &mut self,
        failure: &Failure<'_>,
        traveler: &Traveler,
        crowd: &Crowd,
        floor: &impl Floor,
        settings: &WarpSettings,
    ) -> Option<Searches> {
        if !settings.is_on || self.is_forbidden {
            return None;
        }
        if !failure.may_warp {
            self.reset();
            return None;
        }
        match self.stage {
            Stage::Idle => (self.stage, self.failures) = (Stage::Fails, 0),
            Stage::Fails => {}
            Stage::Searches | Stage::Waits => return None,
            Stage::Walks => {
                self.stage = Stage::Waits;
                return None;
            }
        }
        let spot = Spot::new(traveler.position, traveler.place);
        if !is_close(&self.last_failure, &spot, settings.same_place) {
            self.failures = 0;
        }
        self.last_failure = spot;
        self.failures = self.failures.wrapping_add(1);
        // With a negative number, nobody warps.
        if self.failures < settings.failures.cast_unsigned() && !self.is_urgent {
            return None;
        }
        let back = search_back(failure, traveler, crowd, floor)?;
        self.stage = Stage::Searches;
        Some(Searches { round: self.round, back, ahead: search_ahead(failure, settings) })
    }

    /// Goes on for a frame. `project` gives the box around a ball on the screen, where everything that shows lies between
    /// -1 and 1, and the depth between 0 and 1. It is the box from the lowest to the highest corner, and not cut off at
    /// the edges.
    pub fn next(
        &mut self,
        frame: &Frame<'_>,
        traveler: &Traveler,
        project: impl FnOnce(Sphere) -> [Vec3; 2],
        floor: &impl Floor,
        settings: &WarpSettings,
    ) -> Option<Arrival> {
        if !settings.is_on || self.is_forbidden {
            return None;
        }
        if self.stage != Stage::Idle && !self.is_urgent && frame.is_talking {
            self.reset();
        }
        match self.stage {
            Stage::Idle | Stage::Fails => {}
            Stage::Searches => {
                if let Some(found) = frame.found.filter(|found| found.round == self.round) {
                    self.stage = Stage::Idle;
                    self.round = self.round.wrapping_add(1);
                    if let Some(destination) = destination(&found, traveler, floor, settings) {
                        self.destination = destination;
                        self.seconds_left = settings.patience;
                        self.stage = Stage::Waits;
                    }
                }
            }
            Stage::Waits => {
                let center = self.destination.position + Vec3::Z * traveler.radius;
                let is_shown = is_on_screen(project(Sphere { center, radius: traveler.radius }));
                self.seconds_left -= frame.seconds;
                if !(frame.is_seen || is_shown) || self.seconds_left <= 0.0 {
                    self.is_urgent = false;
                    self.stage = Stage::Idle;
                    return Some(Arrival { spot: self.destination, angles: frame.angles });
                }
            }
            Stage::Walks => {
                if self.seconds_left > 0.0 {
                    self.seconds_left -= frame.seconds;
                }
            }
        }
        None
    }

    /// Shows all values to a save, which also names who it is.
    pub fn visit(&mut self, person: &mut FormId, stream: &mut impl Stream) {
        let mut stage = self.stage as u32;
        self.last_failure.visit(stream);
        self.destination.visit(stream);
        stream.number(&mut self.seconds_left);
        stream.form(person);
        stream.whole(&mut stage);
        stream.whole(&mut self.failures);
        self.stage = Stage::from_number(stage);
    }

    /// Takes the state out of a save. Searches are not in there: who waited for them begins when the next path fails.
    pub fn load(&mut self, person: &mut FormId, stream: &mut impl Stream) {
        self.reset();
        self.visit(person, stream);
        if self.stage == Stage::Searches {
            self.stage = Stage::Fails;
        }
    }
}

impl Stage {
    /// A number that stands for none counts as nothing wrong.
    fn from_number(number: u32) -> Self {
        let all = [Self::Idle, Self::Fails, Self::Searches, Self::Waits, Self::Walks];
        all.get(number as usize).copied().unwrap_or_default()
    }
}

/// Whether two places are in the same cell inside, or in the same world, and close to each other.
fn is_close(first: &Spot, second: &Spot, distance: f32) -> bool {
    let is_same_space = match (first.place, second.place) {
        (Some(Place::World { world: first, .. }), Some(Place::World { world: second, .. })) => first == second,
        (Some(Place::Cell(first)), Some(Place::Cell(second))) => first == second,
        _ => false,
    };
    is_same_space && first.position.distance_squared(second.position) <= distance * distance
}

/// Whether any of a box shows. The original compares the height where it means the depth, so what is only in the lower
/// half of the screen counts as not there.
fn is_on_screen([low, high]: [Vec3; 2]) -> bool {
    low.max_element() < 1.0 && high.x > -1.0 && high.y > 0.0
}

/// What to look for to find a way from the goal to somebody.
fn search_back(failure: &Failure<'_>, traveler: &Traveler, crowd: &Crowd, floor: &impl Floor) -> Option<Search> {
    /// How far somebody can be away to be in the way, and how many count.
    const NEIGHBORS: (f32, usize) = (512.0, 32);
    /// How often to try at most, as for most paths.
    const TRIES: u16 = 3;
    let Traveler { place, moves, radius, height, .. } = *traveler;
    let reached =
        failure.path.filter(|path| path.stops.len() > 1).and_then(|path| path.stops.get(*path.loaded.as_ref()?.end()));
    let (from, from_place) = match reached {
        Some(stop) => (stop.position, stop.place),
        None => {
            let goal = &failure.request.goal;
            floor.is_on_mesh(goal.position, goal.place, moves).then_some((goal.position, goal.place))?
        }
    };
    let to = floor.closest(traveler.position, place, moves).unwrap_or(traveler.position);
    let (near, most) = NEIGHBORS;
    let hazards = crowd.closest(to, near, most).into_iter().map(|neighbor| Hazard {
        position: neighbor.position,
        radius: neighbor.radius,
        cost: neighbor.radius,
        kind: HazardKind::Blocked,
    });
    let start = Start { position: from, place: from_place, heading: None };
    let usual = Request::new(start, Destination::new(to, place));
    let request = Request { hazards: hazards.collect(), tries: TRIES, ..usual };
    let moves = if traveler.swims { moves | Moves::SWIM } else { moves - Moves::SWIM };
    let closed_doors = match failure.walker.closed_doors {
        ClosedDoors::IfAllowed => ClosedDoors::IfAllowed,
        ClosedDoors::Avoid | ClosedDoors::Open => ClosedDoors::Avoid,
    };
    Some(Search { request, walker: Walker { radius, height, moves, closed_doors } })
}

/// What to look for to find out whether somebody thin gets through.
fn search_ahead(failure: &Failure<'_>, settings: &WarpSettings) -> Search {
    let moves = Moves::WALK | Moves::SWIM | Moves::FLOAT;
    Search {
        request: Request { hazards: Vec::new(), ..failure.request.clone() },
        walker: Walker { radius: settings.thin_radius, moves, ..*failure.walker },
    }
}

/// Where somebody goes to, or nothing if they stay.
fn destination(found: &Found<'_>, traveler: &Traveler, floor: &impl Floor, settings: &WarpSettings) -> Option<Spot> {
    let &Traveler { position, afloat, place, moves, .. } = traveler;
    let gets_through = found.ahead.outcome == Outcome::Complete;
    if !gets_through && floor.is_on_mesh(position, place, moves) {
        return None;
    }
    // Somebody who stands where nobody can gets to the middle of the next triangle.
    let middle = if gets_through { None } else { floor.middle(afloat, place) };
    let (position, place) = match middle {
        Some(middle) => (middle, place),
        None => {
            let position = place_on_path(found, settings)?;
            (position, place_around(position, place))
        }
    };
    let position = floor.height(position, place, moves).map_or(position, |height| position.with_z(height));
    Some(Spot::new(position, place))
}

/// The cell around a position in the same world, or inside the same one.
fn place_around(position: Vec3, space: Place) -> Place {
    /// The width of a cell outside.
    const CELL_WIDTH: f32 = 4096.0;
    match space {
        Place::World { world, .. } => {
            let [x, y] = [position.x, position.y].map(|side| (side / CELL_WIDTH).floor() as i16);
            Place::World { world, x, y }
        }
        Place::Cell(_) => space,
    }
}

/// A place on the path back, a little before its end. If there is no such path, it is one on the path ahead, a little
/// behind its start.
fn place_on_path(found: &Found<'_>, settings: &WarpSettings) -> Option<Vec3> {
    let &Found { back, ahead, .. } = found;
    let gets_ahead = ahead.outcome == Outcome::Complete && ahead.points.len() > 1 && ahead.loaded.is_some();
    let goes_back = back.outcome == Outcome::Complete || back.points.len() > 1 || !gets_ahead;
    let path = if goes_back { back } else { ahead };
    let start = path.stops.get(*path.loaded.as_ref()?.start())?.position;
    let points = &path.points;
    if points.len() < 2 {
        return Some(start);
    }
    let after = |from| along::find(points, from, settings.distance, Toward::End);
    let place = if goes_back {
        along::find(points, (points.len() - 1) as f32, settings.distance, Toward::Start)
    } else {
        // Nobody appears where they would have to jump.
        let jumps = |place: &along::Found| points[place.part as usize].action == Some(Action::Jump);
        after(0.5).and_then(|place| if jumps(&place) { after(1.5) } else { Some(place) })
    };
    place.map(|place| place.position)
}

#[cfg(test)]
mod tests;
