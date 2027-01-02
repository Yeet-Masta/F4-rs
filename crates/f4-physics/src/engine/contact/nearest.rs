//! The nearest points of two solid pieces that are apart, as exact as the original finds them.
//!
//! Each piece has up to four corners, between which its nearest point is. In each round those that do not matter are
//! dropped, and then the corner of each piece that is the farthest towards the other one is looked for. If none is nearer,
//! the search ends.
//!
//! [`distance::between`](crate::distance::between) finds the same with more digits. But the original is content with a
//! hundredth of a millimeter, and so its directions are off by up to a hundred-thousandth. Of two corners that are about
//! equally near, this decides which one is the first point of a contact.

use glam::{Vec2, Vec3};

use crate::engine::body::Place;

/// What a search found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nearest {
    /// The pieces are apart.
    Apart {
        /// From the second to the first, in the first one.
        normal: Vec3,
        /// The nearest point of the first one.
        point: Vec3,
        distance: f32,
    },
    /// They are farther apart than asked for, by at least this distance in all.
    TooFar(f32),
    /// They touch or are in each other.
    Inside,
}

/// The corners between which the nearest points were. If both have moved only a little, they still are about there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Start {
    numbers: [[u16; 3]; 2],
    /// It is 0 before the first search, which begins with the first corner of each.
    counts: [u8; 2],
}

/// A corner of a piece.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Corner {
    /// Where it is, seen from the first piece.
    place: Vec3,
    /// Its place among the corners of its piece.
    number: u16,
}

/// Corners of a piece, of which each counts for its nearest point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Simplex {
    corners: [Corner; 4],
    count: usize,
}

/// Both pieces in a search. The first one is at 0, and the second one at 1.
#[derive(Clone, Copy, Debug)]
struct Both {
    sides: [Simplex; 2],
    /// From the second to the first, as the last round found it.
    way: Vec3,
    /// How far the last point was on the inner side of each edge of a triangle. Less than 0 is inside.
    edges: Vec3,
    /// The nearest point of the first one, if it is on an edge.
    on_edge: Vec3,
    /// Whether the last round ended with an edge of the second piece. Only then an edge and a triangle are looked at from
    /// the beginning. If not, the triangle was there before, and the edge has a new end.
    had_edges: bool,
}

/// What an edge and a triangle became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// The edge goes through the triangle.
    Inside,
    /// One end of the edge is over the triangle.
    PointAndTriangle,
    /// Only an edge of the triangle matters.
    TwoEdges,
}

/// Looks for the nearest points of two pieces. `place` is where the second one is, seen from the first one, and nobody
/// needs to know more if they are farther apart than `limit`.
pub fn search(pieces: [&[Vec3]; 2], place: &Place, limit: f32, start: &mut Start) -> Nearest {
    /// How much nearer a corner has to be to count, in meters, and by how much that grows with each round.
    const ACCURACY: f32 = 1e-5;
    const GROWTH: f32 = 1.4;

    let corner = |side: usize, number: u16| {
        let own = pieces[side][usize::from(number)];
        Corner { place: if side == 0 { own } else { place.point(own) }, number }
    };
    let mut both = Both::new(start, corner);
    let mut accuracy = ACCURACY;
    let found = loop {
        accuracy *= GROWTH;
        let Some(way) = both.reduce() else { break Nearest::Inside };
        let squared = way.length_squared();
        let part = 1.0 / squared.sqrt();
        let distance = both.between().dot(way) * part;
        let normal = way * part;
        both.way = normal;
        if distance < accuracy || squared < accuracy.powi(4) {
            break Nearest::Inside;
        }
        let first = corner(0, farthest(pieces[0], -normal));
        let second = corner(1, farthest(pieces[1], place.rotation.transpose() * normal));
        let apart = normal.dot(first.place - second.place);
        if apart > limit {
            break Nearest::TooFar(apart);
        }
        let new = [first, second];
        // How much nearer to the other piece a new corner is than an old one.
        let towards_other = [-normal, normal];
        let gain = |side: usize, old: &Corner| towards_other[side].dot(new[side].place - old.place);
        let gains = [0, 1].map(|side| gain(side, &both.sides[side].corners[0]));
        let side = usize::from(gains[1] > accuracy && (gains[0] <= accuracy || gains[1] > gains[0]));
        let is_known = |old: &Corner| gain(side, old) < accuracy;
        // What is not a number is not nearer either.
        let is_nearer = gains[side] > accuracy;
        if !is_nearer || both.sides[side].all()[1..].iter().any(is_known) {
            break both.end(normal);
        }
        both.sides[side].push(new[side]);
    };
    *start = if found == Nearest::Inside { Start::default() } else { both.start() };
    found
}

/// The place of the corner that is the farthest in a direction.
///
/// The original looks at four corners at once, and repeats the last one until there are enough. That decides which one it
/// takes if several are equally far.
fn farthest(corners: &[Vec3], direction: Vec3) -> u16 {
    /// Of the best of each fourth, the one that comes first here wins if they are equal.
    const ORDER: [usize; 4] = [2, 3, 0, 1];

    let last = corners.len() - 1;
    let mut best = [(f32::NEG_INFINITY, 0); 4];
    for at in 0..corners.len().next_multiple_of(4) {
        let number = at.min(last);
        let way = direction.dot(corners[number]);
        if way > best[at % 4].0 {
            best[at % 4] = (way, number);
        }
    }
    let better = |one: (f32, usize), other: (f32, usize)| if other.0 > one.0 { other } else { one };
    ORDER.map(|lane| best[lane]).into_iter().reduce(better).map_or(0, |(_, number)| number as u16)
}

impl Simplex {
    fn all(&self) -> &[Corner] {
        &self.corners[..self.count]
    }

    fn places(&self) -> [Vec3; 4] {
        self.corners.map(|corner| corner.place)
    }

    fn push(&mut self, corner: Corner) {
        self.corners[self.count] = corner;
        self.count += 1;
    }

    /// Keeps only one corner.
    fn keep(&mut self, at: usize) {
        self.corners[0] = self.corners[at];
        self.count = 1;
    }

    /// Takes a corner of a triangle out, so that an edge is left.
    fn drop_of_triangle(&mut self, at: usize) {
        self.corners[at] = self.corners[2];
        self.count = 2;
    }
}

impl Both {
    fn new(start: &Start, corner: impl Fn(usize, u16) -> Corner) -> Self {
        let sides = [0, 1].map(|side| {
            let mut simplex = Simplex::default();
            for &number in &start.numbers[side][..usize::from(start.counts[side].max(1))] {
                simplex.push(corner(side, number));
            }
            simplex
        });
        Self { sides, way: Vec3::ZERO, edges: Vec3::ZERO, on_edge: Vec3::ZERO, had_edges: false }
    }

    fn start(&self) -> Start {
        Start {
            numbers: self.sides.map(|side| [0, 1, 2].map(|at| side.corners[at].number)),
            counts: self.sides.map(|side| side.count.min(3) as u8),
        }
    }

    /// From the first corner of the second to that of the first.
    fn between(&self) -> Vec3 {
        self.sides[0].corners[0].place - self.sides[1].corners[0].place
    }

    /// The result, after no corner is nearer.
    fn end(&self, normal: Vec3) -> Nearest {
        let distance = self.between().dot(normal);
        let [first, second] = self.sides;
        let point = if first.count == 1 {
            first.corners[0].place
        } else if second.count == 1 {
            second.corners[0].place + normal * distance
        } else {
            self.on_edge
        };
        Nearest::Apart { normal, point, distance }
    }

    /// Drops all corners that do not matter, and returns the way from the nearest point of the second to that of the
    /// first, in any length. There is none if one is in the other.
    fn reduce(&mut self) -> Option<Vec3> {
        let way = loop {
            let way = match self.sides.map(|side| side.count) {
                [1, 1] => Some(self.between()),
                [1, 2] => Some(self.point_and_edge(0)),
                [2, 1] => Some(-self.point_and_edge(1)),
                [1, 3] => self.point_and_triangle(0),
                [3, 1] => self.point_and_triangle(1),
                [2, 2] => self.two_edges(),
                [2, 3] | [3, 2] => {
                    let edge = usize::from(self.sides[0].count == 3);
                    match self.edge_and_triangle(edge) {
                        Next::Inside => return None,
                        Next::PointAndTriangle => {
                            self.sides[edge].count = 1;
                            Some(self.way)
                        }
                        Next::TwoEdges => {
                            self.sides[0].count = 2;
                            self.sides[1].count = 2;
                            None
                        }
                    }
                }
                [1, 4] | [4, 1] => {
                    let point = usize::from(self.sides[0].count == 4);
                    let sign = if point == 0 { 1.0 } else { -1.0 };
                    let drop = nearest_side(self.sides[point].corners[0].place, self.sides[1 - point].places(), sign)?;
                    let solid = &mut self.sides[1 - point];
                    solid.corners[drop] = solid.corners[3];
                    solid.count = 3;
                    None
                }
                _ => return None,
            };
            if let Some(way) = way {
                break way;
            }
        };
        self.had_edges = self.sides[1].count == 2;
        Some(way)
    }

    /// The way from an edge to the only corner of the side `point`.
    fn point_and_edge(&mut self, point: usize) -> Vec3 {
        let corner = self.sides[point].corners[0].place;
        let edge = &mut self.sides[1 - point];
        let [from, to, ..] = edge.places();
        let (along, one, other) = (to - from, to - corner, from - corner);
        let (ahead, behind) = (one.dot(along), other.dot(along));
        if ahead * behind < 0.0 {
            let way = other * ahead - one * behind;
            return along.cross(along.cross(way)) * (1.0 / along.length_squared());
        }
        edge.keep(usize::from(ahead <= 0.0));
        corner - edge.corners[0].place
    }

    /// Whether a point is on the inner side of each edge of the triangle of a side. The edges are those opposite to each
    /// corner.
    ///
    /// Also returns the normal of the triangle.
    fn inside_edges(&mut self, point: Vec3, triangle: usize) -> ([bool; 3], Vec3) {
        let [a, b, c, _] = self.sides[triangle].places();
        let edges = [c - b, a - c, b - a];
        let normal = edges[0].cross(edges[1]);
        let beyond = |from: Vec3, edge: Vec3| (point - from).cross(edge).dot(normal);
        self.edges = Vec3::new(beyond(b, edges[0]), beyond(c, edges[1]), beyond(a, edges[2]));
        (self.edges.to_array().map(|edge| edge < 0.0), normal)
    }

    /// The same, and if the point is over the triangle, turns this so that its normal goes from the second to the first.
    /// This normal is the way then.
    fn over_triangle(&mut self, point: Vec3, triangle: usize) -> ([bool; 3], Vec3) {
        let (inside, normal) = self.inside_edges(point, triangle);
        if inside != [true; 3] || normal.dot(self.between()) >= 0.0 {
            return (inside, normal);
        }
        self.sides[triangle].corners.swap(0, 1);
        self.edges = Vec3::new(self.edges.y, self.edges.x, self.edges.z);
        (inside, -normal)
    }

    /// The only corner of the side `point` against a triangle. If the point is not over it, some corners are dropped, and
    /// there is no way yet.
    fn point_and_triangle(&mut self, point: usize) -> Option<Vec3> {
        /// The two other corners beside each.
        const BESIDE: [[usize; 2]; 3] = [[2, 1], [0, 2], [1, 0]];

        let corner = self.sides[point].corners[0].place;
        let (inside, normal) = self.over_triangle(corner, 1 - point);
        let triangle = &mut self.sides[1 - point];
        match inside.iter().filter(|&&inside| inside).count() {
            3 => return Some(normal),
            2 => triangle.drop_of_triangle(inside.iter().position(|&inside| !inside).unwrap_or_default()),
            1 => {
                // It is beyond two edges, which meet in a corner.
                let middle = inside.iter().position(|&inside| inside).unwrap_or_default();
                let places = triangle.places();
                let is_behind = |other: usize| (corner - places[middle]).dot(places[other] - places[middle]) < 0.0;
                let [one, other] = BESIDE[middle];
                match (is_behind(one), is_behind(other)) {
                    (true, true) => triangle.keep(middle),
                    (true, false) => triangle.drop_of_triangle(one),
                    (false, _) => triangle.drop_of_triangle(other),
                }
            }
            _ => triangle.count = 1,
        }
        None
    }

    /// The edge of a side against the triangle of the other one. Corners of both that do not matter are dropped, but the
    /// counts stay.
    fn edge_and_triangle(&mut self, edge: usize) -> Next {
        let triangle = 1 - edge;
        let [from, to, ..] = self.sides[edge].places();
        let corners = self.sides[triangle].places();
        let goes_through = |one: f32, other: f32| {
            let point = from + (to - from) * (one / (one - other));
            one * other < 0.0 && is_in_triangle(point, corners)
        };
        if self.had_edges {
            let sides = [corners[1] - corners[2], corners[0] - corners[2]];
            let normal = sides[0].cross(sides[1]);
            let [one, other] = [from, to].map(|end| normal.dot(end - corners[0]));
            if goes_through(one, other) {
                return Next::Inside;
            }
            if one * other >= 0.0 {
                let nearer = usize::from(one * one >= other * other);
                let (inside, normal) = self.over_triangle([from, to][nearer], triangle);
                if inside == [true; 3] {
                    self.sides[edge].corners[0] = self.sides[edge].corners[nearer];
                    self.way = normal;
                    return Next::PointAndTriangle;
                }
            }
            let [first, second] = sides.map(|side| {
                let parts = nearest_parts((from, to - from), (corners[2], side));
                (from + (to - from) * parts.x - (corners[2] + side * parts.y)).length_squared()
            });
            self.sides[triangle].drop_of_triangle(usize::from(first > second));
            return Next::TwoEdges;
        }
        let last = self.edges;
        let [one, other] = [from, to].map(|end| self.way.dot(end - corners[0]));
        if goes_through(one, other) {
            return Next::Inside;
        }
        // The triangle was there before, and the second end of the edge is new.
        let (inside, _) = self.inside_edges(to, triangle);
        let drop = match inside.iter().filter(|&&inside| inside).count() {
            3 => {
                self.sides[edge].corners[0] = self.sides[edge].corners[1];
                return Next::PointAndTriangle;
            }
            2 => inside.iter().position(|&inside| !inside).unwrap_or_default(),
            1 => {
                // The edge that the way from the last point to the new one crosses first.
                let kept = inside.iter().position(|&inside| inside).unwrap_or_default();
                let (one, other) = ((kept + 1) % 3, (kept + 2) % 3);
                let crosses_later =
                    last[other] * (self.edges[one] - last[one]) > last[one] * (self.edges[other] - last[other]);
                if crosses_later { other } else { one }
            }
            _ => 0,
        };
        self.sides[triangle].drop_of_triangle(drop);
        Next::TwoEdges
    }

    /// Two edges. If an end of one is the nearest, the other ends are dropped, and there is no way yet.
    fn two_edges(&mut self) -> Option<Vec3> {
        let [[a, a_end, ..], [b, b_end, ..]] = self.sides.map(|side| side.places());
        let (along_a, along_b) = (a_end - a, b_end - b);
        let normal = along_a.cross(along_b);
        let (beside_a, beside_b) = (normal.cross(along_a), normal.cross(along_b));
        let between = a - b;
        // How far the line of the other edge is from both ends of each.
        let ends_of_a = [between.dot(beside_b), (b - a_end).dot(beside_b)];
        let ends_of_b = [between.dot(beside_a), (b_end - a).dot(beside_a)];
        let from_second = if normal.dot(between).is_sign_negative() { -normal } else { normal };
        match [ends_of_a[0] > 0.0, ends_of_a[1] > 0.0, ends_of_b[0] > 0.0, ends_of_b[1] > 0.0] {
            [true, true, true, true] => {
                self.on_edge = a + along_a * (ends_of_a[0] / (ends_of_a[0] + ends_of_a[1]));
                return Some(from_second);
            }
            [false, true, true, true] => self.sides[0].keep(0),
            [true, false, true, true] => self.sides[0].keep(1),
            [true, true, false, true] => self.sides[1].keep(0),
            [true, true, true, false] => self.sides[1].keep(1),
            _ => {
                let parts = nearest_parts((a, along_a), (b, along_b));
                self.on_edge = a + along_a * parts.x;
                let ends = parts.to_array().map(|part| [0.0, 1.0].iter().position(|&end| end == part));
                if ends == [None, None] {
                    return Some(from_second);
                }
                for (side, end) in self.sides.iter_mut().zip(ends) {
                    if let Some(end) = end {
                        side.keep(end);
                    }
                }
            }
        }
        None
    }
}

/// Whether a point on the plane of a triangle is in it. The triangle has the first three corners.
fn is_in_triangle(point: Vec3, [a, b, c, _]: [Vec3; 4]) -> bool {
    let normal = (b - a).cross(c - a);
    let [a, b, c] = [a, b, c].map(|corner| corner - point);
    [(b, c), (c, a), (a, b)].iter().all(|(one, other)| one.dot(other.cross(normal)) > 0.0)
}

/// Where two edges are the nearest to each other, as parts of their lengths. Each has its beginning and its way.
fn nearest_parts((a, along_a): (Vec3, Vec3), (b, along_b): (Vec3, Vec3)) -> Vec2 {
    let between = b - a;
    let mixed = along_a.dot(along_b);
    let (on_a, on_b) = (along_a.dot(between), along_b.dot(between));
    let (size_a, size_b) = (along_a.length_squared(), along_b.length_squared());
    let size = (size_a * size_b - mixed * mixed).max(f32::EPSILON);
    let part = if size <= f32::EPSILON { 1.0 } else { (on_a * size_b - on_b * mixed).clamp(0.0, size) * (1.0 / size) };
    let (per_a, per_b) = (1.0 / size_a, 1.0 / size_b);
    let second = (part * (per_b * mixed) - per_b * on_b).clamp(0.0, 1.0);
    Vec2::new((second * (per_a * mixed) + per_a * on_a).clamp(0.0, 1.0), second)
}

/// Which of the first three corners of a solid does not matter to a point, as the nearest side is the one of the three at
/// its fourth corner that is opposite. There is none if the point is in it.
///
/// `sign` is -1 if the solid belongs to the first piece.
fn nearest_side(point: Vec3, corners: [Vec3; 4], sign: f32) -> Option<usize> {
    /// The square of how far the point has to be from a side, in meters.
    const LEAST: f32 = 0.001 * 0.001;
    /// By how much the farthest side has to be farther than others.
    const CLEAR: f32 = 1.1;

    let [a, b, c, top] = corners;
    let normals = [(c - b).cross(top - b), (a - c).cross(top - c), (b - a).cross(top - a)];
    let way = (point - top) * sign;
    let heights = normals.map(|normal| normal.dot(way));
    let squares = [0, 1, 2].map(|side| {
        let size = normals[side].length_squared();
        if size == 0.0 { f32::MAX } else { heights[side] * heights[side].abs() * (1.0 / size) }
    });
    let best = (1..3).fold(0, |best, side| if squares[side] > squares[best] { side } else { best });
    if squares[best] < LEAST {
        return None;
    }
    let others = (0..3).filter(|&side| side != best).map(|side| squares[side]).fold(-f32::MAX, f32::max);
    if squares[best] > others * CLEAR {
        return Some(best);
    }
    // Of two sides that it is in front of, the one on its side of the edge between them stays.
    let mut in_front = heights.map(|height| height >= 0.0);
    for (first, second, last) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
        if in_front[first] && in_front[second] {
            let [one, other] = [first, second].map(|side| corners[side] - corners[last]);
            let (point, top) = (point - corners[last], top - corners[last]);
            let is_at_first = point.dot(one) * top.dot(other) < point.dot(other) * top.dot(one);
            in_front[if is_at_first { second } else { first }] = false;
        }
    }
    in_front.iter().position(|&in_front| in_front)
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use glam::{Mat3, Quat};

    use super::*;
    use crate::distance;

    fn at(position: Vec3) -> Place {
        Place { rotation: Mat3::IDENTITY, position }
    }

    /// The corners of a block that is two meters long along each axis.
    fn block() -> Vec<Vec3> {
        let sign = |at: u8, bit: u8| if at >> bit & 1 == 0 { -1.0 } else { 1.0 };
        (0..8).map(|at| Vec3::new(sign(at, 0), sign(at, 1), sign(at, 2))).collect()
    }

    fn any_vector(random: &mut Random) -> Vec3 {
        Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit())
    }

    #[test]
    fn of_corners_that_are_equally_far_the_order_decides() {
        // The third of each four comes first, then the fourth, the first and the second.
        assert_eq!(farthest(&[Vec3::ZERO; 4], Vec3::X), 2);
        assert_eq!(farthest(&[Vec3::ZERO, Vec3::ZERO, Vec3::NEG_X, Vec3::NEG_X], Vec3::X), 0);
        assert_eq!(farthest(&[Vec3::NEG_X, Vec3::X, Vec3::NEG_X, Vec3::X], Vec3::X), 3);
        // Of two fours, the first one.
        assert_eq!(farthest(&[Vec3::ZERO; 8], Vec3::X), 2);
        assert_eq!(farthest(&[Vec3::ZERO, Vec3::X, Vec3::X * 2.0], Vec3::X), 2);
    }

    #[test]
    fn blocks_are_apart_along_their_sides() {
        let block = block();
        let mut start = Start::default();
        let found = search([&block, &block], &at(Vec3::new(0.3, 0.2, 2.5)), 1.0, &mut start);
        let Nearest::Apart { normal, point, distance } = found else { panic!("{found:?}") };
        assert!(normal.abs_diff_eq(Vec3::NEG_Z, 1e-5) && (distance - 0.5).abs() < 1e-5, "{found:?}");
        assert!((point.z - 1.0).abs() < 1e-5, "{point}");
        // From where it ended, it comes to the same.
        let again = search([&block, &block], &at(Vec3::new(0.3, 0.2, 2.5)), 1.0, &mut start);
        let Nearest::Apart { normal: other, .. } = again else { panic!("{again:?}") };
        assert!(other.abs_diff_eq(normal, 1e-5));
    }

    #[test]
    fn a_search_ends_where_nobody_needs_to_know_more() {
        let block = block();
        let found =
            |z: f32, limit: f32| search([&block, &block], &at(Vec3::new(0.0, 0.0, z)), limit, &mut Start::default());
        let Nearest::TooFar(distance) = found(5.0, 1.0) else { panic!("{:?}", found(5.0, 1.0)) };
        assert!(distance > 1.0 && distance <= 3.0 + 1e-5, "{distance}");
        assert!(matches!(found(5.0, 3.1), Nearest::Apart { .. }));
        assert_eq!(found(1.5, 1.0), Nearest::Inside);
        // A body that is nowhere ends the search too.
        assert!(matches!(found(f32::NAN, 1.0), Nearest::Apart { .. }));
    }

    #[test]
    fn what_is_hardly_nearer_does_not_count() {
        // The second corner is nearer along the way to the first one, by a little.
        let normal = |nearer: f32| {
            let second = [Vec3::Z, Vec3::new(1.0, 0.0, 1.0 - nearer)];
            match search([&[Vec3::ZERO], &second], &at(Vec3::ZERO), 2.0, &mut Start::default()) {
                Nearest::Apart { normal, .. } => normal,
                other => panic!("{other:?}"),
            }
        };
        // In the first round, 0.000014 meters are the limit.
        assert_eq!(normal(1.3e-5), Vec3::NEG_Z);
        let found = normal(1.6e-5);
        assert!(found != Vec3::NEG_Z && found.abs_diff_eq(Vec3::NEG_Z, 2e-5), "{found}");
    }

    /// Against the search with 64 bits.
    #[test]
    fn it_finds_what_a_more_exact_search_does() {
        let mut random = Random::new(9);
        let mut counts = [0; 2];
        for round in 0..20_000 {
            let [first, second] = [(); 2].map(|()| {
                let count = 1 + random.below(20) as usize;
                let size = any_vector(&mut random).abs().max(Vec3::splat(0.05));
                (0..count).map(|_| any_vector(&mut random) * size).collect::<Vec<_>>()
            });
            let rotation = Mat3::from_quat(Quat::from_scaled_axis(any_vector(&mut random) * 3.0));
            let place = Place { rotation, position: any_vector(&mut random) * 2.0 };
            let moved: Vec<_> = second.iter().map(|&point| place.point(point)).collect();
            let exact = distance::between(&first, &moved, &mut distance::Start::default());
            match search([&first, &second], &place, f32::INFINITY, &mut Start::default()) {
                Nearest::Apart { normal, point, distance } => {
                    counts[0] += 1;
                    assert!((distance - exact.distance).abs() < 3e-4, "{round}: {distance} {exact:?}");
                    // The direction says how far they are apart along it, so a wrong one shows here.
                    let along = |points: &[Vec3]| points.iter().map(|point| point.dot(normal)).collect::<Vec<_>>();
                    let lowest = along(&first).into_iter().fold(f32::INFINITY, f32::min);
                    let highest = along(&moved).into_iter().fold(f32::NEG_INFINITY, f32::max);
                    assert!((lowest - highest - distance).abs() < 3e-4, "{round}: {normal} {exact:?}");
                    assert!((point.dot(normal) - lowest).abs() < 3e-4, "{round}: {point} {exact:?}");
                }
                Nearest::Inside => {
                    counts[1] += 1;
                    assert!(exact.distance < 1e-3, "{round}: {exact:?}");
                }
                Nearest::TooFar(distance) => panic!("{round}: nothing is that far: {distance}"),
            }
        }
        assert!(counts.iter().all(|&count| count > 400), "{counts:?}");
    }
}
