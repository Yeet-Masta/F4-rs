//! Crossing meshes, with second tries.

use std::{collections::HashSet, ops::RangeInclusive};

use f4_forms::Link;
use glam::{Vec3, Vec3Swizzles};

use super::{Allowance, Found, Gap, Job, PathBuilder, Request, Stop};
use crate::{EdgeAt, Footing, Goal, Location, MeshKey, PathPoint, Reach, Route, Search, map::CELL_WIDTH};

/// How close a place is to where the path should end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closeness {
    /// Close enough.
    There,
    /// Not far from it.
    Near,
    /// Far away, or the path does not end at the goal in any case.
    Far,
}

impl Job<'_> {
    /// Adds the points of a way over meshes from the first of some stops to the last one.
    pub(super) fn cross_meshes(&mut self, stops: RangeInclusive<usize>) -> Found {
        let (first, last) = (*stops.start(), *stops.end());
        self.say_with(|| {
            format!("Using navmeshes to build detailed path between virtual nodes {first} through {last}")
        });
        let is_incomplete = self.ends_early;
        let start = self.first_place(first);
        let goal = self.last_place(last, is_incomplete);
        let (start, goal) = (start?, goal?);
        let found = self.try_to_cross(start, goal, stops);
        if found == Err(Gap::NoWay) {
            self.look_ahead(first, last);
        }
        found?;
        self.finish_stretch(last);
        if is_incomplete { Err(Gap::EndsEarly) } else { Ok(()) }
    }

    /// Looks from one stop toward another one that is close, if a large walker found no way between them.
    ///
    /// Where it cannot see the other one, the original looks for a way over the ground beside the meshes, which needs the
    /// world around it. Without one, all that is left of this is that the triangle of the first stop is known.
    fn look_ahead(&mut self, first: usize, last: usize) {
        const CLOSE: f32 = 512.0;
        let builder = self.builder;
        let way = self.path.stops[first].position - self.path.stops[last].position;
        if builder.walker.is_large(builder.settings) && way.xy().length() < CLOSE {
            builder.find_mesh(&mut self.path.stops[first], &Reach::USUAL);
        }
    }

    fn search<'a>(&'a self, allowed: Option<&'a HashSet<MeshKey>>, narrow: &'a [EdgeAt]) -> Search<'a> {
        let PathBuilder { meshes, settings, surroundings, walker, .. } = self.builder;
        let Request { preference, area, ref hazards, .. } = *self.request;
        Search {
            meshes,
            settings,
            walker,
            preference,
            allowed,
            area,
            narrow,
            hazards,
            surroundings: Some(surroundings),
        }
    }

    /// Goes straight if that is possible, or else searches. What was too narrow once is avoided at the next try.
    fn try_to_cross(&mut self, start: Location, goal: Location, stops: RangeInclusive<usize>) -> Found {
        const MOST_TRIES: u16 = 5;
        let (builder, request) = (self.builder, self.request);
        if builder.settings.straight_first && request.hazards.is_empty() && request.goal.facing.is_none() {
            self.say("Running straight-line check first");
            let straight = self.search(None, &[]).straight(start, goal);
            if let Some(points) = straight {
                self.say("Straight-line check succeeded");
                self.path.points.extend(points);
                return Ok(());
            }
            self.say("Straight-line check failed, using navmesh search");
        }
        self.say("Running navmesh search");
        let last = *stops.end();
        let kept = self.path.points.len();
        let starts = self.places_to_start(start);
        let tries = request.tries.clamp(1, MOST_TRIES);
        // At the first try, only the meshes that the way goes over.
        let mut allowed = Some(self.meshes_on_way(stops, [start, goal])).filter(|meshes| !meshes.is_empty());
        let mut narrow: Vec<EdgeAt> = Vec::new();
        for number in 1..=tries {
            let is_first = number == 1;
            self.say_with(|| format!("Pass {} of {tries}", number - 1));
            self.say_search(start, goal);
            if !is_first {
                allowed = None;
            }
            let route = self.search(allowed.as_ref(), &narrow).triangles(&starts, goal);
            self.say_found(route.triangles.len(), route.is_complete);
            let Some(end) = route.triangles.last().map(|end| end.position) else {
                if is_first {
                    self.warn("Triangle Search failed and returned 0 triangles, will try to use more navmeshes");
                    continue;
                }
                self.complain("Triangle search failed and returned 0 triangles");
                return Err(Gap::NoWay);
            };
            let (mut goal, mut is_last_try) = (goal, number == tries);
            if !route.is_complete {
                /// Somebody who gets this close to the circle around the goal can still try to walk there.
                const NEAR: f32 = 256.0;
                match self.closeness(end, last, NEAR) {
                    Closeness::There => {
                        goal.position = end;
                        self.say("Incomplete triangle path ends within goal radius, will attempt to smooth it");
                    }
                    Closeness::Near => {
                        self.say("Incomplete triangle path is close to goal radius, will attempt to smooth it");
                    }
                    Closeness::Far if is_first => {
                        self.warn("Triangle Search failed, will try to use more navmeshes");
                        continue;
                    }
                    Closeness::Far => {
                        is_last_try = true;
                        self.complain("Triangle search failed and incomplete path ends too far from goal point");
                    }
                }
            }
            let start = if starts.len() > 1 { route.triangles[0].position } else { start.position };
            let height_difference = self.goal.height_difference;
            let line =
                self.search(allowed.as_ref(), &narrow).line(&route, start, Goal { place: goal, height_difference });
            self.path.points.extend(line.points);
            let is_narrower = !line.narrow.is_empty();
            narrow.extend(line.narrow);
            self.say("Running Pathsmoother");
            if line.is_complete {
                self.say("Path Smoothing completed");
            } else {
                self.warn_with(|| format!("Path Smoothing failed and returned {} bad nodes", narrow.len()));
            }
            if self.path.points.len() > 1 {
                if self.ends_at(last) {
                    if !line.is_complete {
                        self.say("End of smoothed path is within goal radius, path completed");
                    }
                    return Ok(());
                }
                if !is_last_try && (is_first || is_narrower) {
                    self.path.points.truncate(kept);
                    self.say("Trying the search again");
                    continue;
                }
                return self.end_early(kept, "End of smoothed path is NOT within goal radius", "path is incomplete");
            }
            if is_last_try {
                return self.try_middles(&route, kept, last);
            }
        }
        Err(Gap::Undecided)
    }

    /// Goes over the middles of triangles as no line was found, if that is allowed.
    fn try_middles(&mut self, route: &Route, kept: usize, last: usize) -> Found {
        if !self.request.allowance.contains(Allowance::MIDDLES) {
            self.complain("Smoothing Failed, no more attempts");
            return Err(Gap::NoWay);
        }
        self.go_over_middles(route);
        if self.path.points.len() < 2 {
            self.complain("No triangle path, Smoothing Failed");
            return Err(Gap::NoWay);
        }
        self.warn("Smoothing failed but request allows ignoring it, using triangle centers");
        if self.ends_at(last) {
            self.say("Last triangle center is within goal radius, path succeeded");
            return Ok(());
        }
        self.end_early(kept, "Last triangle center is NOT within goal radius", "path incomplete")
    }

    /// Keeps a path that ends before the goal, if that is allowed. The texts say where it ends, and what it then is.
    fn end_early(&mut self, kept: usize, end: &str, result: &str) -> Found {
        if self.request.allowance.contains(Allowance::INCOMPLETE) {
            self.warn_with(|| format!("{end}, {result}"));
            return Err(Gap::EndsEarly);
        }
        self.complain_with(|| format!("{end}, and incomplete paths are not allowed, path failed"));
        self.path.points.truncate(kept);
        Err(Gap::NoWay)
    }

    /// Goes from the middle of one triangle to that of the next. The points do not say on which triangle they are, and so
    /// there are only simple curves between them.
    fn go_over_middles(&mut self, route: &Route) {
        let meshes = self.builder.meshes;
        let mesh = |place: &Location| Footing::Mesh(Link::new(meshes.id(place.at.mesh())));
        let middles = route.triangles.iter();
        self.path.points.extend(middles.map(|place| PathPoint::new(mesh(place), place.position, Vec3::ZERO)));
    }

    /// Whether the points so far end close enough to a stop.
    fn ends_at(&self, stop: usize) -> bool {
        let end = self.path.points.last();
        end.is_some_and(|point| self.closeness(point.position, stop, 0.0) == Closeness::There)
    }

    /// How close a position is to a stop. Only the last stop that is loaded counts.
    fn closeness(&self, position: Vec3, number: usize, near: f32) -> Closeness {
        const DOOR_RADIUS: f32 = 10.0;
        const HIGHEST: f32 = 180.0;
        let Stop { position: stop, door, .. } = self.path.stops[number];
        let offset = position - stop;
        let is_end = self.path.loaded.as_ref().is_some_and(|loaded| *loaded.end() == number);
        if !is_end || offset.z.abs() >= HIGHEST {
            return Closeness::Far;
        }
        let radius = if door.is_some() { DOOR_RADIUS } else { self.goal.radius };
        let distance = offset.xy().length_squared();
        let is_within = |radius: f32| distance < radius * radius;
        match is_within(radius + near) {
            true if is_within(radius) => Closeness::There,
            true => Closeness::Near,
            false => Closeness::Far,
        }
    }

    /// The start, and all others that are on a mesh.
    fn places_to_start(&self, start: Location) -> Vec<Location> {
        let builder = self.builder;
        let others = self.starts.iter().filter_map(|other| {
            let mut stop = Stop::at(other.position, other.place);
            builder.find_mesh(&mut stop, &builder.reach());
            Some(Location { at: builder.triangle_of(&stop)?, position: stop.position })
        });
        std::iter::once(start).chain(others).collect()
    }

    /// The loaded meshes that the way goes over, and for a short one also those along roads around its ends.
    fn meshes_on_way(&self, stops: RangeInclusive<usize>, [start, goal]: [Location; 2]) -> HashSet<MeshKey> {
        let builder = self.builder;
        let mut on_way = Vec::new();
        for mesh in self.path.stops[stops].iter().filter_map(|stop| stop.mesh) {
            if builder.meshes.key(mesh).is_some() && !on_way.contains(&mesh) {
                on_way.push(mesh);
            }
        }
        if let (Some(&first), Some(&last)) = (on_way.first(), on_way.last())
            && on_way.len() <= builder.settings.short_way as usize
        {
            for (mesh, end) in [(first, start), (last, goal)] {
                let has_roads = builder.map.info(mesh).is_some_and(|info| !info.preferred_neighbors.is_empty());
                if has_roads {
                    on_way.extend(builder.map.along_roads(mesh, end.position, CELL_WIDTH));
                }
            }
        }
        on_way.into_iter().filter_map(|mesh| builder.meshes.key(mesh)).collect()
    }
}
