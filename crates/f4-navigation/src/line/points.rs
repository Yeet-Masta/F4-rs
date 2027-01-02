//! The points along straight pieces and arcs.

use f4_core::maths::{self, Sphere};
use glam::{Vec2, Vec3};

use super::{Footing, Legs, PathPoint};
use crate::{
    angle::{self, Arc, Side},
    meshes::{Location, Meshes},
    plane, ray,
    search::Search,
    walker::Moves,
};

/// Arcs shorter than this get one point in their middle.
const SHORT_ARC: f32 = 20.0 * (std::f32::consts::PI / 180.0);
/// Arcs longer than this get several points, however small their circle is.
const LONG_ARC: f32 = 120.0 * (std::f32::consts::PI / 180.0);
/// The angle between points of an arc.
const ARC_STEP: f32 = 60.0 * (std::f32::consts::PI / 180.0);
/// Smaller circles get several points only for a [`LONG_ARC`].
const SMALL_CIRCLE: f32 = 50.0;

/// The plane that a way through water lies on, if the ground is not above it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Plane {
    origin: Vec3,
    normal: Vec3,
}

impl Plane {
    /// The plane through two points that is level at a right angle to the way between them.
    pub(super) fn through(start: Vec3, end: Vec3) -> Self {
        let way = end - start;
        Self { origin: start, normal: way.cross(Vec3::Z.cross(way)) }
    }

    /// Lifts a point to the plane if it is below it. In any case, somebody swims there.
    fn lift(&self, mut point: PathPoint) -> PathPoint {
        if let Some(height) = plane::plane_height(point.position, self.origin, self.normal)
            && height > point.position.z
        {
            point.position.z = height;
            if let Some(height) = plane::plane_height(point.tangent, Vec3::ZERO, self.normal) {
                point.tangent.z = height;
            }
        }
        point.is_in_water = true;
        point
    }
}

impl Search<'_> {
    /// The points of a way, which is in water if it has a plane for that.
    pub(super) fn points(&self, legs: &Legs<'_>, plane: Option<Plane>) -> Vec<PathPoint> {
        let (Some((_, first)), Some((_, last))) = (legs.first(), legs.last()) else { return Vec::new() };
        let point = |place: Location, tangent| {
            let Location { at, position } = place;
            let point = PathPoint::new(Footing::Triangle(at), position, tangent);
            plane.map_or(point, |plane| plane.lift(point))
        };
        let mut points = vec![point(first.exit, Vec3::ZERO)];
        let mut before = first;
        for (corner, leg) in legs {
            if let Some(corner) = corner {
                let arc = Arc { start: before.entry_angle, end: leg.exit_angle, turn: before.side };
                let on_arc = points_of_arc(self.meshes, &arc, corner, before.entry, leg.exit);
                points.extend(on_arc.into_iter().map(|(angle, place)| {
                    let direction = match arc.turn {
                        Side::Left => Vec3::new(-angle.y, angle.x, 0.0),
                        Side::Right => Vec3::new(angle.y, -angle.x, 0.0),
                    };
                    point(place, direction * (corner.radius * 3.0))
                }));
            }
            // These are on the ground already, or far enough above it.
            points.extend(self.points_of_leg(leg.exit, leg.entry, plane).into_iter().map(|(place, tangent)| {
                let Location { at, position } = place;
                PathPoint::new(Footing::Triangle(at), position, tangent)
            }));
            before = leg;
        }
        points.push(point(last.entry, Vec3::ZERO));
        points
    }

    /// Points where a straight piece of the way would be too far from the ground.
    pub(super) fn points_of_leg(&self, start: Location, end: Location, plane: Option<Plane>) -> Vec<(Location, Vec3)> {
        let meshes = self.meshes;
        let walker = self.walker;
        let mut places = vec![start];
        // Whether the whole way is open does not matter here.
        let _ = ray::cast(meshes, start, end.position, |crossing| {
            let mut place = crossing.from;
            // Triangles that stand upright have no height.
            let ground = plane::height_at(meshes.corners(place.at), place.position);
            let counts = match plane {
                None => {
                    place.position.z = ground.unwrap_or(place.position.z);
                    true
                }
                Some(plane) => {
                    // In water, only ground counts that sticks out of it.
                    let water = plane::plane_height(place.position, plane.origin, plane.normal);
                    matches!((ground, water), (Some(ground), Some(water)) if water < ground)
                }
            };
            if counts {
                places.push(place);
            }
            true
        });
        if places.len() == 1 {
            return Vec::new();
        }
        places.push(end);
        let tangent = maths::direction(end.position - start.position) * walker.radius;
        let distance = self.settings.ground_distance * walker.height;
        let minds_ceiling = plane.is_none() && walker.moves.contains(Moves::FLOAT);
        needed(meshes, &places, distance, minds_ceiling).into_iter().map(|place| (place, tangent)).collect()
    }
}

/// Of places on the ground, those without which the line between the others would be too far from it.
fn needed(meshes: &Meshes, places: &[Location], distance: f32, minds_ceiling: bool) -> Vec<Location> {
    let room = |place: &Location| meshes.triangle(place.at).height;
    let mut needed = Vec::new();
    let (mut start, mut end) = (0, 2);
    while end < places.len() {
        let (first, last) = (&places[start], &places[end]);
        let most_room = room(first).max(room(last));
        let is_far = |place: &Location| {
            distance_from_line(place.position, first.position, last.position) >= distance
                || minds_ceiling && most_room > room(place)
        };
        if places[start + 1..end].iter().any(is_far) {
            needed.push(places[end - 1]);
            start = end - 1;
            end = start + 2;
        } else {
            end += 1;
        }
    }
    needed
}

fn distance_from_line(point: Vec3, start: Vec3, end: Vec3) -> f32 {
    let line = end - start;
    let part = (point - start).dot(line) / line.length_squared();
    (point - (line * part + start)).length()
}

/// The points of an arc, each with its angle.
fn points_of_arc(meshes: &Meshes, arc: &Arc, circle: &Sphere, start: Location, end: Location) -> Vec<(Vec2, Location)> {
    let walk = |start, arc: &Arc| {
        let straight = |start, goal| ray::cast(meshes, start, goal, |_| true);
        ray::walk_arc(start, circle.center, circle.radius, arc, straight)
    };
    let length = arc.length();
    let turn = |angle: f32| match arc.turn {
        Side::Left => Vec2::from_angle(angle),
        Side::Right => Vec2::from_angle(-angle),
    };
    if !(length > SHORT_ARC && circle.radius > SMALL_CIRCLE || length > LONG_ARC) {
        let middle = angle::sum(arc.start, turn(length * 0.5));
        let place = walk(start, &Arc { end: middle, ..*arc });
        return place.map(|place| (middle, place)).into_iter().collect();
    }
    let mut points = vec![(arc.start, start)];
    if length > ARC_STEP {
        let steps = (length / ARC_STEP) as usize;
        let step = turn(length / (steps + 1) as f32);
        let (mut place, mut angle) = (start, arc.start);
        for _ in 0..steps {
            let next = angle::sum(angle, step);
            let Some(reached) = walk(place, &Arc { start: angle, end: next, turn: arc.turn }) else { return points };
            points.push((next, reached));
            (place, angle) = (reached, next);
        }
    }
    points.push((arc.end, end));
    points
}
