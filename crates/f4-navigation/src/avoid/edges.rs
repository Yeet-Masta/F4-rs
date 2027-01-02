//! Where the meshes end: outlines that keep the middle of somebody away from the edges.

use std::f32::consts::{FRAC_PI_4, PI};

use f4_core::maths::Sphere;
use glam::{Vec2, Vec3};

use super::outline::{Outline, Side, is_left_of};
use crate::{
    EdgeAt, MeshKey, Meshes, Moves, TriangleAt,
    angle::{self, Arc, compare, difference, quarter, sum},
    locate::around,
    meshes::{NO_TRIANGLE, is_deleted},
    plane::closest_on_segment,
};

/// A corner of a mesh, by its place in that.
type Corner = (MeshKey, u16);

/// The outlines of the edges around somebody, each moved inward by `room`.
///
/// `near` are the meshes to look at. Edges count if nothing that somebody can walk or swim on lies behind them, if they
/// are in the circle, and if its middle is on the left of them, which is where their mesh is.
pub fn around_place(
    meshes: &Meshes,
    near: impl IntoIterator<Item = MeshKey>,
    circle: &Sphere,
    room: f32,
) -> Vec<Outline> {
    let edges = near.into_iter().flat_map(|mesh| open_edges(meshes, mesh, circle));
    let position = |&(mesh, vertex): &Corner| Vec3::from(meshes.mesh(mesh).vertices[usize::from(vertex)]);
    let chains = join(edges).into_iter().map(|chain| chain.iter().map(position).collect::<Vec<_>>());
    chains.map(|chain| Outline { points: moved_inward(&chain, room), side: Side::Right }).collect()
}

/// Whether somebody who walks and swims can go on through an edge.
fn is_open(meshes: &Meshes, edge: EdgeAt) -> bool {
    meshes.triangle(edge.at).neighbors[edge.edge] == NO_TRIANGLE
        || meshes.other_side(edge).is_none_or(|other| !(Moves::WALK | Moves::SWIM).can_be_on(meshes.surface(other.at)))
}

/// The edges of a mesh where it ends, each from its start to its end.
fn open_edges(meshes: &Meshes, mesh: MeshKey, circle: &Sphere) -> Vec<[Corner; 2]> {
    /// A box that is so much larger has all of the circle, and more.
    const DIAGONAL: f32 = std::f32::consts::SQRT_2;
    let center = circle.center;
    let counts = |ends: [Vec3; 2]| {
        let way = center - closest_on_segment(center, ends);
        way.length_squared() < circle.radius * circle.radius && is_left_of(ends, center)
    };
    let triangles = around(&meshes.mesh(mesh).grid, center, circle.radius * DIAGONAL).into_iter();
    let triangles = triangles.map(|triangle| TriangleAt { mesh, triangle });
    let edges = triangles
        .filter(|&at| !is_deleted(meshes.triangle(at)))
        .flat_map(|at| (0..3).map(move |edge| EdgeAt { at, edge }))
        .filter(|&edge| is_open(meshes, edge) && counts(meshes.ends(edge)));
    let corners = |EdgeAt { at, edge }| [edge, (edge + 1) % 3].map(|end| (mesh, meshes.triangle(at).vertices[end]));
    edges.map(corners).collect()
}

/// Joins edges that follow each other.
///
/// As in the original, edges that go all around somebody are lost once the last of them closes the circle.
fn join<T: Copy + PartialEq>(edges: impl IntoIterator<Item = [T; 2]>) -> Vec<Vec<T>> {
    let mut chains: Vec<Vec<T>> = Vec::new();
    for [start, end] in edges {
        let before = chains.iter().position(|chain| chain.last() == Some(&start));
        let behind = chains.iter().position(|chain| chain.first() == Some(&end));
        match (before, behind) {
            (Some(before), Some(behind)) => {
                let more = std::mem::take(&mut chains[behind]);
                chains[before].extend(more);
                chains.swap_remove(behind);
            }
            (Some(before), None) => chains[before].push(end),
            (None, Some(behind)) => chains[behind].insert(0, start),
            (None, None) => chains.push(vec![start, end]),
        }
    }
    chains
}

/// The same edges, so far to the left. Sharp corners get more points, so that they stay as far away too.
fn moved_inward(chain: &[Vec3], room: f32) -> Vec<Vec3> {
    let mut points = Vec::with_capacity(chain.len() * 2);
    let mut before = None;
    for (number, &corner) in chain.iter().enumerate() {
        let next = chain.get(number + 1).and_then(|&next| left_of(corner, next));
        around_corner(corner, [before, next], room, &mut points);
        before = next;
    }
    points
}

/// The direction to the left of an edge, with the heading as its angle: counted from north, clockwise. Edges that are
/// too short have none.
fn left_of(start: Vec3, end: Vec3) -> Option<Vec2> {
    /// The longest edge that counts as a point.
    const SHORTEST: f32 = 0.1;
    let way = end - start;
    let length = (way.x * way.x + way.y * way.y).sqrt();
    let inverse = 1.0 / length;
    (length > SHORTEST).then(|| Vec2::new(inverse * way.x, -(inverse * way.y)))
}

/// Adds the points around a corner between two edges, of which each has the direction to its left.
fn around_corner(corner: Vec3, sides: [Option<Vec2>; 2], room: f32, points: &mut Vec<Vec3>) {
    /// Below this, which is the sine of the angle between both edges, they go on in nearly the same direction.
    const STRAIGHT: f32 = 0.1;
    let (before, next) = match sides {
        [None, None] => return,
        // A chain ends as if its edges turned back to where they came from.
        [Some(before), None] => (before, Vec2::new(-before.y, before.x)),
        [None, Some(next)] => (Vec2::new(next.y, -next.x), next),
        [Some(before), Some(next)] => (before, next),
    };
    // Angles are headings here, so `y` is how far east a direction goes.
    let moved = |heading: Vec2| corner + Vec3::new(heading.y * room, heading.x * room, 0.0);
    let further = sum(before, Vec2::from_angle(FRAC_PI_4));
    let back = difference(before, Vec2::from_angle(PI));
    if compare(difference(further, next), difference(further, back)).is_gt() {
        let turn = difference(before, next);
        // The middle of the shorter way.
        let side = if quarter(turn) < 2 { angle::Side::Left } else { angle::Side::Right };
        points.extend([before, Arc { start: next, end: before, turn: side }.middle(), next].map(moved));
        return;
    }
    let sine = next.y * before.x - next.x * before.y;
    if sine.abs() > STRAIGHT {
        let scale = room / sine;
        points.push(corner + Vec3::new(before.x - next.x, next.y - before.y, 0.0) * scale);
    } else {
        points.push(moved(before));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_floor::Floor;

    #[test]
    fn somebody_near_the_end_of_a_floor_sees_it() {
        let mut meshes = Meshes::default();
        let mesh = Floor::new(4, 4).add(&mut meshes, 1);
        let circle = Sphere { center: Vec3::new(150.0, 30.0, 0.0), radius: 40.0 };
        let [outline] = &around_place(&meshes, [mesh], &circle, 10.0)[..] else { panic!("one edge") };
        // It goes east, and the floor is on its left. So its ends are 10 beyond it, and the middle is on the floor.
        assert!(outline.points.contains(&Vec3::new(100.0, 10.0, 0.0)), "{outline:?}");
        assert!(!outline.contains(circle.center) && outline.contains(Vec3::new(150.0, 5.0, 0.0)));
        assert!(around_place(&meshes, [mesh], &Sphere { radius: 30.0, ..circle }, 10.0).is_empty());
    }

    fn points(points: &[[f32; 2]]) -> Vec<Vec3> {
        points.iter().map(|&[x, y]| Vec3::new(x, y, 1.0)).collect()
    }

    #[test]
    fn edges_become_chains() {
        assert_eq!(join([[1, 2], [4, 5], [2, 3], [0, 1], [8, 9]]), [vec![0, 1, 2, 3], vec![4, 5], vec![8, 9]]);
        // One that joins two takes the last chain to the place that gets free.
        assert_eq!(join([[1, 2], [3, 4], [8, 9], [2, 3]]), [vec![1, 2, 3, 4], vec![8, 9]]);
        // What closes is lost.
        assert_eq!(join([[8, 9], [1, 2], [2, 3], [3, 1]]), [vec![8, 9]]);
    }

    #[test]
    fn inner_corners_move_along_their_middle() {
        // North, then west: somebody in the south-west of the corner.
        let moved = moved_inward(&points(&[[10.0, -50.0], [10.0, 10.0], [-50.0, 10.0]]), 2.0);
        let close = |place: usize, [x, y]: [f32; 2]| moved[place].abs_diff_eq(Vec3::new(x, y, 1.0), 0.01);
        // Three points at each end, and one in the corner.
        assert_eq!(moved.len(), 7);
        assert!(close(2, [8.0, -50.0]) && close(3, [8.0, 8.0]) && close(4, [-50.0, 8.0]), "{moved:?}");
    }

    #[test]
    fn outer_corners_get_three_points() {
        // North, then east: around a corner that sticks out to somebody in the west and north.
        let moved = moved_inward(&points(&[[0.0, -50.0], [0.0, 0.0], [50.0, 0.0]]), 2.0);
        assert_eq!(moved.len(), 9);
        let middle = 2.0 * std::f32::consts::FRAC_1_SQRT_2;
        for (point, [x, y]) in moved[3..6].iter().zip([[-2.0, 0.0], [-middle, middle], [0.0, 2.0]]) {
            assert!(point.abs_diff_eq(Vec3::new(x, y, 1.0), 0.01), "{moved:?}");
        }
    }
}
