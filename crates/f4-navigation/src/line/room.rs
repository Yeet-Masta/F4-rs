//! Room beside open edges, for walkers that start or end close to one.

use f4_core::maths::Sphere;
use glam::{Vec2, Vec3, Vec3Swizzles};

use crate::{
    angle::{self, Arc, Side},
    circle::{self, Overlap},
    locate::around,
    meshes::{EdgeAt, Location, Meshes, NO_TRIANGLE, is_deleted},
    plane,
    walker::Moves,
};

/// The open edges that are closer than a radius, the closest first, with the closest point of each.
pub(super) fn open_edges(meshes: &Meshes, place: Location, radius: f32, moves: Moves) -> Vec<(EdgeAt, Vec3)> {
    /// How far edges can be below or above.
    const DOWN: f32 = 64.0;
    const UP: f32 = 180.0;
    /// A box that is so much larger has all of the circle, and more.
    const DIAGONAL: f32 = std::f32::consts::SQRT_2;
    let mesh = meshes.mesh(place.at.mesh);
    let mut edges: Vec<(f32, EdgeAt, Vec3)> = Vec::new();
    for triangle in around(&mesh.grid, place.position, radius * DIAGONAL) {
        let at = crate::meshes::TriangleAt { triangle, ..place.at };
        if is_deleted(meshes.triangle(at)) {
            continue;
        }
        for edge in (0..3).map(|edge| EdgeAt { at, edge }).filter(|&edge| is_open(meshes, edge, moves)) {
            let point = plane::closest_on_segment(place.position, meshes.ends(edge));
            let offset = point - place.position;
            let distance = offset.y * offset.y + offset.x * offset.x;
            if distance > radius * radius || offset.z <= -DOWN || offset.z >= UP {
                continue;
            }
            // Of two at the same distance, the one that comes later is first.
            let index = edges.partition_point(|&(other, ..)| other < distance);
            edges.insert(index, (distance, edge, point));
        }
    }
    edges.into_iter().map(|(_, edge, point)| (edge, point)).collect()
}

fn is_open(meshes: &Meshes, edge: EdgeAt, moves: Moves) -> bool {
    meshes.triangle(edge.at).neighbors[edge.edge] == NO_TRIANGLE
        || meshes.other_side(edge).is_none_or(|other| !moves.can_be_on(meshes.surface(other.at)))
}

/// The direction with the most room for somebody who is too close to some edges, if there is any room.
pub(super) fn way_out(meshes: &Meshes, edges: &[(EdgeAt, Vec3)], body: &Sphere) -> Option<Vec2> {
    let to = |point: Vec3| {
        let way = (point - body.center).xy();
        let length = way.length();
        if length > 1e-6 { way * (1.0 / length) } else { Vec2::ZERO }
    };
    let blocked = edges.iter().filter_map(|&(edge, _)| {
        let [start, end] = meshes.ends(edge);
        let (along, to_end) = ((end - start).xy(), (end - body.center).xy());
        // Edges that turn their back to the walker do not matter.
        if to_end.x * along.y - to_end.y * along.x <= 0.0 {
            return None;
        }
        let (from, to) = match circle::overlap(body, [start, end]) {
            Overlap::None => return None,
            Overlap::Second(point) => (point, to(start)),
            Overlap::First(point) => (to(end), point),
            Overlap::Both(first, second) => (second, first),
            Overlap::Inside => (to(end), to(start)),
        };
        Some(Arc { start: from, end: to, turn: Side::Right })
    });
    let mut blocked = merge(blocked.collect())?;
    blocked.sort_by(|first, second| angle::compare(second.start, first.start));
    let free = (0..blocked.len()).map(|place| {
        let next = blocked[(place + 1) % blocked.len()];
        Arc { start: blocked[place].end, end: next.start, turn: Side::Right }
    });
    let size = |arc: &Arc| angle::difference(arc.start, arc.end);
    let mut best: Option<(Vec2, Arc)> = None;
    for arc in free {
        let least = best.as_ref().map_or(Vec2::X, |(size, _)| *size);
        if angle::compare(size(&arc), least).is_gt() {
            best = Some((size(&arc), arc));
        }
    }
    best.map(|(_, arc)| arc.middle())
}

/// Joins arcs that overlap. Gives nothing if there are none, or if they are all around.
fn merge(mut arcs: Vec<Arc>) -> Option<Vec<Arc>> {
    if arcs.is_empty() {
        return None;
    }
    loop {
        let mut has_changed = false;
        for first in 0..arcs.len() {
            let mut second = first + 1;
            while second < arcs.len() {
                let (arc, other) = (arcs[first], arcs[second]);
                match (arc.contains(other.start), arc.contains(other.end)) {
                    (true, false) => arcs[first].end = other.end,
                    (true, true) => {
                        let [start, end] = [other.start, other.end].map(|angle| angle::difference(angle, arc.start));
                        if angle::compare(start, end).is_lt() {
                            return None;
                        }
                    }
                    (false, true) => arcs[first].start = other.start,
                    (false, false) => {
                        second += 1;
                        continue;
                    }
                }
                arcs.swap_remove(second);
                has_changed = true;
            }
        }
        if !has_changed {
            return Some(arcs);
        }
    }
}
