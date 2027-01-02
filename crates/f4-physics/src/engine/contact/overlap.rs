//! Where two flat sides lie over each other, and which points of that stand for the whole.

use glam::{Vec2, Vec3};

use super::solid::{MOST_CORNERS, Polygon};
use crate::engine::body::Place;

/// Two sides as one sees them along a direction, and the corners of what both cover.
///
/// The corners have fixed places: first those of the first side, then where each edge of the second side comes into the
/// first one, and then where it goes out. So one can find a corner again in the next step, when both have moved a little.
#[derive(Clone, Debug)]
pub struct Overlap {
    corners: [Option<Corner>; MOST_CORNERS * 3],
    /// How many corners each side has room for. The last corner of a side is repeated until there are a multiple of four.
    first: usize,
    second: usize,
    /// How many corners the second side has without the repeated ones.
    second_corners: usize,
    plane: Plane,
    /// How far the two sides are apart where they are the nearest, if they had no end.
    pub nearest: f32,
}

/// A corner of an [`Overlap`]. It is also there if it is not part of both sides, as the one of the next step is then found
/// from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    place: Vec2,
    /// How far the two sides are apart there.
    pub distance: f32,
    /// Whether both sides cover it.
    pub is_valid: bool,
}

/// How corners are put back from the picture into space.
#[derive(Clone, Copy, Debug)]
struct Plane {
    origin: Vec3,
    u: Vec3,
    v: Vec3,
}

/// An edge in the picture.
#[derive(Clone, Copy, Debug)]
struct Edge {
    from: Vec2,
    way: Vec2,
}

impl Overlap {
    /// How many corners a contact has at most.
    pub const MOST: usize = 4;

    /// What two sides have in common that are seen along `normal`, which points from the second to the first.
    ///
    /// Each side is in its own body, and `place` is where the second body is, seen from the first one, as is `normal`.
    ///
    /// Sides that lie flat on each other are equally near everywhere but for the last digits, and these then decide which
    /// corner comes first. So everything is worked out in the order of the original, and the distances of the second side
    /// in its own body.
    pub fn new(first: &Polygon, second: &Polygon, place: &Place, normal: Vec3) -> Self {
        /// Edges that end almost on another one still count as ending there.
        const SLACK: f32 = 1e-5;
        /// How far beyond an edge a corner may be, in meters.
        const MARGIN: f32 = 1e-3;

        let second_normal = place.rotation * second.normal;
        let second_distance = second.distance + second_normal.dot(place.position);
        let (seen_along, [first_part, second_part]) = parts_along(first.normal, second_normal, normal);
        let slopes = [first.normal * -first_part, second_normal * second_part];
        let to_second = place.rotation.transpose();
        let (u, v) = across(seen_along);
        let origin = first.corners()[0];
        let origin_in_second = place.local(origin);
        let [first_room, second_room] = [first, second].map(|side| side.corners().len().next_multiple_of(4));

        // How far something is from the plane of the other side, along the normal.
        let above_second = |point: Vec3| slopes[1].dot(point) - second_distance * second_part;
        let first_slope_in_second = to_second * slopes[0];
        let firsts = seen(first, first_room, |corner| {
            let way = corner - origin;
            (Vec2::new(way.dot(u), way.dot(v)), above_second(corner))
        });
        let (u_in_second, v_in_second) = (to_second * u, to_second * v);
        let seconds = seen(second, second_room, |corner| {
            let way = corner - origin_in_second;
            (Vec2::new(way.dot(u_in_second), way.dot(v_in_second)), way.dot(first_slope_in_second))
        });
        let edge = |corners: &[(Vec2, f32); MOST_CORNERS], room: usize, at: usize| {
            let (from, to) = (corners[at].0, corners[(at + 1) % room].0);
            Edge { from, way: to - from }
        };

        let mut corners = [None; MOST_CORNERS * 3];
        let mut beyond = [f32::NEG_INFINITY; MOST_CORNERS];
        for at in 0..second_room {
            let own = edge(&seconds, second_room, at);
            let direction = own.way.normalize_or_zero();
            for (beyond, (corner, _)) in beyond.iter_mut().zip(&firsts[..first_room]) {
                // The first side is counterclockwise in the picture, and the second one clockwise.
                *beyond = beyond.max((own.from - *corner).perp_dot(direction));
            }
            let (mut start, mut end) = (f32::NEG_INFINITY, f32::INFINITY);
            for other in 0..first_room {
                let (from, to) = own.part_inside(edge(&firsts, first_room, other));
                (start, end) = (start.max(from), end.min(to));
            }
            let (start, end) = (start.min(1.0 + SLACK), end.max(-SLACK));
            let (distance, next) = (seconds[at].1, seconds[(at + 1) % second_room].1);
            let corner = |part: f32, is_valid: bool| Corner {
                place: own.from + own.way * part,
                distance: distance + (next - distance) * part,
                is_valid: is_valid && start <= end,
            };
            corners[first_room + at] = Some(corner(start, start >= 0.0));
            corners[first_room + second_room + at] = Some(corner(end, end < 1.0));
        }
        for (at, &(place, distance)) in firsts.iter().enumerate().take(first_room) {
            corners[at] = Some(Corner { place, distance, is_valid: beyond[at] < MARGIN });
        }

        // Points of the picture are put onto the plane of the second side.
        let down = |way: Vec3| way - seen_along * slopes[1].dot(way);
        let plane = Plane { origin: origin - seen_along * above_second(origin), u: down(u), v: down(v) };
        let lowest = first.corners().iter().map(|&corner| normal.dot(corner - origin)).fold(f32::INFINITY, f32::min);
        let normal_in_second = to_second * normal;
        let highest = second.corners().iter().map(|&corner| normal_in_second.dot(corner - origin_in_second));
        let highest = highest.fold(f32::NEG_INFINITY, f32::max);
        Self {
            corners,
            first: first_room,
            second: second_room,
            second_corners: second.corners().len(),
            plane,
            nearest: lowest - highest,
        }
    }

    /// A corner by its place, if it is one of both sides.
    pub fn corner(&self, at: u8) -> Option<&Corner> {
        self.corners.get(usize::from(at))?.as_ref().filter(|corner| corner.is_valid)
    }

    /// Those that both sides cover.
    fn valid(&self) -> impl Iterator<Item = (u8, &Corner)> {
        (0..)
            .zip(&self.corners)
            .filter_map(|(at, corner)| Some((at, corner.as_ref()?)))
            .filter(|(_, corner)| corner.is_valid)
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        self.valid().count()
    }

    /// Where a corner is in space, on the second side.
    pub fn point(&self, at: u8) -> Vec3 {
        let place = self.place(at);
        self.plane.origin + self.plane.u * place.x + self.plane.v * place.y
    }

    /// How far the sides are apart at a corner, which need not be one of both.
    pub fn distance(&self, at: u8) -> f32 {
        self.corners.get(usize::from(at)).copied().flatten().map_or(f32::INFINITY, |corner| corner.distance)
    }

    fn place(&self, at: u8) -> Vec2 {
        self.corners.get(usize::from(at)).copied().flatten().map_or(Vec2::ZERO, |corner| corner.place)
    }

    /// The square of how far two corners are from each other in the picture.
    pub fn distance_between(&self, one: u8, other: u8) -> f32 {
        self.place(one).distance_squared(self.place(other))
    }

    /// How far the sides are apart where they are the nearest and lie over each other.
    pub fn closest(&self) -> f32 {
        self.valid().map(|(_, corner)| corner.distance).fold(f32::INFINITY, f32::min)
    }

    /// A corner that takes the place of one that both sides do not cover any more: the other end of the edge, or the
    /// beginning of the next one. Corners of the first side have none.
    pub fn instead_of(&self, at: u8) -> Option<u8> {
        let edge = usize::from(at).checked_sub(self.first)?;
        let instead = if let Some(end) = edge.checked_sub(self.second) {
            if end + 1 < self.second_corners { end + 1 } else { 0 }
        } else {
            self.second + edge.checked_sub(1).unwrap_or(self.second_corners - 1)
        };
        let instead = (self.first + instead) as u8;
        self.corner(instead).map(|_| instead)
    }

    /// The corners that stand for the whole: the nearest one, the one that is farthest from it, and the two that are
    /// farthest to both sides of the line between them. What is near counts more.
    ///
    /// `accuracy` is how exact distances are, in meters.
    pub fn pick(&self, accuracy: f32) -> Picked {
        let mut picked = Picked::default();
        let Some((nearest, nearest_corner)) = self.best(|corner| -corner.distance, f32::MIN, Tie::Early) else {
            return picked;
        };
        let away = |corner: &Corner| corner.place.distance_squared(nearest_corner.place);
        let (farthest, farthest_corner) = self.best(away, f32::MIN, Tie::Early).unwrap_or((nearest, nearest_corner));
        picked.push(nearest);
        if farthest == nearest {
            return picked;
        }
        let line = nearest_corner.place - farthest_corner.place;
        let aside = |corner: &Corner| {
            let height = corner.distance - nearest_corner.distance + accuracy * 2.0;
            line.perp_dot(corner.place - nearest_corner.place) * (1.0 / height)
        };
        // Without any, it is the nearest one again.
        let [right, left] = [1.0, -1.0]
            .map(|sign| self.best(|corner| aside(corner) * sign, 0.0, Tie::Late).map_or(nearest, |(at, _)| at));
        picked.push(farthest);
        for at in [right, left] {
            if !picked.contains(at) {
                picked.push(at);
            }
        }
        if picked.corners().len() < Self::MOST {
            // Any others that are somewhere else.
            for (at, corner) in self.valid() {
                if picked.corners().len() == Self::MOST {
                    break;
                }
                if picked.corners()[..3.min(picked.count)].iter().all(|&known| self.place(known) != corner.place) {
                    picked.push(at);
                }
            }
        }
        picked
    }

    /// The valid corner for which something is largest, and larger than `least`.
    ///
    /// The original looks at four at once. So of several that are equally good, the first one of each fourth counts, and
    /// `tie` says which of these. It matters a lot: on sides that lie flat on each other, all are equally near.
    fn best(&self, value: impl Fn(&Corner) -> f32, least: f32, tie: Tie) -> Option<(u8, &Corner)> {
        let mut lanes: [Option<(u8, &Corner, f32)>; 4] = [None; 4];
        for (at, corner) in self.valid() {
            let lane = &mut lanes[usize::from(at % 4)];
            let value = value(corner);
            if value > lane.map_or(least, |(.., value)| value) {
                *lane = Some((at, corner, value));
            }
        }
        let best = tie.order().into_iter().filter_map(|lane| lanes[lane]);
        let best = best.reduce(|best, other| if other.2 > best.2 { other } else { best });
        best.map(|(at, corner, _)| (at, corner))
    }
}

/// Which of the four corners that were looked at together is taken if several are equally good.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tie {
    Early,
    Late,
}

impl Tie {
    /// The four places, with the one first that wins against all others.
    fn order(self) -> [usize; 4] {
        match self {
            // The original compares the first with the third and the second with the fourth, and then the winners.
            Self::Early => [0, 2, 1, 3],
            Self::Late => [3, 2, 1, 0],
        }
    }
}

/// The places of up to four corners of an [`Overlap`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    corners: [u8; Overlap::MOST],
    count: usize,
}

impl Picked {
    /// The places.
    pub fn corners(&self) -> &[u8] {
        &self.corners[..self.count]
    }

    /// Whether a place is among them.
    pub fn contains(&self, at: u8) -> bool {
        self.corners().contains(&at)
    }

    /// Adds a place, if there is room.
    pub fn push(&mut self, at: u8) {
        if let Some(place) = self.corners.get_mut(self.count) {
            *place = at;
            self.count += 1;
        }
    }

    /// Takes one out, and puts the last one into its place.
    pub fn swap_remove(&mut self, index: usize) -> u8 {
        let corner = self.corners[index];
        self.count -= 1;
        self.corners[index] = self.corners[self.count];
        corner
    }
}

/// The direction along which both sides can be seen, and for each side how much longer a way along that direction is than
/// the way straight away from its plane.
///
/// A side that one sees from its edge has no such number. So the direction is turned until both can be seen. If that does
/// not help, both numbers are 0.
fn parts_along(first: Vec3, second: Vec3, normal: Vec3) -> (Vec3, [f32; 2]) {
    const MOST_TRIES: usize = 10;

    let mut turned = normal;
    for _ in 0..MOST_TRIES {
        let [along_first, along_second] = [first, second].map(|side| side.dot(turned));
        if along_first * along_first >= f32::EPSILON && along_second * along_second >= f32::EPSILON {
            return (turned, [1.0 / along_first, 1.0 / along_second]);
        }
        turned = (turned + first * 0.001 + second * 0.0015).normalize_or(normal);
    }
    (normal, [0.0; 2])
}

/// The two axes of the picture that one sees along a direction.
fn across(direction: Vec3) -> (Vec3, Vec3) {
    let Vec3 { x, y, z } = direction;
    let (in_xy, in_xz) = (x * x + y * y, x * x + z * z);
    let side = if in_xy < in_xz { Vec3::new(-z, 0.0, x) } else { Vec3::new(-y, x, 0.0) };
    let size = 1.0 / in_xy.max(in_xz).sqrt();
    (side * size, side.cross(direction) * size)
}

/// Each corner of a side as `look` sees it: its place in the picture, and how far it is from the other side. The last one
/// is repeated until there are as many as there is `room` for.
fn seen(side: &Polygon, room: usize, look: impl Fn(Vec3) -> (Vec2, f32)) -> [(Vec2, f32); MOST_CORNERS] {
    let corners = side.corners();
    let last = corners.len() - 1;
    let mut seen = [(Vec2::ZERO, 0.0); MOST_CORNERS];
    for (at, seen) in seen.iter_mut().enumerate().take(room) {
        *seen = look(corners[at.min(last)]);
    }
    seen
}

impl Edge {
    /// From where to where this edge is on the inner side of an edge of something counterclockwise, as parts of its length.
    /// It can go on beyond its ends.
    fn part_inside(self, border: Self) -> (f32, f32) {
        /// Stands for 1 / 0.
        const HUGE: f32 = 1.844_672_6e19;

        let outside = (self.from - border.from).perp_dot(border.way);
        let leaving = border.way.perp_dot(self.way);
        let part = outside * if leaving == 0.0 { HUGE } else { 1.0 / leaving };
        if leaving < 0.0 { (0.0, part) } else { (part, 1.0) }
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;
    use crate::{
        METER, Shape,
        engine::contact::solid::{Face, Solid},
    };

    /// The upper side of a block with these half sides in meters, seen from above.
    fn side(half: Vec3, face: u16) -> Polygon {
        Solid::new(&Shape::block(half * METER), 1.0).expect("it is solid").polygon(Face::Side(face))
    }

    /// The lower side of a small block on the upper one of a large block.
    fn flat(half: Vec3) -> Overlap {
        let block = Solid::new(&Shape::block(half * METER), 1.0).expect("it is solid");
        let down =
            (0..6).find(|&at| block.sides[usize::from(at)].normal == Vec3::NEG_Z).expect("there is a lower side");
        let up = (0..6).find(|&at| block.sides[usize::from(at)].normal == Vec3::Z).expect("there is an upper side");
        let place = Place { rotation: Mat3::IDENTITY, position: Vec3::new(0.25, 0.125, -half.z - 4.0) };
        Overlap::new(&side(half, down), &side(Vec3::splat(4.0), up), &place, Vec3::Z)
    }

    #[test]
    fn of_points_that_are_equally_near_the_first_comes_first() {
        let overlap = flat(Vec3::new(1.0, 2.0, 1.0));
        // All four corners of the small one, and nothing of the large one.
        assert_eq!(overlap.valid().map(|(at, _)| at).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert!(overlap.valid().all(|(_, corner)| corner.distance == 0.0));
        // The first one, the one across, and then the two beside, of which the one that comes next is first.
        assert_eq!(overlap.pick(0.005).corners(), [0, 2, 1, 3]);
    }

    #[test]
    fn four_are_looked_at_together() {
        let mut overlap = flat(Vec3::ONE);
        // If all are equally good, the first one wins, and for the points to the sides the last one.
        let best = |tie| overlap.best(|_| 1.0, 0.0, tie).map(|(at, _)| at);
        assert_eq!([best(Tie::Early), best(Tie::Late)], [Some(0), Some(3)]);
        // If the second and the third are the nearest, the third one wins, and of the first two the first.
        for (at, distance) in [(0, 1.0), (1, 0.0), (2, 0.0), (3, 1.0)] {
            overlap.corners[at].as_mut().expect("it is there").distance = distance;
        }
        assert_eq!(overlap.pick(0.005).corners()[0], 2);
        overlap.corners[0].as_mut().expect("it is there").distance = 0.0;
        assert_eq!(overlap.pick(0.005).corners()[0], 0);
    }

    #[test]
    fn what_lies_on_a_border_begins_there() {
        let [from, way] = [Vec2::ZERO, Vec2::X];
        let edge = Edge { from, way };
        // The same line, one to its left and one to its right.
        assert_eq!(edge.part_inside(Edge { from, way }), (0.0, 1.0));
        assert!(edge.part_inside(Edge { from: Vec2::NEG_Y, way }).0 < -1e18);
        assert!(edge.part_inside(Edge { from: Vec2::Y, way }).0 > 1e18);
    }
}
