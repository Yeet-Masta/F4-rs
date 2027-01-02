//! Makes the corners of a path round.
//!
//! Each point gets a [tangent](PathPoint::tangent), so that a [`Spline`](crate::Spline) from point to point has no
//! bends.

use f4_forms::navmesh::EdgeKind;
use glam::{Vec3, Vec3Swizzles};

use crate::{
    line::PathPoint,
    meshes::{Location, Meshes},
    ray::{self, Crossing},
};

/// Shorter ways have no direction.
const SHORTEST: f32 = 0.001;

/// A tangent: a unit vector, and how long it is.
#[derive(Clone, Copy, Debug)]
struct Tangent {
    direction: Vec3,
    length: f32,
}

impl Tangent {
    fn vector(self) -> Vec3 {
        self.direction * self.length
    }

    /// Half of the vector, or less if the next point is closer than the vector is long.
    fn half(self, distance: f32) -> Vec3 {
        self.direction * distance.min(self.length) * 0.5
    }
}

/// The length as the original adds it up here. The order of the sum decides the last bit.
fn length(vector: Vec3) -> f32 {
    (vector.x * vector.x + vector.z * vector.z + vector.y * vector.y).sqrt()
}

/// The direction of a way and its length, if it has one.
fn split(way: Vec3) -> Option<Tangent> {
    let length = length(way);
    (length >= SHORTEST).then(|| Tangent { direction: way * (1.0 / length), length })
}

/// The ways to both neighbors of a point. The first and the last point have only one.
#[derive(Clone, Copy, Debug)]
struct Ways {
    before: f32,
    after: f32,
}

/// Which ends of a path have a tangent already, which has to stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fixed {
    pub(crate) start: bool,
    pub(crate) end: bool,
}

/// Gives each point a tangent.
pub(crate) fn smooth(meshes: &Meshes, points: &mut [PathPoint], fixed: Fixed) {
    /// How often the tangents are adapted to each other.
    const PASSES: usize = 8;
    let count = points.len();
    if count < 2 {
        return;
    }
    let (mut tangents, ways): (Vec<_>, Vec<_>) = (0..count).map(|number| first_guess(points, number, fixed)).unzip();
    let free = usize::from(fixed.start)..count - usize::from(fixed.end);
    for number in free.clone() {
        points[number].tangent = tangents[number].vector();
    }
    for _ in 0..PASSES {
        for number in free.clone() {
            if let Some(tangent) = adapted(points, &tangents, ways[number], number) {
                tangents[number] = tangent;
            }
        }
    }
    for number in free.start..free.end.saturating_sub(1) {
        let [from, to] = [number, number + 1].map(|number| points[number].location());
        // Where a point is beside the meshes, the original gives up, and the first guess stays.
        let (Some(from), Some(to)) = (from, to) else { return };
        let [first, second] = on_mesh(meshes, [from, to], [tangents[number], tangents[number + 1]]);
        (tangents[number].length, tangents[number + 1].length) = (first, second);
    }
    for number in free {
        points[number].tangent = tangents[number].vector();
    }
}

/// A tangent in the direction of both neighbors, where the closer one counts more.
fn first_guess(points: &[PathPoint], number: usize, fixed: Fixed) -> (Tangent, Ways) {
    /// The direction if there is none.
    const NOWHERE: Tangent = Tangent { direction: Vec3::Z, length: 1.0 };
    let position = points[number].position;
    let before = number.checked_sub(1).and_then(|before| split(position - points[before].position));
    let after = points.get(number + 1).and_then(|after| split(after.position - position));
    let distance = |way: Option<Tangent>| way.map_or(0.0, |way| way.length);
    let ways = Ways { before: distance(before), after: distance(after) };
    let is_fixed = number == 0 && fixed.start || number == points.len() - 1 && fixed.end;
    let tangent = if is_fixed {
        split(points[number].tangent).unwrap_or(NOWHERE)
    } else if number == 0 || number == points.len() - 1 {
        before.or(after).map_or(NOWHERE, |way| Tangent { length: way.length.max(1.0), ..way })
    } else {
        let total = ways.before + ways.after;
        if total >= SHORTEST {
            let weight = if ways.before > SHORTEST { 1.0 - ways.before / total } else { 0.0 };
            let rest = 1.0 - weight;
            let direction = |way: Option<Tangent>| way.map_or(Vec3::ZERO, |way| way.direction);
            let blend = direction(after) * rest + direction(before) * weight;
            let size = length(blend);
            let direction = if size > SHORTEST { blend * (1.0 / size) } else { Vec3::Z };
            let speed = ways.before * weight + ways.after * rest;
            Tangent { direction, length: speed_to(speed, ways.after) }
        } else {
            NOWHERE
        }
    };
    (tangent, ways)
}

/// A speed of at least 1, but never more than it takes to get to the next point.
fn speed_to(speed: f32, distance: f32) -> f32 {
    if speed > distance { distance } else { speed.max(1.0) }
}

/// A tangent that fits those of the neighbors better.
fn adapted(points: &[PathPoint], tangents: &[Tangent], ways: Ways, number: usize) -> Option<Tangent> {
    let position = points[number].position;
    // Where somebody would be halfway if they went on as at the point before, and the same backward from the next one.
    let from_before = || position - (tangents[number - 1].half(ways.before) + points[number - 1].position);
    let to_after = || points[number + 1].position - tangents[number + 1].half(ways.after) - position;
    let at_end = |way: Vec3| split(way).map(|way| Tangent { length: way.length.max(1.0), ..way });
    if number == 0 {
        return at_end(to_after());
    }
    if number == points.len() - 1 {
        return at_end(from_before());
    }
    let (before, after) = (from_before(), to_after());
    let [before_length, after_length] = [before, after].map(length);
    let total = after_length + before_length;
    if total < SHORTEST || total.is_nan() {
        return None;
    }
    let weight = if before_length >= SHORTEST { 1.0 - before_length / total } else { 0.0 };
    let rest = 1.0 - weight;
    let direction = |way: Vec3| split(way).map_or(Vec3::ZERO, |way| way.direction);
    let blend = split(direction(before) * weight + direction(after) * rest)?;
    let speed = (rest * after_length + weight * before_length) * blend.length;
    Some(Tangent { direction: blend.direction, length: speed_to(speed, ways.after) })
}

/// Makes two tangents shorter until the curve between them does not leave the mesh.
///
/// It looks at the two points that a third of the tangents leads to, and at the way between these.
fn on_mesh(meshes: &Meshes, [from, to]: [Location; 2], [first, second]: [Tangent; 2]) -> [f32; 2] {
    const THIRD: f32 = 0.3333;
    /// After so many tries, there are no tangents.
    const TRIES: usize = 3;
    let mut lengths = [first.length, second.length];
    let mut ends = [from, to];
    for _ in 0..TRIES {
        let sides = [(from, first.length, first.direction), (to, second.length, -second.direction)];
        for (side, (start, full_length, direction)) in sides.into_iter().enumerate() {
            if full_length == 0.0 {
                continue;
            }
            let goal = direction * (lengths[side] * THIRD) + start.position;
            ends[side] = ray::reach(meshes, start, goal, is_joined).unwrap_or_else(|end| {
                let limit = (end.position - start.position).xy().length() * 3.0;
                lengths[side] = lengths[side].min(limit);
                end
            });
        }
        if ray::cast(meshes, ends[0], ends[1].position, is_joined).is_some() {
            return lengths;
        }
        lengths = lengths.map(|length| length * 0.5);
    }
    [0.0; 2]
}

/// Whether one simply walks over an edge.
fn is_joined(crossing: &Crossing) -> bool {
    matches!(crossing.kind, None | Some(EdgeKind::Portal))
}
