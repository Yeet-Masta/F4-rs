//! From a request to a path: tries the simple things first, then searches, and straightens what was found.

use std::{collections::HashSet, fmt::Debug, ops::RangeInclusive};

use f4_core::maths;
use f4_forms::{Link, navigation::Navigation, navmesh::Place};
use f4_navigation::follow::track::{Nearness, Track};
use f4_navigation::{
    Action, Allowance, Destination, EdgeAt, EdgeKind, Facing, Footing, Goal, Hazard, Location, MapSearch, MeshKey,
    Outcome as Reached, Path, PathBuilder, PathPoint, Presence, Reach, Route, Start, Stop, Surface, place_around,
};
use glam::Vec3;

use super::{
    self as ways, Digging, Request, SearchSettings, Way,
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

/// What is left of an old way: where the fighter is, and where it leads from there.
#[derive(Debug)]
struct OldWay {
    start: Location,
    others: Vec<Location>,
}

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
            && !(self.walking_distance_squared(position.with_z(height), position) < self.target_radius.powi(2))
        {
            self.goal.triangle = None;
        }
    }

    fn walking_distance_squared(&self, place: Vec3, target: Vec3) -> f32 {
        let fighter = Standing { height: self.finder.ground.walker.height, ..Standing::at(place) };
        let target = Standing { height: self.target_height, ..Standing::at(target) };
        self.finder.heights.walking_distance_squared(&fighter, &target)
    }

    fn is_close_enough(&self, place: Vec3) -> bool {
        self.walking_distance_squared(place, self.target) < self.target_radius * self.target_radius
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
        self.get_onto_meshes()?;
        self.leave_meshes()?;
        if !self.request.never_straight && self.can_go_straight() {
            self.path.points.append(&mut self.before_meshes);
            self.path.points.extend([self.start, self.goal].map(|stop| self.point_at(&stop)));
            self.path.points.append(&mut self.after_meshes);
            return Ok(Reached::Complete);
        }
        self.try_to_go()
    }

    /// Finds the way over whole meshes. Says whether the start is where people move.
    fn find_stops(&mut self) -> Result<bool, NoWay> {
        let (Some(from), Some(to)) = (self.start.mesh, self.goal.mesh) else { return Err(NoWay) };
        if self.request.digging != Digging::Never {
            // Under the ground, nobody has to go over whole meshes.
            return Ok(true);
        }
        if from == to {
            self.path.stops = self.end_stops().to_vec();
        } else if !self.route_to(self.goal.position, to) {
            self.route_to_edge(self.target_radius)?;
        }
        let ground = self.finder.ground;
        let is_there = |stop: &Stop| ground.surroundings.presence(stop.place) == Presence::Attached;
        if !is_there(&self.start) {
            return Ok(false);
        }
        let ends = |stop: &Stop| !is_there(stop) || stop.door.is_some();
        let stops = &self.path.stops;
        let end = stops.iter().skip(1).position(ends).map(|number| number + 1);
        if let Some(end) = end {
            /// So close one has to get to a door.
            const AT_DOOR: f32 = 80.0;
            let stop = stops[end];
            self.goal = Stop { is_exact: true, door: None, ..stop };
            ground.find_mesh(&mut self.goal, &ground.reach_in_water(stop.position, stop.place));
            self.target = stop.position;
            if stop.door.is_some() {
                self.target_radius = AT_DOOR;
            }
        }
        self.path.loaded = Some(0..=end.unwrap_or(self.path.stops.len() - 1));
        Ok(true)
    }

    /// The first stop and the last one. They say on which triangle they are even if the fighter cannot be there.
    fn end_stops(&self) -> [Stop; 2] {
        [self.start, self.goal].map(|mut stop| {
            self.finder.ground.find_mesh(&mut stop, &Reach::USUAL);
            stop
        })
    }

    /// Finds the way over whole meshes to a position on one. Says whether there is one.
    fn route_to(&mut self, position: Vec3, mesh: Link<Navigation>) -> bool {
        let PathBuilder { map, meshes, surroundings, settings, walker } = self.finder.ground;
        let search = MapSearch { map, meshes, surroundings, settings, closed_doors: walker.closed_doors };
        let Some(from) = self.start.mesh else { return false };
        let route = search.short_route(self.start.position, from, position, mesh);
        let ends = self.end_stops();
        let mut stops = Vec::new();
        // An edge close to the goal can be on the mesh of the start.
        let is_here = from == mesh;
        let is_whole = is_here || self.finder.ground.add_stops(&route, ends, &mut stops);
        if is_here {
            stops.extend(ends);
        }
        if is_whole {
            self.path.stops = stops;
        }
        is_whole
    }

    /// Finds the way over whole meshes to an edge close to the goal, if one does not get to the mesh of the goal itself.
    fn route_to_edge(&mut self, radius: f32) -> Result<(), NoWay> {
        for edge in self.edges_near(self.goal, radius) {
            if !(self.walking_distance_squared(edge.position, self.goal.position) < radius * radius) {
                continue;
            }
            let mesh = Link::new(self.finder.ground.meshes.id(edge.at.mesh()));
            if self.route_to(edge.position, mesh) {
                self.goal = self.stop_on(edge);
                return Ok(());
            }
        }
        Err(NoWay)
    }

    fn stop_on(&self, place: Location) -> Stop {
        let PathBuilder { map, meshes, .. } = self.finder.ground;
        let mesh = Link::new(meshes.id(place.at.mesh()));
        let space = map.info(mesh).and_then(|info| info.place).unwrap_or(self.start.place);
        Stop { mesh: Some(mesh), triangle: Some(place.at.triangle()), ..Stop::at(place.position, space) }
    }

    /// Places at the edges of meshes close to a stop that one can get to from the start.
    fn edges_near(&self, stop: Stop, radius: f32) -> Vec<Location> {
        let PathBuilder { map, meshes, .. } = self.finder.ground;
        let mut near = map.meshes_near(meshes, stop.position, stop.place, radius);
        if let Some(start) = self.start.mesh {
            let joined = self.meshes_joined_to(start);
            near.retain(|mesh| joined.contains(mesh));
        }
        self.finder.ground.closest_edges(stop.position, &near, radius)
    }

    /// The loaded meshes to which one gets from a mesh without leaving those that are loaded.
    fn meshes_joined_to(&self, start: Link<Navigation>) -> HashSet<MeshKey> {
        let PathBuilder { map, meshes, .. } = self.finder.ground;
        let (mut joined, mut waiting) = (HashSet::new(), vec![start]);
        while let Some(mesh) = waiting.pop() {
            if let Some(key) = meshes.key(mesh)
                && joined.insert(key)
                && let Some(info) = map.info(mesh)
            {
                waiting.extend(info.neighbors.iter().chain(&info.preferred_neighbors).flatten());
            }
        }
        joined
    }

    /// Goes straight to the goal over the ground beside the meshes, if the fighter is on none.
    fn go_beside_meshes(&mut self) -> bool {
        let farthest = self.finder.settings.straight_beside_meshes;
        let Some(off_meshes) = self.finder.off_meshes else { return false };
        if self.location_of(&self.start).is_some()
            || distance_squared(self.start.position, self.goal.position) > farthest * farthest
        {
            return false;
        }
        let way = off_meshes.way(&self.start, &self.goal);
        let is_open = way.is_some();
        self.path.points.extend(way.into_iter().flatten());
        is_open
    }

    /// Lets the way begin on a mesh. Whoever is beside them goes to an edge first.
    fn get_onto_meshes(&mut self) -> Result<(), NoWay> {
        if self.location_of(&self.start).is_none() {
            let (place, points) = self.way_beside_meshes(self.start, self.finder.settings.start_beside_meshes)?;
            (self.start, self.before_meshes) = (place, points);
        }
        Ok(())
    }

    /// Lets the way end on a mesh. If the goal is beside them, either an edge is close enough, or the way goes on from
    /// there.
    fn leave_meshes(&mut self) -> Result<(), NoWay> {
        if self.location_of(&self.goal).is_some() {
            return Ok(());
        }
        let radius = self.finder.settings.goal_beside_meshes;
        let edges = self.edges_near(self.goal, radius);
        if let Some(edge) = self.closest_of(self.start.position, &edges, self.target, self.target_radius) {
            self.goal = self.stop_on(edge);
            return Ok(());
        }
        let (place, mut points) = self.way_beside_meshes(self.goal, radius)?;
        points.reverse();
        (self.goal, self.after_meshes) = (place, points);
        Ok(())
    }

    /// The place on a mesh to which one gets from a stop beside them, and the points before that.
    fn way_beside_meshes(&self, stop: Stop, radius: f32) -> Result<(Stop, Vec<PathPoint>), NoWay> {
        let edges = self.edges_near(stop, radius);
        let way = self.finder.off_meshes.filter(|_| !edges.is_empty()).and_then(|ways| ways.way_to_mesh(&stop, &edges));
        let mut points = way.ok_or(NoWay)?;
        let last = points.pop().ok_or(NoWay)?;
        let Footing::Triangle(at) = last.footing else { return Err(NoWay) };
        Ok((self.stop_on(Location { at, position: last.position }), points))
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
        let is_large = walker.is_large(settings);
        // Large fighters look at several lines, so that nothing small is between them.
        let lines = if is_large { (walker.radius / settings.obstacle_width).ceil() } else { 1.0 };
        let way = goal.position - start.position;
        let step = maths::direction(way.cross(Vec3::Z)) * (walker.radius / lines);
        let hints = [(self.start, start.position), (self.goal, goal.position)];
        let is_open = |side: Vec3| {
            let [from, to] = hints.map(|(_, position)| position + side);
            let place = self.finder.ground.place_beside(&self.point_at(&hints[0].0), from, self.start.place);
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

    /// Finds out where the fighter is on their old way, if all of the rest is still on meshes. They go on to its last
    /// station in any case, so the points up to there belong to the new way, too.
    fn take_up_old_way(&mut self) -> Option<OldWay> {
        let old = self.finder.old?;
        let Start { position, place, .. } = self.request.path.start;
        let points = &old.path.points;
        let here = Track::new(points).closest(position, 0.0, Nearness::Straight);
        let start = self.stop_at(position, place);
        let on_way = self.beside(&start, here.position);
        let next = if here.mark > 0.0 { here.mark.ceil() as usize } else { 1 };
        let station = old.stations.iter().copied().max().filter(|&station| station >= next);
        let start = match station {
            Some(station) => self.location_of_point(points.get(station)?),
            None => {
                let mut stop = if self.location_of(&start).is_some() { start } else { on_way };
                self.finder.ground.find_mesh(&mut stop, &self.finder.ground.reach());
                self.location_of(&stop)
            }
        }?;
        let first = station.map_or(next, |station| station + 1);
        let rest = points.get(first..)?;
        let is_door = |point: &PathPoint| matches!(point.action, Some(Action::Door(_)));
        let others = rest.iter().map(|point| self.location_of_point(point).filter(|_| !is_door(point)));
        let others = others.collect::<Option<Vec<_>>>()?;
        if let Some(kept) = points.get(next..first).filter(|kept| !kept.is_empty()) {
            self.path.points.push(self.point_at(&on_way));
            let shift = |number: &usize| (next..first).contains(number).then(|| number - next + self.path.points.len());
            self.stations.extend(old.stations.iter().filter_map(shift));
            self.digs_in.extend(old.digs_in.iter().filter_map(shift));
            self.path.points.extend(kept);
        }
        Some(OldWay { start, others })
    }

    /// A position close to a stop, with the mesh there as far as nobody has to look for it.
    fn beside(&self, hint: &Stop, position: Vec3) -> Stop {
        let ground = self.finder.ground;
        let stop = Stop::at(position, place_around(position, hint.place));
        if let Some(at) = ground.triangle_beside(&self.point_at(hint), position) {
            let mesh = Some(Link::new(ground.meshes.id(at.mesh())));
            return Stop { mesh, triangle: Some(at.triangle()), ..stop };
        }
        let mesh = if let [only] = ground.map.meshes_in(stop.place) { Some(*only) } else { None };
        Stop { mesh, ..stop }
    }

    /// Where a point of a path is on its mesh.
    fn location_of_point(&self, point: &PathPoint) -> Option<Location> {
        let ground = self.finder.ground;
        let mesh = match point.footing {
            Footing::Triangle(at) => Some(Link::new(ground.meshes.id(at.mesh()))),
            Footing::Mesh(mesh) => Some(mesh),
            Footing::Unknown => None,
        };
        let space = place_around(point.position, self.request.path.start.place);
        let mut stop = Stop { mesh, ..Stop::at(point.position, space) };
        ground.find_mesh(&mut stop, &ground.reach());
        self.location_of(&stop)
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

    /// The place on a mesh where somebody gets to a goal: the goal itself, or an edge that is close enough.
    fn place_of_goal(&self, goal: &PossibleGoal) -> Option<Location> {
        if goal.radius < 0.0 {
            return None;
        }
        let ground = &self.finder.ground;
        let mut stop = Stop::at(goal.position, goal.place);
        ground.find_mesh(&mut stop, &ground.reach());
        self.location_of(&stop).or_else(|| {
            let edges = self.edges_near(stop, goal.radius);
            self.closest_of(self.request.path.start.position, &edges, goal.position, goal.radius)
        })
    }

    /// The place closest to the start among those that are close enough to a goal.
    fn closest_of(&self, start: Vec3, edges: &[Location], goal: Vec3, radius: f32) -> Option<Location> {
        let is_near = |edge: &&Location| self.walking_distance_squared(edge.position, goal) < radius * radius;
        let from_start = |edge: &Location| distance_squared(start, edge.position);
        edges.iter().filter(is_near).min_by(|one, other| from_start(one).total_cmp(&from_start(other))).copied()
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
        let edges = found.links.get(*part.start()..*part.end()).unwrap_or_default();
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
