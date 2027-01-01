//! Where a route is cut in parts.

use f4_core::maths;
use f4_forms::navmesh::EdgeKind;
use glam::Vec3;

use super::Part;
use crate::{
    meshes::{EdgeAt, Location, Meshes},
    plane, ray,
    search::{Route, Search},
    walker::Surface,
};

/// How far points at an edge are from it, as part of the way to the middle of the triangle.
const INSIDE: f32 = 0.001;
/// The room that somebody needs before a jump.
const ROOM_TO_JUMP: f32 = 1.0;

impl Search<'_> {
    /// Cuts a route where the walker jumps, and where water begins or ends.
    pub(super) fn split(&self, route: &Route, start: Vec3, goal: Vec3) -> Vec<Part> {
        let (Some(&first), Some(&last)) = (route.triangles.first(), route.triangles.last()) else { return Vec::new() };
        let part = |start: Location, first| Part { start, end: start, edges: Vec::new(), first, ends_with_jump: false };
        let mut parts = Vec::new();
        let mut current = part(Location { position: start, ..first }, first.at);
        for (&edge, to) in route.edges.iter().zip(&route.triangles[1..]) {
            if let Some((end, start, is_jump)) = self.cut(edge, *to) {
                (current.end, current.ends_with_jump) = (end, is_jump);
                parts.push(std::mem::replace(&mut current, part(start, to.at)));
            } else {
                current.edges.push(edge);
            }
        }
        current.end = Location { position: goal, ..last };
        parts.push(current);
        parts
    }

    /// The places before and after an edge at which the route is cut, and whether there is a jump between them.
    fn cut(&self, edge: EdgeAt, to: Location) -> Option<(Location, Location, bool)> {
        let meshes = self.meshes;
        let is_jump = meshes.edge_kind(edge) == Some(EdgeKind::LedgeDown);
        let changed = meshes.surface(edge.at).symmetric_difference(meshes.surface(to.at));
        if !is_jump && !changed.contains(Surface::WATER) {
            return None;
        }
        let way = [edge.at, to.at].map(|at| meshes.center(at));
        let other = meshes.other_side(edge)?;
        let radius = self.walker.radius;
        let place = |edge, radius| {
            let part = plane::part_at_line(meshes.ends(edge), way).filter(|part| (0.0..=1.0).contains(part));
            place_at_edge(meshes, edge, part.unwrap_or(0.5), radius)
        };
        Some((place(edge, if is_jump { ROOM_TO_JUMP } else { radius })?, place(other, radius)?, is_jump))
    }
}

/// A place at an edge with room for somebody. It is as close as possible to a part of the edge from 0 to 1.
fn place_at_edge(meshes: &Meshes, edge: EdgeAt, part: f32, radius: f32) -> Option<Location> {
    const LEAST_LENGTH: f32 = 0.1;
    let [start, end] = meshes.ends(edge);
    let along = end - start;
    let length = along.length();
    if length <= LEAST_LENGTH {
        return None;
    }
    let direction = maths::direction(along);
    let [first, second, third] = meshes.corners(edge.at);
    let normal = (second - first).cross(third - first);
    let normal = if normal == Vec3::ZERO { normal } else { normal / normal.length() };
    let inward = normal.cross(direction);
    let middle = meshes.center(edge.at);
    parts_of_edge(part, radius / length).into_iter().find_map(|part| {
        let position = along * part + start;
        let position = (middle - position) * INSIDE + position;
        room_at_edge(meshes, Location { at: edge.at, position }, direction, inward, radius)
    })
}

/// Parts of an edge, in steps from one of them to both ends, in turn.
fn parts_of_edge(part: f32, step: f32) -> Vec<f32> {
    /// With smaller steps, or none, the original would take for ever.
    const LEAST_STEP: f32 = 1e-5;
    let mut parts = vec![part];
    if step < LEAST_STEP || step.is_nan() {
        return parts;
    }
    let mut before = std::iter::successors(Some(part - step), |part| Some(part - step)).take_while(|&part| part >= 0.0);
    let mut after = std::iter::successors(Some(step + part), |part| Some(part + step)).take_while(|&part| part <= 1.0);
    loop {
        let next = [before.next(), after.next()];
        if next == [None; 2] {
            return parts;
        }
        parts.extend(next.into_iter().flatten());
    }
}

/// The place one radius away from an edge, if there is room in front of it and to both sides.
fn room_at_edge(meshes: &Meshes, start: Location, along: Vec3, inward: Vec3, radius: f32) -> Option<Location> {
    let cast = |start, goal| ray::cast(meshes, start, goal, |_| true);
    let inside = inward * radius + start.position;
    let center = cast(start, inside)?;
    cast(center, inward * radius + inside)?;
    let [left, right] = [start.position - along * radius, start.position + along * radius];
    let (at_left, at_right) = (cast(start, left)?, cast(start, right)?);
    let deep = inward * (radius * 1.5);
    cast(at_left, deep + left)?;
    cast(at_right, deep + right)?;
    Some(center)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_floor::{Floor, at};

    #[test]
    fn parts_go_to_both_ends_in_turn() {
        assert_eq!(parts_of_edge(0.25, 0.25), [0.25, 0.0, 0.5, 0.75, 1.0]);
        assert_eq!(parts_of_edge(0.5, 2.0), [0.5]);
        assert_eq!(parts_of_edge(0.5, 0.0), [0.5]);
    }

    #[test]
    fn room_to_both_sides_is_one_and_a_half_times_as_deep_as_the_radius() {
        // To the left, the floor is only 100 deep.
        let mut meshes = Meshes::default();
        let mesh = Floor::new(3, 2).with_squares(|x, y| (x, y) != (0, 1)).add(&mut meshes, 0x800);
        let start = at(&meshes, mesh, 150.0, 0.0);
        let center = |radius| room_at_edge(&meshes, start, Vec3::X, Vec3::Y, radius).map(|place| place.position);
        assert_eq!(center(66.0), Some(Vec3::new(150.0, 66.0, 0.0)));
        assert_eq!(center(70.0), None);
    }
}
