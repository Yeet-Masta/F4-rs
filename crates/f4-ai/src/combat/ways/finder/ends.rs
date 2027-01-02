//! Where a way begins and ends: on which meshes, and how to get there from beside them.

use std::collections::HashSet;

use f4_forms::{Link, navigation::Navigation};
use f4_navigation::{Footing, Location, MapSearch, MeshKey, PathBuilder, PathPoint, Presence, Reach, Stop};
use glam::Vec3;

use super::{Job, NoWay, PossibleGoal, distance_squared};
use crate::combat::ways::Digging;

impl Job<'_> {
    /// Finds the way over whole meshes. Says whether the start is where people move.
    pub(super) fn find_stops(&mut self) -> Result<bool, NoWay> {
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
    pub(super) fn end_stops(&self) -> [Stop; 2] {
        [self.start, self.goal].map(|mut stop| {
            self.finder.ground.find_mesh(&mut stop, &Reach::USUAL);
            stop
        })
    }

    /// Finds the way over whole meshes to a position on one. Says whether there is one.
    pub(super) fn route_to(&mut self, position: Vec3, mesh: Link<Navigation>) -> bool {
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
    pub(super) fn route_to_edge(&mut self, radius: f32) -> Result<(), NoWay> {
        for edge in self.edges_near(self.goal, radius) {
            if !self.is_within(edge.position, self.goal.position, radius) {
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

    pub(super) fn stop_on(&self, place: Location) -> Stop {
        let PathBuilder { map, meshes, .. } = self.finder.ground;
        let mesh = Link::new(meshes.id(place.at.mesh()));
        let space = map.info(mesh).and_then(|info| info.place).unwrap_or(self.start.place);
        Stop { mesh: Some(mesh), triangle: Some(place.at.triangle()), ..Stop::at(place.position, space) }
    }

    /// Places at the edges of meshes close to a stop that one can get to from the start.
    pub(super) fn edges_near(&self, stop: Stop, radius: f32) -> Vec<Location> {
        let PathBuilder { map, meshes, .. } = self.finder.ground;
        let mut near = map.meshes_near(meshes, stop.position, stop.place, radius);
        if let Some(start) = self.start.mesh {
            let joined = self.meshes_joined_to(start);
            near.retain(|mesh| joined.contains(mesh));
        }
        self.finder.ground.closest_edges(stop.position, &near, radius)
    }

    /// The loaded meshes to which one gets from a mesh without leaving those that are loaded.
    pub(super) fn meshes_joined_to(&self, start: Link<Navigation>) -> HashSet<MeshKey> {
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
    pub(super) fn go_beside_meshes(&mut self) -> bool {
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
    pub(super) fn get_onto_meshes(&mut self) -> Result<(), NoWay> {
        if self.location_of(&self.start).is_none() {
            let (place, points) = self.way_beside_meshes(self.start, self.finder.settings.start_beside_meshes)?;
            (self.start, self.before_meshes) = (place, points);
        }
        Ok(())
    }

    /// Lets the way end on a mesh. If the goal is beside them, either an edge is close enough, or the way goes on from
    /// there.
    pub(super) fn leave_meshes(&mut self) -> Result<(), NoWay> {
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
    pub(super) fn way_beside_meshes(&self, stop: Stop, radius: f32) -> Result<(Stop, Vec<PathPoint>), NoWay> {
        let edges = self.edges_near(stop, radius);
        let way = self.finder.off_meshes.filter(|_| !edges.is_empty()).and_then(|ways| ways.way_to_mesh(&stop, &edges));
        let mut points = way.ok_or(NoWay)?;
        let last = points.pop().ok_or(NoWay)?;
        let Footing::Triangle(at) = last.footing else { return Err(NoWay) };
        Ok((self.stop_on(Location { at, position: last.position }), points))
    }

    /// The place on a mesh where somebody gets to a goal: the goal itself, or an edge that is close enough.
    pub(super) fn place_of_goal(&self, goal: &PossibleGoal) -> Option<Location> {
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
    pub(super) fn closest_of(&self, start: Vec3, edges: &[Location], goal: Vec3, radius: f32) -> Option<Location> {
        let is_near = |edge: &&Location| self.is_within(edge.position, goal, radius);
        let from_start = |edge: &Location| distance_squared(start, edge.position);
        edges.iter().filter(is_near).min_by(|one, other| from_start(one).total_cmp(&from_start(other))).copied()
    }
}
