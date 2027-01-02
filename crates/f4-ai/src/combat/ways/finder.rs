//! From a request to a path: tries the simple things first, then searches, and straightens what was found.

mod covered;
mod ends;
mod old;

use std::{fmt::Debug, ops::RangeInclusive};

use f4_core::maths;
use f4_forms::{Link, navmesh::Place};
use f4_navigation::{
    Action, Allowance, Destination, EdgeAt, EdgeKind, Facing, Footing, Goal, Hazard, Location, Outcome as Reached,
    Path, PathBuilder, PathPoint, Reach, Route, Start, Stop, Surface, place_around,
};
use glam::Vec3;

use self::old::OldWay;
use super::{
    self as ways, Request, SearchSettings, Way,
    costs::distance_squared,
    goals::{GoTo, Manner, Purpose, Usual},
    search::{Found, Outcome, Search, Spot, can_be_on, is_blocked},
};
use crate::combat::{
    questions::distances::{HeightSettings, Standing},
    shapes::Segment,
};

/// Finds ways over the ground beside the meshes, which takes rays in the world.
pub trait OffMeshes: Debug {
    /// The points from a place to another one.
    fn way(&self, from: &Stop, to: &Stop) -> Option<Vec<PathPoint>>;

    /// The points from a place to one of several at the edges of meshes. The last point is on the mesh.
    fn way_to_mesh(&self, from: &Stop, edges: &[Location]) -> Option<Vec<PathPoint>>;
}

/// A goal among several.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PossibleGoal {
    /// Where it is.
    pub position: Vec3,
    /// The cell around it.
    pub place: Place,
    /// It is enough to get this close. Nobody goes to a goal with a negative number.
    pub radius: f32,
    /// How much worse it is than a goal without a cost, in game units that one would walk for it.
    pub cost: f32,
}

/// Looks for ways of somebody who fights.
#[derive(Clone, Copy, Debug)]
pub struct WayFinder<'a> {
    /// The meshes, what is between them, and who wants to go.
    pub ground: PathBuilder<'a>,
    /// Who knows ways beside the meshes. Without it, there are none.
    pub off_meshes: Option<&'a dyn OffMeshes>,
    /// What ways cost.
    pub settings: &'a SearchSettings,
    /// How heights count for how close somebody is to the goal.
    pub heights: &'a HeightSettings,
    /// The way that the fighter is on, if they only want another one that is clearly better.
    /// [`Self::go_to_any`] does not look at it.
    pub old: Option<&'a Way>,
    /// Whether to give all steps of all tries, for somebody who wants to see them.
    pub keeps_steps: bool,
}

/// Somebody who does not care for the goal of a request is this close to where they want to be. Whatever is there is
/// about as tall.
const CLOSE: f32 = 10.0;

/// There is no way.
#[derive(Clone, Copy, Debug)]
struct NoWay;

/// The work on one request.
#[derive(Debug)]
struct Job<'a> {
    finder: WayFinder<'a>,
    request: &'a Request,
    start: Stop,
    goal: Stop,
    /// The goal of the way. Without one, it is wherever the way ends.
    aim: Option<Destination>,
    /// Whether the goal becomes the place that was found, once there is a way to it.
    is_looking: bool,
    /// Where the way has to end, as far as that is known, and how close it has to get.
    target: Vec3,
    target_radius: f32,
    /// How tall whatever is there is.
    target_height: f32,
    /// The points beside the meshes at both ends of the way.
    before_meshes: Vec<PathPoint>,
    after_meshes: Vec<PathPoint>,
    path: Path,
    /// Edges that were too narrow.
    narrow: Vec<EdgeAt>,
    /// How often the search can begin anew.
    tries_left: u16,
    /// Where the fighter digs in, and the points that the way goes through exactly.
    digs_in: Vec<usize>,
    stations: Vec<usize>,
    tries: Vec<Vec<ways::Step>>,
}

impl WayFinder<'_> {
    /// Looks for a way to the goal of a request.
    pub fn go_to(&self, request: &Request) -> Way {
        let mut job = Job::new(*self, request);
        let goal = request.path.goal;
        job.goal = job.stop_at(goal.position, goal.place);
        job.aim = Some(goal);
        (job.target_radius, job.target_height) = (goal.radius, request.target_height);
        job.drop_goal_below();
        let found = job.go();
        if let (Ok(_), Some(last)) = (found, job.path.points.last()) {
            let radius = job.radius_on_level(last.position);
            job.aim = Some(Destination { radius, ..goal });
        }
        job.finish(found)
    }

    /// Looks for a place, and the way there.
    pub fn look_for(&self, request: &Request, purpose: &mut dyn Purpose, manner: &dyn Manner) -> Way {
        let mut job = Job::new(*self, request);
        job.aim = request.has_goal.then_some(request.path.goal);
        job.is_looking = true;
        if purpose.is_goal_of_request() {
            (job.target_radius, job.target_height) = (request.path.goal.radius, request.target_height);
        }
        let found = job.look(|job| job.search(purpose, manner));
        job.finish(found)
    }

    /// Looks for the cheapest way to one of several goals. Also gives the number of the one that it leads to.
    ///
    /// The search begins at the goals, each with its cost, and looks for the start.
    pub fn go_to_any(&self, request: &Request, goals: &[PossibleGoal]) -> (Way, Option<usize>) {
        let mut job = Job::new(*self, request);
        job.target_height = request.target_height;
        let mut chosen = None;
        let found = job.look(|job| {
            let (result, goal) = job.search_backward(goals);
            chosen = goal;
            if let Some(&PossibleGoal { position, place, radius, .. }) = goal.and_then(|number| goals.get(number)) {
                // Another try knows this one.
                job.aim = Some(Destination { position, place, radius, ..request.path.goal });
            }
            result
        });
        (job.finish(found), chosen)
    }
}

impl<'a> Job<'a> {
    fn new(finder: WayFinder<'a>, request: &'a Request) -> Self {
        let Start { position, place, .. } = request.path.start;
        let nowhere = Stop::at(position, place);
        let mut job = Self {
            finder,
            request,
            start: nowhere,
            goal: nowhere,
            aim: None,
            is_looking: false,
            target: request.path.goal.position,
            target_radius: CLOSE,
            target_height: CLOSE,
            before_meshes: Vec::new(),
            after_meshes: Vec::new(),
            path: Path::default(),
            narrow: Vec::new(),
            tries_left: request.path.tries.saturating_sub(1),
            digs_in: Vec::new(),
            stations: Vec::new(),
            tries: Vec::new(),
        };
        job.start = job.stop_at(position, place);
        job.put_start_on_ground();
        job
    }

    /// The place on the meshes where somebody is who may swim.
    fn stop_at(&self, position: Vec3, place: Place) -> Stop {
        let ground = &self.finder.ground;
        let mut stop = Stop::at(position, place);
        ground.find_mesh(&mut stop, &ground.reach_in_water(position, place));
        stop
    }

    fn location_of(&self, stop: &Stop) -> Option<Location> {
        Some(Location { at: self.finder.ground.triangle_of(stop)?, position: stop.position })
    }

    fn put_start_on_ground(&mut self) {
        let ground = self.finder.ground;
        ground.find_mesh(&mut self.start, &Reach::USUAL);
        if let Some(at) = ground.triangle_of(&self.start)
            && !ground.meshes.surface(at).contains(Surface::WATER)
            && let Some(height) = ground.meshes.height_at(at, self.start.position)
        {
            self.start.position.z = height;
        }
    }

    /// A goal that is too high above its triangle counts as one beside the meshes.
    fn drop_goal_below(&mut self) {
        let ground = self.finder.ground;
        let Some(at) = ground.triangle_of(&self.goal) else { return };
        let position = self.goal.position;
        if let Some(height) = ground.meshes.height_at(at, position)
            && !self.is_within(position.with_z(height), position, self.target_radius)
        {
            self.goal.triangle = None;
        }
    }

    /// Whether a place is so close to a target for somebody who walks.
    fn is_within(&self, place: Vec3, target: Vec3, radius: f32) -> bool {
        let fighter = Standing { height: self.finder.ground.walker.height, ..Standing::at(place) };
        let target = Standing { height: self.target_height, ..Standing::at(target) };
        self.finder.heights.walking_distance_squared(&fighter, &target) < radius * radius
    }

    fn is_close_enough(&self, place: Vec3) -> bool {
        self.is_within(place, self.target, self.target_radius)
    }

    /// Whether a way that does not get to the goal is worth it.
    fn is_worth_it(&self, [first, last]: [Vec3; 2]) -> bool {
        let shortest = self.finder.settings.shortest_incomplete;
        self.request.path.allowance.contains(Allowance::INCOMPLETE)
            && distance_squared(first, last) > shortest * shortest
    }

    /// Goes to a goal that is known.
    fn go(&mut self) -> Result<Reached, NoWay> {
        if !self.find_stops()? {
            // Nobody moves there, so the way over whole meshes is all that one can say.
            return Ok(Reached::Complete);
        }
        if self.go_beside_meshes() {
            return Ok(Reached::Complete);
        }
        self.leave_meshes()?;
        self.get_onto_meshes()?;
        if !self.request.never_straight && self.can_go_straight() {
            self.path.points.append(&mut self.before_meshes);
            self.path.points.extend([self.start, self.goal].map(|stop| self.point_at(&stop)));
            self.path.points.append(&mut self.after_meshes);
            return Ok(Reached::Complete);
        }
        self.try_to_go()
    }

    fn point_at(&self, stop: &Stop) -> PathPoint {
        point(self.finder.ground.footing(stop), stop.position)
    }

    /// Whether the fighter can simply walk straight to the goal, with their width, past all that they keep away from.
    fn can_go_straight(&self) -> bool {
        let (Some(start), Some(goal)) = (self.location_of(&self.start), self.location_of(&self.goal)) else {
            return false;
        };
        let radius = self.finder.ground.walker.radius;
        if !self.request.areas.allow(goal.position, radius) {
            return false;
        }
        let segment = Segment::between(start.position, goal.position);
        let is_in_way = |hazard: &Hazard| {
            let ball = maths::Sphere { center: hazard.position, radius: hazard.radius };
            segment.through_ball(&ball).is_some()
                && distance_squared(ball.center, start.position) > ball.radius * ball.radius
        };
        !self.request.path.hazards.iter().any(is_in_way) && self.sees(start, goal)
    }

    /// Whether there is nothing but open ground between two places.
    fn sees(&self, start: Location, goal: Location) -> bool {
        /// How much higher or lower than the goal the ground can be at the end.
        const HEIGHT: f32 = 180.0;
        let PathBuilder { meshes, surroundings, walker, settings, .. } = self.finder.ground;
        let end = meshes.go_straight(start, goal.position, |crossing| {
            crossing.kind != Some(EdgeKind::LedgeUp) && can_be_on(&self.finder.ground, crossing.to.triangle())
        });
        let Ok(mut end) = end else { return false };
        // Large fighters look at several lines, so that nothing small is between them.
        let needs_more = walker.is_large(settings) && settings.obstacle_width > 0.0;
        let lines = if needs_more { (walker.radius / settings.obstacle_width).ceil() } else { 1.0 };
        let way = goal.position - start.position;
        let step = maths::direction(way.cross(Vec3::Z)) * (walker.radius / lines);
        let here = self.point_at(&self.start);
        let is_open = |side: Vec3| {
            let [from, to] = [start, goal].map(|end| end.position + side);
            let place = self.finder.ground.place_beside(&here, from, self.start.place);
            self.finder.ground.go(place, from, to).is_ok()
        };
        let mut offset = Vec3::ZERO;
        for _ in 0..lines as u32 {
            offset += step;
            if !(is_open(-offset) && is_open(offset)) {
                return false;
            }
        }
        let target = goal.position.z;
        if meshes.surface(end.at).contains(Surface::WATER) {
            // Whoever swims is at the height of the goal, or of the water.
            let water = surroundings.water_height(goal.position, self.goal.place);
            end.position.z = end.position.z.max(target.min(water));
        }
        (target - end.position.z).abs() < HEIGHT
    }

    /// The places on meshes from which the way can begin.
    fn starts(&self) -> Vec<Location> {
        let first = self.location_of(&self.start);
        let others = self
            .request
            .path
            .other_starts
            .iter()
            .filter_map(|other| self.location_of(&self.stop_at(other.position, other.place)));
        first.into_iter().chain(others).collect()
    }

    /// Searches for the way to the goal, a few times if it turns out to be too narrow.
    fn try_to_go(&mut self) -> Result<Reached, NoWay> {
        loop {
            let mut reached = Reached::Complete;
            let mut purpose = GoTo { place: self.goal.position, at: self.finder.ground.triangle_of(&self.goal) };
            let (outcome, found) = self.search(&mut purpose, &Usual);
            if outcome == Outcome::Failed {
                let [first, .., last] = &found.spots[..] else { return Err(NoWay) };
                let ends = [first.place.position, last.place.position];
                if !self.is_close_enough(ends[1]) && !self.is_worth_it(ends) {
                    return Err(NoWay);
                }
                self.after_meshes.clear();
                reached = Reached::Incomplete;
            }
            self.path.points.extend(&self.before_meshes);
            let known = self.narrow.len();
            if self.straighten(&found) {
                self.path.points.append(&mut self.after_meshes);
                return Ok(reached);
            }
            let last = self.path.points.last().map(|last| last.position);
            if last.is_some_and(|last| {
                self.is_close_enough(last)
                    && self.request.areas.allow(last, self.finder.ground.walker.radius)
                    && !is_blocked(&self.finder.ground, last, self.target_radius)
            }) {
                self.stay_there();
                return Ok(Reached::Incomplete);
            }
            if !self.can_try_again(known) {
                return self.take_what_there_is();
            }
        }
    }

    /// Looks for a place, a few times if the way there turns out to be too narrow.
    fn look(&mut self, mut search: impl FnMut(&mut Self) -> (Outcome, Found)) -> Result<Reached, NoWay> {
        self.get_onto_meshes()?;
        loop {
            let mut reached = Reached::Complete;
            let (outcome, found) = search(self);
            if outcome == Outcome::Failed {
                let [first, .., last] = &found.spots[..] else { return Err(NoWay) };
                if !self.is_worth_it([first.place.position, last.place.position]) {
                    return Err(NoWay);
                }
                reached = Reached::Incomplete;
            }
            self.path.points.extend(&self.before_meshes);
            let known = self.narrow.len();
            if self.straighten(&found) {
                if self.is_looking {
                    self.aim = None;
                }
                return Ok(reached);
            }
            if !self.can_try_again(known) {
                return self.take_what_there_is();
            }
        }
    }

    fn search(&mut self, purpose: &mut dyn Purpose, manner: &dyn Manner) -> (Outcome, Found) {
        let old = self.take_up_old_way();
        let goal = self.aim.map(|goal| goal.position);
        let mut search = Search::new(self.request, goal, self.finder.ground, self.finder.settings, &self.narrow);
        purpose.begin();
        for start in self.starts() {
            search.add_start(start, 0.0, purpose);
        }
        if let Some(OldWay { start, others }) = old {
            search.follow_old(start, &others, purpose, manner);
        }
        let mut result = search.find(purpose, manner, self.target_radius);
        if search.has_dug {
            result.1.dig_in_the_middle(self.finder.ground.meshes);
        }
        let steps = self.finder.keeps_steps.then(|| search.steps().to_vec());
        self.tries.extend(steps);
        result
    }

    /// Searches from several goals to the start. Also gives the number of the goal to which the way leads.
    fn search_backward(&mut self, goals: &[PossibleGoal]) -> ((Outcome, Found), Option<usize>) {
        let Some(&start) = self.starts().first() else { return ((Outcome::Failed, Found::default()), None) };
        let mut purpose = GoTo::new(start);
        let places: Vec<_> = goals.iter().map(|goal| self.place_of_goal(goal)).collect();
        let goal = self.aim.map(|goal| goal.position);
        let mut search = Search::new(self.request, goal, self.finder.ground, self.finder.settings, &self.narrow);
        search.is_backward = true;
        for (place, goal) in places.iter().zip(goals) {
            if let Some(place) = place {
                search.add_start(*place, goal.cost, &purpose);
            }
        }
        // However large something in the way is, the fighter is at the start already.
        let (outcome, mut found) = search.find(&mut purpose, &Usual, f32::MAX);
        let has_dug = search.has_dug;
        let steps = self.finder.keeps_steps.then(|| search.steps().to_vec());
        self.tries.extend(steps);
        found.turn_around(self.finder.ground.meshes);
        let chosen = found.spots.last().and_then(|last| places.iter().position(|place| *place == Some(last.place)));
        if has_dug {
            found.dig_in_the_middle(self.finder.ground.meshes);
        }
        ((outcome, found), chosen)
    }

    /// Whether another try can find a way around edges that were too narrow. Then the points of this one are forgotten.
    fn can_try_again(&mut self, known: usize) -> bool {
        // How often it was tried is how many tries have found something that was too narrow.
        let is_possible = self.narrow.len() != known && self.tries_left > 0;
        if is_possible {
            self.tries_left -= 1;
            self.path.points.clear();
            self.stations.clear();
            self.digs_in.clear();
        }
        is_possible
    }

    /// Goes as far as there is room.
    fn take_what_there_is(&self) -> Result<Reached, NoWay> {
        let [first, .., last] = &self.path.points[..] else { return Err(NoWay) };
        if self.is_worth_it([first.position, last.position]) { Ok(Reached::Incomplete) } else { Err(NoWay) }
    }

    /// Makes a path of a single point, as one needs two.
    fn stay_there(&mut self) {
        if let [only] = self.path.points[..] {
            self.path.points.push(only);
        }
    }

    /// Makes points of what was found. Says whether the fighter fits through all of it.
    fn straighten(&mut self, found: &Found) -> bool {
        let mut start = 0;
        for station in &found.stations {
            let Some(end) = found.spots.iter().position(|spot| spot.place == station.place) else { return false };
            if !self.straighten_part(found, start..=end) {
                return false;
            }
            start = match found.links.get(end) {
                Some(ways::Link::Tunnel) => {
                    self.dig([&found.spots[end], &found.spots[end + 1]]);
                    end + 1
                }
                Some(ways::Link::Aside) => end + 1,
                Some(ways::Link::Edge(_)) | None => end,
            };
            self.stations.extend(self.path.points.len().checked_sub(1));
        }
        self.straighten_part(found, start..=found.spots.len().saturating_sub(1))
    }

    /// Goes under the ground from the last point to another one.
    fn dig(&mut self, ends: [&Spot; 2]) {
        self.digs_in.extend(self.path.points.len().checked_sub(1));
        let down = Vec3::Z * self.finder.settings.tunnel_height;
        let [from, to] = ends.map(|spot| {
            let mesh = Link::new(self.finder.ground.meshes.id(spot.place.at.mesh()));
            point(Footing::Mesh(mesh), spot.place.position)
        });
        let below = |end: PathPoint| PathPoint { position: end.position + down, ..end };
        self.path.points.extend([below(from), below(to), to]);
    }

    /// Makes points of some triangles between which there are only edges. Says whether the fighter fits through.
    fn straighten_part(&mut self, found: &Found, part: RangeInclusive<usize>) -> bool {
        // The last two places can be on the same triangle. Then there is no link between them.
        let edges = found.links.get(*part.start()..found.links.len().min(*part.end())).unwrap_or_default();
        let Some(spots) = found.spots.get(part).filter(|spots| !spots.is_empty()) else { return false };
        if self.request.keeps_to_triangles || !self.finder.settings.straightens {
            let point = |spot: &Spot| point(Footing::Triangle(spot.place.at), spot.place.position);
            self.path.points.extend(spots.iter().map(point));
            return true;
        }
        let edge = |link: &ways::Link| if let ways::Link::Edge(edge) = link { Some(*edge) } else { None };
        let route = Route {
            triangles: spots.iter().map(|spot| spot.place).collect(),
            edges: edges.iter().filter_map(edge).collect(),
            is_complete: true,
        };
        let [first, last] = [spots[0].place, spots[spots.len() - 1].place];
        let f4_navigation::Request { goal, preference, area, ref hazards, .. } = self.request.path;
        let PathBuilder { meshes, settings, walker, surroundings, .. } = self.finder.ground;
        let search = f4_navigation::Search {
            meshes,
            settings,
            walker,
            preference,
            allowed: None,
            area,
            narrow: &self.narrow,
            hazards,
            surroundings: Some(surroundings),
        };
        let goal = Goal { place: last, height_difference: goal.height_difference };
        let line = search.line(&route, first.position, goal);
        self.path.points.extend(line.points);
        self.narrow.extend(line.narrow);
        if !line.is_complete && self.narrow.is_empty() {
            self.narrow.extend(route.edges.last());
        }
        line.is_complete
    }

    fn finish(mut self, found: Result<Reached, NoWay>) -> Way {
        let mut request = self.request.path.clone();
        let mut other_start = None;
        self.path.outcome = found.unwrap_or(Reached::Nowhere);
        if found.is_err() {
            self.path.points.clear();
        } else if let (Some(&first), Some(&last)) = (self.path.points.first(), self.path.points.last()) {
            request.goal = self.aim.unwrap_or(Destination { position: last.position, ..request.goal });
            if self.request.looks_at_goal {
                request.goal.facing = Some(Facing::Toward(request.goal.position));
            }
            if self.path.stops.is_empty() {
                self.path.stops = [first, last].map(|point| self.stop_of(&point)).to_vec();
                self.path.loaded = Some(0..=1);
            }
            self.pass_door();
            self.finder.ground.make_round(&request, &mut self.path);
            other_start = request.other_starts.iter().position(|start| is_same_place(start.position, first.position));
        }
        let Self { path, digs_in, stations, tries, .. } = self;
        Way { path, goal: request.goal, other_start, digs_in, stations, tries }
    }

    /// How close one has to get to the goal as on a map, if it is far above the end of the way or below it.
    fn radius_on_level(&self, last: Vec3) -> f32 {
        let goal = self.request.path.goal;
        let fighter = Standing { height: self.finder.ground.walker.height, ..Standing::at(last) };
        let target = Standing { height: self.request.target_height, ..Standing::at(goal.position) };
        let gap = self.finder.heights.gap(&fighter, &target);
        if gap <= 0.0 {
            goal.radius
        } else if gap <= goal.radius {
            (goal.radius * goal.radius - gap * gap).sqrt().max(CLOSE)
        } else {
            CLOSE
        }
    }

    fn stop_of(&self, point: &PathPoint) -> Stop {
        let here = Stop::at(point.position, place_around(point.position, self.start.place));
        let mut stop = match point.footing {
            Footing::Triangle(at) => self.stop_on(Location { at, position: point.position }),
            Footing::Mesh(mesh) => Stop { mesh: Some(mesh), ..here },
            Footing::Unknown => here,
        };
        self.finder.ground.find_mesh(&mut stop, &Reach::USUAL);
        stop
    }

    /// Lets the last point be at the door to which the part of the way leads that is loaded.
    fn pass_door(&mut self) {
        let stop = self.path.loaded.as_ref().and_then(|loaded| self.path.stops.get(*loaded.end()));
        if let Some(door) = stop.and_then(|stop| stop.door)
            && let Some(last) = self.path.points.last_mut()
        {
            last.action = Some(Action::Door(door));
        }
    }
}

/// Whether two places are the same as on a map.
fn is_same_place(one: Vec3, other: Vec3) -> bool {
    const NOTHING: f32 = 0.0001;
    let offset = (one - other).abs();
    offset.x < NOTHING && offset.y < NOTHING
}

fn point(footing: Footing, position: Vec3) -> PathPoint {
    PathPoint { footing, position, tangent: Vec3::ZERO, is_in_water: false, action: None, is_not_loaded: false }
}
