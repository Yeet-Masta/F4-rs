//! Which way a path begins and ends.

use std::f32::consts::{PI, TAU};

use f4_core::maths;
use f4_forms::navmesh::{EdgeKind, Place};
use glam::{Vec3, Vec3Swizzles};

use super::{Facing, Job, PathBuilder};
use crate::{
    Footing, Location, PathPoint, Reach, TriangleAt,
    map::{Stand, place_around},
    ray,
    spline::{self, Spline},
};

/// How far somebody looks ahead for room to turn.
const AHEAD: f32 = 256.0;
/// So much more than the radius is left free before an obstacle.
const FREE: f32 = 1.2;
/// Shorter pieces of a path do not get another direction.
const SHORTEST: f32 = 64.0;

/// The direction of a compass heading.
fn direction(heading: f32) -> Vec3 {
    Vec3::new(heading.sin(), heading.cos(), 0.0)
}

/// The compass heading of a way, from half a turn to the left to half a turn to the right. Without a way, it is north.
fn heading_to(way: Vec3) -> f32 {
    let heading = maths::heading(way).unwrap_or_default();
    if heading > PI { (heading + PI) % TAU - PI } else { heading }
}

impl Job<'_> {
    /// Lets the path begin in the direction in which the walker looks. Says whether it does that.
    pub(super) fn turn_from_start(&mut self) -> bool {
        /// A start this close to the first point is the one where the path begins.
        const CLOSE: f32 = 1.0;
        let [first, next, ..] = self.path.points[..] else { return false };
        let is_here = |start: &Vec3| {
            let offset = (first.position - *start).xy().abs();
            offset.x < CLOSE && offset.y < CLOSE
        };
        let start = self.starts.iter().rfind(|other| is_here(&other.position)).unwrap_or(&self.start);
        let Some(heading) = start.heading else { return false };
        if (next.position - first.position).length_squared() <= SHORTEST * SHORTEST {
            return false;
        }
        self.path.points[0].tangent = self.builder.first_tangent(direction(heading), [&first, &next], self.start.place);
        true
    }

    /// Lets the path end in the direction in which the walker has to look. Says whether it does that.
    pub(super) fn turn_to_goal(&mut self) -> bool {
        let [.., before, last] = self.path.points[..] else { return false };
        if self.goal.is_halt {
            return false;
        }
        let heading = match self.request.goal.facing {
            Some(Facing::Heading(heading)) => heading,
            Some(Facing::Toward(point)) => heading_to(point - last.position),
            None => return false,
        };
        if (last.position - before.position).length_squared() <= SHORTEST * SHORTEST {
            return false;
        }
        let tangent = self.builder.last_tangent(direction(heading), &last, self.goal.place);
        if let Some(point) = self.path.points.last_mut() {
            point.tangent = tangent;
        }
        true
    }

    /// Takes away the direction at the start if the path would turn back right after it.
    pub(super) fn drop_loop_at_start(&mut self) {
        /// Shorter vectors have no direction. This is the square of a length.
        const LEAST: f32 = 0.01;
        let points = &mut self.path.points;
        let Some(point) = spline::point_at_distance(points, self.builder.walker.radius) else { return };
        let way = point - points[0].position;
        let tangent = Spline::new(&points[0], &points[1]).tangent(0.0);
        if way.length_squared() > LEAST && tangent.length_squared() > LEAST && tangent.dot(way) < 0.0 {
            points[0].tangent = Vec3::ZERO;
        }
    }
}

impl PathBuilder<'_> {
    /// How far somebody gets from a point toward a position, without climbing.
    ///
    /// # Errors
    ///
    /// If the way ends before that, with the place where it does.
    pub fn go(&self, from: Option<Location>, position: Vec3, goal: Vec3) -> Result<Vec3, Vec3> {
        let Some(from) = from else { return Err(position) };
        let end = ray::reach(self.meshes, from, goal, |crossing| crossing.kind != Some(EdgeKind::LedgeUp));
        end.map(|end| end.position).map_err(|end| end.position)
    }

    /// The place on a mesh where a point is.
    fn place_of_point(&self, point: &PathPoint, space: Place) -> Option<Location> {
        let position = point.position;
        let at = match point.footing {
            Footing::Triangle(at) => at,
            Footing::Mesh(mesh) => self.meshes.triangle_below(self.meshes.key(mesh)?, position, &Reach::USUAL)?.0,
            Footing::Unknown => self.triangle_around(position, space)?,
        };
        Some(Location { at, position })
    }

    /// The place on a mesh at a position close to a point.
    pub fn place_beside(&self, hint: &PathPoint, position: Vec3, space: Place) -> Option<Location> {
        let same = self.triangle_beside(hint, position);
        Some(Location { at: same.or_else(|| self.triangle_around(position, space))?, position })
    }

    /// The triangle at a position close to a point, if that is on the same mesh.
    pub fn triangle_beside(&self, hint: &PathPoint, position: Vec3) -> Option<TriangleAt> {
        match hint.footing {
            Footing::Triangle(at) => self.meshes.triangle_at_or_around(at, position),
            Footing::Mesh(mesh) => {
                self.meshes.key(mesh).and_then(|key| self.meshes.triangle_exactly_below(key, position))
            }
            Footing::Unknown => None,
        }
    }

    /// The triangle at a position, on any mesh around it.
    fn triangle_around(&self, position: Vec3, space: Place) -> Option<TriangleAt> {
        let place = place_around(position, space);
        let presence = self.surroundings.presence(place);
        let Stand { mesh, triangle } = self.map.stand(self.meshes, position, place, presence, &Reach::USUAL)?;
        self.meshes.triangle_at(self.meshes.key(mesh)?, triangle?)
    }

    /// How far somebody can go in a direction, with their width to both sides, and the offset to one of these.
    fn room_ahead(&self, point: &PathPoint, ahead: Vec3, space: Place) -> (Vec3, Vec3) {
        let start = point.position;
        let goal = start + ahead;
        let place = self.place_of_point(point, space);
        let mut end = self.go(place, start, goal).map_or_else(|end| end, |_| goal);
        // From now on, the triangle is known also for a point that only had a mesh.
        let hint = place.map_or(*point, |place| PathPoint { footing: Footing::Triangle(place.at), ..*point });
        let way = end - start;
        let offset = maths::direction(way.cross(Vec3::Z)) * self.walker.radius;
        for side in [-offset, offset] {
            let from = start + side;
            if let Err(reached) = self.go(self.place_beside(&hint, from, space), from, end + side)
                && (reached - from).length_squared() < way.length_squared()
            {
                end = reached;
            }
        }
        (end, offset)
    }

    /// The tangent at the start, or zero if there is no room to go in this direction first.
    fn first_tangent(&self, heading: Vec3, [first, next]: [&PathPoint; 2], space: Place) -> Vec3 {
        /// Nobody begins in the opposite direction of the next point, as the cosine of the angle.
        const BACKWARD: f32 = -0.7;
        let (end, offset) = self.room_ahead(first, heading * AHEAD, space);
        let end = end - FREE * (self.walker.radius * heading);
        let is_open = [Vec3::ZERO, -offset, offset].into_iter().all(|side| {
            let from = next.position + side;
            let place = if side == Vec3::ZERO {
                self.place_of_point(next, space)
            } else {
                self.place_beside(next, from, space)
            };
            self.go(place, from, side + end).is_ok()
        });
        let cosine = maths::direction(next.position - first.position).dot(heading);
        if is_open && cosine >= BACKWARD { end - first.position } else { Vec3::ZERO }
    }

    /// The tangent at the goal.
    fn last_tangent(&self, heading: Vec3, last: &PathPoint, space: Place) -> Vec3 {
        let (end, _) = self.room_ahead(last, -(heading * AHEAD), space);
        last.position - end
    }
}
