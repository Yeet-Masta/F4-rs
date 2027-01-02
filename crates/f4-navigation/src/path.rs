//! From a goal to a path.
//!
//! [`PathBuilder::build`] first looks for a way [over whole meshes](crate::MapSearch), then for one through the
//! triangles of those that are loaded, and makes a line of it. If the walker does not fit through somewhere, it tries
//! again without these edges, and with more meshes.

mod describe;
mod ends;
mod headings;
mod stops;
#[cfg(test)]
mod tests;
mod tries;

use std::ops::RangeInclusive;

use bitflags::bitflags;
use f4_core::maths::Sphere;
use f4_forms::navmesh::Place;
use glam::Vec3;

use self::stops::Stretch;
pub use self::{
    describe::{Remark, Severity},
    stops::Stop,
};
use crate::{
    Action, Footing, Goal, Hazard, Map, MapSearch, Meshes, PathPoint, Preference, Reach, Surroundings, curves,
    map::is_same_space,
    walker::{PathSettings, Walker},
};

/// Where somebody can start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// The position.
    pub position: Vec3,
    /// The cell around it.
    pub place: Place,
    /// Which way the walker looks, if the path has to begin in that direction.
    pub heading: Option<f32>,
}

/// Which way somebody looks at the goal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Facing {
    /// In this direction.
    Heading(f32),
    /// To this point.
    Toward(Vec3),
}

/// Where somebody wants to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Destination {
    /// The position.
    pub position: Vec3,
    /// The cell around it.
    pub place: Place,
    /// It is enough to get this close.
    pub radius: f32,
    /// How much higher or lower the last corner before it can be, however close it is.
    pub height_difference: f32,
    /// Which way the walker has to look there.
    pub facing: Option<Facing>,
    /// Whether the walker comes to a halt there. Then it turns only after it has arrived, and the path can end in any
    /// direction.
    pub is_halt: bool,
}

impl Destination {
    /// A goal where it does not matter which way somebody looks.
    pub fn new(position: Vec3, place: Place) -> Self {
        Self { position, place, radius: 35.0, height_difference: Goal::HEIGHT_DIFFERENCE, facing: None, is_halt: true }
    }
}

bitflags! {
    /// What is allowed if there is no perfect path.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Allowance: u8 {
        /// The path can end before the goal.
        const INCOMPLETE = 1;
        /// It goes straight where meshes are missing between others, or do not join.
        const GAPS = 1 << 1;
        /// It goes from the middle of one triangle to that of the next if the walker does not fit through otherwise.
        const MIDDLES = 1 << 2;
        /// Cells count that are loaded, but not attached.
        const LOADED = 1 << 3;
        /// A goal beside the meshes is moved to the closest place on them.
        const MOVE_GOAL = 1 << 4;
    }
}

/// What somebody asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// Where the walker starts.
    pub start: Start,
    /// Other places from which it can start as well.
    pub other_starts: Vec<Start>,
    /// Where it wants to go.
    pub goal: Destination,
    /// What the walker thinks of preferred triangles.
    pub preference: Preference,
    /// If given, the way goes only through triangles whose middle is in here.
    pub area: Option<Sphere>,
    /// Places to stay away from.
    pub hazards: Vec<Hazard>,
    /// How often to try at most, from 1 to 5.
    pub tries: u16,
    /// What is allowed if there is no perfect path.
    pub allowance: Allowance,
}

impl Request {
    /// A request for a path that can be incomplete, and takes as many tries as it needs.
    pub fn new(start: Start, goal: Destination) -> Self {
        Self {
            start,
            other_starts: Vec::new(),
            goal,
            preference: Preference::default(),
            area: None,
            hazards: Vec::new(),
            tries: 5,
            allowance: Allowance::INCOMPLETE,
        }
    }
}

/// How far a path gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    /// To the goal. If only a part of it is loaded, the walker has to ask again on the way.
    Complete,
    /// Only closer to it.
    Incomplete,
    /// Nowhere.
    #[default]
    Nowhere,
}

/// A way to a goal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    /// The way over whole meshes: the start, the meshes and doors on the way, and the goal.
    pub stops: Vec<Stop>,
    /// The stops between which `points` lead, if any of them is loaded.
    pub loaded: Option<RangeInclusive<usize>>,
    /// The points of the part that is loaded. Between them are [curves](crate::Spline).
    pub points: Vec<PathPoint>,
    /// How far it gets.
    pub outcome: Outcome,
}

/// Finds paths for a walker.
#[derive(Clone, Copy, Debug)]
pub struct PathBuilder<'a> {
    /// All meshes.
    pub map: &'a Map,
    /// The loaded ones.
    pub meshes: &'a Meshes,
    /// What is between the meshes.
    pub surroundings: &'a dyn Surroundings,
    /// What ways cost.
    pub settings: &'a PathSettings,
    /// Who wants to go.
    pub walker: &'a Walker,
}

/// How far below somebody on a path the ground can be.
const UP: f32 = 64.0;

/// Whether all of a path was found.
type Found = Result<(), Gap>;

/// Why a part of a path was not found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gap {
    /// There is nothing to walk there.
    NoWay,
    /// The path ends before the goal. There is something of it, with two points at least.
    EndsEarly,
    /// No try came to an end. What an earlier step said of the path still counts.
    Undecided,
}

impl PathBuilder<'_> {
    /// What the walker can stand on.
    pub fn reach(&self) -> Reach {
        Reach { down: 0.0, up: UP, moves: Some(self.walker.moves), water: None }
    }

    /// The same for somebody who may swim.
    pub fn reach_in_water(&self, position: Vec3, place: Place) -> Reach {
        Reach { water: Some(self.surroundings.water_height(position, place)), ..self.reach() }
    }

    /// Finds a path.
    pub fn build(&self, request: &Request) -> Path {
        let mut job = Job::new(*self, request);
        job.run();
        job.path
    }

    /// Gives the points of a path that somebody else has put together their tangents, as the last step of building one.
    pub fn make_round(&self, request: &Request, path: &mut Path) {
        let mut job = Job::new(*self, request);
        job.starts.clone_from(&request.other_starts);
        job.path = std::mem::take(path);
        job.round_corners(true);
        *path = job.path;
    }
}

/// The work on one request.
#[derive(Debug)]
struct Job<'a> {
    builder: PathBuilder<'a>,
    request: &'a Request,
    /// The goal, which can have been moved.
    goal: Destination,
    /// Where the way over whole meshes begins.
    start: Start,
    /// The other starts that are left.
    starts: Vec<Start>,
    path: Path,
    /// Whether there is a path that ends before the goal, as far as is known up to now.
    ends_early: bool,
    /// What there is to say about it, if somebody wants to know.
    remarks: Option<Vec<Remark>>,
}

impl<'a> Job<'a> {
    fn new(builder: PathBuilder<'a>, request: &'a Request) -> Self {
        let (start, goal) = (request.start, request.goal);
        let path = Path::default();
        Self { builder, request, goal, start, starts: Vec::new(), path, ends_early: false, remarks: None }
    }
}

impl Job<'_> {
    fn run(&mut self) {
        let is_whole = self.find_stops();
        if !is_whole {
            self.complain("Cannot build High-level path");
            if !self.ends_early {
                return;
            }
        }
        self.say("Building Detailed Path");
        let found = self.find_points();
        if found.is_ok() || self.path.points.len() > 1 {
            self.make_round(found.is_ok());
        }
        self.path.outcome = match found {
            Ok(()) if is_whole => Outcome::Complete,
            _ if self.ends_early => Outcome::Incomplete,
            _ => Outcome::Nowhere,
        };
    }

    /// Finds the way over whole meshes. Says whether it gets to the goal.
    fn find_stops(&mut self) -> bool {
        let builder = self.builder;
        self.starts = self.request.other_starts.clone();
        let Start { position, place, mut heading } = self.request.start;
        let mut start = Stop::at(position, place);
        builder.put_on_ground(&mut start);
        self.say("Building New Path");
        self.say_ends(start.position, self.goal.position);
        self.say("Resolving Navmesh Infos");
        // Other starts count as in water, or not, where this one does.
        let reach = builder.reach_in_water(start.position, place);
        builder.find_mesh(&mut start, &reach);
        // If none of the starts is on a mesh, the way begins on the last one that was close to any of them.
        let mut from = start.mesh;
        while !builder.is_on_triangle(&start)
            && let Some(other) = self.starts.pop()
        {
            start = Stop::at(other.position, other.place);
            builder.find_mesh(&mut start, &reach);
            from = start.mesh.or(from);
            heading = other.heading.or(heading);
        }
        self.start = Start { position: start.position, place: start.place, heading };

        let mut goal = Stop::at(self.goal.position, self.goal.place);
        if self.request.allowance.contains(Allowance::MOVE_GOAL) {
            builder.move_to_mesh(&mut goal);
        }
        let reach = builder.reach_in_water(self.goal.position, self.goal.place);
        self.goal.position = goal.position;
        builder.find_mesh(&mut goal, &reach);
        self.say_ends(start.position, goal.position);
        self.say_meshes(from, goal.mesh);
        let (Some(from), Some(to)) = (from, goal.mesh) else { return false };
        for end in [&mut start, &mut goal] {
            builder.find_mesh(end, &Reach::USUAL);
        }
        if from == to {
            self.path.stops = vec![start, goal];
            return true;
        }
        let PathBuilder { map, meshes, surroundings, settings, walker } = builder;
        let search = MapSearch { map, meshes, surroundings, settings, closed_doors: walker.closed_doors };
        let route = search.route(start.position, from, goal.position, to);
        let is_whole = builder.add_stops(&route, [start, goal], &mut self.path.stops);
        self.ends_early = !is_whole && self.path.stops.len() > 1;
        if route.meshes.len() == 1 {
            self.complain(
                "BuildNavMeshInfoPath returning only 1 VirtualNode - May need to refinalize navmesh if failing to path \
                 through a door",
            );
        } else if route.is_complete && !is_whole {
            self.complain("Found an invalid Teleport Door location");
        }
        if is_whole {
            let count = self.path.stops.len();
            self.say_with(|| format!("NavmeshInfo Search Succeeded and returned {count} virtual navmesh infos"));
        } else {
            self.complain("NavmeshInfo Search Failed");
        }
        is_whole
    }

    /// Finds the points between those stops that are loaded.
    fn find_points(&mut self) -> Found {
        let Some(last) = self.builder.last_loaded(&self.path.stops, self.request.allowance) else { return Ok(()) };
        self.path.loaded = Some(0..=last);
        let found = self.find_loaded_points(last);
        if found.is_err() {
            self.complain_with(|| format!("Could not build detailed path for loaded virtual nodes 0 through {last}"));
        }
        found
    }

    /// Finds the points up to a stop.
    fn find_loaded_points(&mut self, last: usize) -> Found {
        let stretches = self.builder.stretches(&self.path.stops[..=last]);
        let goes_through_gaps = self.request.allowance.contains(Allowance::GAPS);
        let mut was_on_meshes = false;
        for Stretch { stops, is_on_meshes } in stretches {
            let has_gap_before = was_on_meshes && is_on_meshes;
            was_on_meshes = is_on_meshes;
            if is_on_meshes {
                let found = if has_gap_before && !goes_through_gaps {
                    Err(Gap::EndsEarly)
                } else {
                    self.cross_meshes(stops.clone())
                };
                self.ends_early = match found {
                    Ok(()) | Err(Gap::Undecided) => self.ends_early,
                    Err(Gap::EndsEarly) => true,
                    Err(Gap::NoWay) => false,
                };
                match found {
                    Ok(()) => continue,
                    Err(_) if !goes_through_gaps => return found,
                    Err(_) => {}
                }
            }
            self.warn_with(|| {
                let (first, last) = (stops.start(), stops.end());
                format!("Using dummy nodes to build detailed path between virtual nodes {first} through {last}")
            });
            self.go_straight(stops);
        }
        Ok(())
    }

    /// Goes from stop to stop, whatever is between them.
    fn go_straight(&mut self, stops: RangeInclusive<usize>) {
        let builder = self.builder;
        for stop in &self.path.stops[stops.clone()] {
            // Without an exact position, the way goes over the middle of the mesh.
            let middle = stop.mesh.filter(|_| !stop.is_exact).and_then(|mesh| Some((mesh, builder.map.info(mesh)?)));
            let (footing, position) = match middle {
                Some((mesh, info)) => (Footing::Mesh(mesh), Vec3::from_array(info.position)),
                None => (builder.footing(stop), stop.position),
            };
            self.path.points.push(PathPoint::new(footing, position, Vec3::ZERO));
        }
        self.pass_door(*stops.end());
    }

    /// Lets the last point be at the door of a stop, if that has one.
    fn pass_door(&mut self, stop: usize) -> bool {
        let Some(door) = self.path.stops[stop].door else { return false };
        if let Some(last) = self.path.points.last_mut() {
            last.action = Some(Action::Door(door));
        }
        true
    }

    /// Ends a stretch: at a door, or with the next stop, which is not loaded, so that the walker goes on toward it.
    fn finish_stretch(&mut self, last: usize) {
        if self.pass_door(last) {
            return;
        }
        let (stop, next) = (&self.path.stops[last], self.path.stops.get(last + 1));
        if let Some(next) = next.filter(|next| is_same_space(stop.place, next.place)) {
            let point = PathPoint::new(self.builder.footing(next), next.position, Vec3::ZERO);
            self.path.points.push(PathPoint { is_not_loaded: true, ..point });
        }
    }

    /// Gives the points tangents, so that the walker goes around corners in curves.
    fn make_round(&mut self, gets_to_end: bool) {
        if self.round_corners(gets_to_end) {
            self.drop_loop_at_start();
        }
    }

    /// Does this, and says whether the path begins in the direction in which the walker looks.
    fn round_corners(&mut self, gets_to_end: bool) -> bool {
        let builder = self.builder;
        let is_start = self.path.loaded.as_ref().is_some_and(|loaded| *loaded.start() == 0);
        let is_end = self.path.loaded.as_ref().is_some_and(|loaded| loaded.end() + 1 == self.path.stops.len());
        let fixed = curves::Fixed {
            start: is_start && self.turn_from_start(),
            end: gets_to_end && is_end && self.turn_to_goal(),
        };
        curves::smooth(builder.meshes, &mut self.path.points, fixed);
        fixed.start
    }
}
