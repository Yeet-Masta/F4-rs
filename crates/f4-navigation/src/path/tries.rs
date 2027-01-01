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
        if is_incomplete || self.path.points.len() < 2 { Err(Gap::EndsEarly) } else { Ok(()) }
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
        if builder.settings.straight_first
            && request.hazards.is_empty()
            && request.goal.facing.is_none()
            && let Some(points) = self.search(None, &[]).straight(start, goal)
        {
            self.path.points.extend(points);
            return Ok(());
        }
        let last = *stops.end();
        let kept = self.path.points.len();
        let starts = self.places_to_start(start);
        let tries = request.tries.clamp(1, MOST_TRIES);
        // At the first try, only the meshes that the way goes over.
        let mut allowed = Some(self.meshes_on_way(stops, [start, goal])).filter(|meshes| !meshes.is_empty());
        let mut narrow: Vec<EdgeAt> = Vec::new();
        for number in 1..=tries {
            let is_first = number == 1;
            if !is_first {
                allowed = None;
            }
            let search = self.search(allowed.as_ref(), &narrow);
            let route = search.triangles(&starts, goal);
            let Some(end) = route.triangles.last().map(|end| end.position) else {
                if is_first {
                    continue;
                }
                return Err(Gap::NoWay);
            };
            let (mut goal, mut is_last_try) = (goal, number == tries);
            if !route.is_complete {
                /// Somebody who gets this close to the circle around the goal can still try to walk there.
                const NEAR: f32 = 256.0;
                match self.closeness(end, last, NEAR) {
                    Closeness::There => goal.position = end,
                    Closeness::Near => {}
                    Closeness::Far if is_first => continue,
                    Closeness::Far => is_last_try = true,
                }
            }
            let start = if starts.len() > 1 { route.triangles[0].position } else { start.position };
            let height_difference = self.goal.height_difference;
            let line = search.line(&route, start, Goal { place: goal, height_difference });
            self.path.points.extend(line.points);
            let is_narrower = !line.narrow.is_empty();
            narrow.extend(line.narrow);
            if self.path.points.len() > 1 {
                if self.ends_at(last) {
                    return Ok(());
                }
                if !is_last_try && (is_first || is_narrower) {
                    self.path.points.truncate(kept);
                    continue;
                }
                return self.end_early(kept);
            }
            if is_last_try {
                if !request.allowance.contains(Allowance::MIDDLES) {
                    return Err(Gap::NoWay);
                }
                self.go_over_middles(&route);
                return if self.path.points.len() < 2 {
                    Err(Gap::NoWay)
                } else if self.ends_at(last) {
                    Ok(())
                } else {
                    self.end_early(kept)
                };
            }
        }
        Err(Gap::Undecided)
    }

    /// Keeps a path that ends before the goal, if that is allowed.
    fn end_early(&mut self, kept: usize) -> Found {
        if self.request.allowance.contains(Allowance::INCOMPLETE) {
            return Err(Gap::EndsEarly);
        }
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
