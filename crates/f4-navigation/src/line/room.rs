//! Room beside open edges, for walkers that start or end close to one.

use f4_core::maths::Sphere;
use glam::{Vec2, Vec3, Vec3Swizzles};

use crate::{
    angle::{self, Arc, Side},
    circle::{self, Overlap},
    locate::around,
    meshes::{EdgeAt, Location, Meshes, NO_TRIANGLE, TriangleAt, is_deleted},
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
        let at = TriangleAt { triangle, ..place.at };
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
            edges.insert(place_of(distance, &edges), (distance, edge, point));
        }
    }
    edges.into_iter().map(|(_, edge, point)| (edge, point)).collect()
}

/// Where a distance belongs in a sorted list. Edges that share their closest corner have the same distance, and then it
/// comes before the first one with it that halving the list meets. The order of edges decides which way somebody goes
/// who has no room, so it is the same as in the original. That of the standard library is not.
fn place_of<T>(distance: f32, sorted: &[(f32, T, Vec3)]) -> usize {
    let (mut low, mut high) = (0, sorted.len());
    while low < high {
        let middle = low + (high - low - 1) / 2;
        let other = sorted[middle].0;
        if distance > other {
            low = middle + 1;
        } else if distance < other {
            high = middle;
        } else {
            return middle;
        }
    }
    low
}

/// Whether nothing that somebody can walk on lies behind an edge.
pub(crate) fn is_open(meshes: &Meshes, edge: EdgeAt, moves: Moves) -> bool {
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
            Overlap::Second((point, _)) => (point, to(start)),
            Overlap::First((point, _)) => (to(end), point),
            Overlap::Both((first, _), (second, _)) => (second, first),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_distances_go_where_halving_finds_them() {
        let list = |distances: &[f32]| distances.iter().map(|&distance| (distance, (), Vec3::ZERO)).collect::<Vec<_>>();
        assert_eq!(place_of(2.0, &list(&[])), 0);
        assert_eq!(place_of(2.0, &list(&[1.0, 3.0, 4.0])), 1);
        assert_eq!(place_of(5.0, &list(&[1.0, 3.0, 4.0])), 3);
        // Not before the first of them.
        assert_eq!(place_of(2.0, &list(&[2.0, 2.0, 2.0, 2.0])), 1);
        assert_eq!(place_of(2.0, &list(&[1.0, 2.0, 2.0])), 1);
    }

    #[test]
    fn arcs_that_overlap_become_one() {
        let arc = |start: f32, end: f32| Arc {
            start: Vec2::from_angle(start),
            end: Vec2::from_angle(end),
            turn: Side::Right,
        };
        assert_eq!(merge(Vec::new()), None);
        assert_eq!(merge(vec![arc(2.0, 1.0), arc(1.5, 0.5)]), Some(vec![arc(2.0, 0.5)]));
        assert_eq!(merge(vec![arc(2.0, 1.0), arc(0.5, 0.2)]), Some(vec![arc(2.0, 1.0), arc(0.5, 0.2)]));
        // Two that are all around together leave no way out.
        assert_eq!(merge(vec![arc(3.0, 0.0), arc(0.5, 2.5)]), None);
    }
}
