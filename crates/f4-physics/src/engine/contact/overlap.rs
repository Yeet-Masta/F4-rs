//! Where two flat sides lie over each other, and which points of that stand for the whole.

use glam::{Vec2, Vec3};

use super::solid::{MOST_CORNERS, Polygon, across};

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
    pub fn new(first: &Polygon, second: &Polygon, normal: Vec3) -> Self {
        /// Edges that end almost on another one still count as ending there.
        const SLACK: f32 = 1e-5;
        /// How far beyond an edge a corner may be, in meters.
        const MARGIN: f32 = 1e-3;

        let (seen_along, slopes) = slopes(first, second, normal);
        let (u, v) = across(seen_along);
        let origin = first.corners()[0];
        let flat = |point: Vec3| Vec2::new((point - origin).dot(u), (point - origin).dot(v));
        let [first_room, second_room] = [first, second].map(|side| side.corners().len().next_multiple_of(4));

        // How far something is from the plane of the other side, along the normal.
        let above_second = |point: Vec3| slopes[1].dot(point) - slopes[1].dot(second.normal) * second.distance;
        let below_first = |point: Vec3| slopes[0].dot(point) - slopes[0].dot(first.normal) * first.distance;
        let seen = |side: &Polygon, room: usize, distance: &dyn Fn(Vec3) -> f32| {
            let corners = side.corners();
            let last = corners.len() - 1;
            let mut seen = [(Vec2::ZERO, 0.0); MOST_CORNERS];
            for (at, seen) in seen.iter_mut().enumerate().take(room) {
                let corner = corners[at.min(last)];
                *seen = (flat(corner), distance(corner));
            }
            seen
        };
        let firsts = seen(first, first_room, &above_second);
        let seconds = seen(second, second_room, &below_first);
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
                // The second side is counterclockwise in the picture, and the first one clockwise.
                *beyond = beyond.max((*corner - own.from).perp_dot(direction));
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
        let highest =
            second.corners().iter().map(|&corner| normal.dot(corner - origin)).fold(f32::NEG_INFINITY, f32::max);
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
        let Some((nearest, nearest_corner)) = self.best(|corner| -corner.distance, f32::MIN) else { return picked };
        let away = |corner: &Corner| corner.place.distance_squared(nearest_corner.place);
        let (farthest, farthest_corner) = self.best(away, f32::MIN).unwrap_or((nearest, nearest_corner));
        picked.push(nearest);
        if farthest == nearest {
            return picked;
        }
        let line = nearest_corner.place - farthest_corner.place;
        let aside = |corner: &Corner| {
            let height = corner.distance - nearest_corner.distance + accuracy * 2.0;
            line.perp_dot(corner.place - nearest_corner.place) / height
        };
        // Without any, it is the nearest one again.
        let [left, right] =
            [1.0, -1.0].map(|sign| self.best(|corner| aside(corner) * sign, 0.0).map_or(nearest, |(at, _)| at));
        picked.push(farthest);
        for at in [left, right] {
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
    /// The original looks at four at once. So of several that are equally good, the first one of each fourth counts, and of
    /// these the last one.
    fn best(&self, value: impl Fn(&Corner) -> f32, least: f32) -> Option<(u8, &Corner)> {
        let mut best: [Option<(u8, &Corner, f32)>; 4] = [None; 4];
        for (at, corner) in self.valid() {
            let lane = &mut best[usize::from(at % 4)];
            let value = value(corner);
            if value > lane.map_or(least, |(.., value)| value) {
                *lane = Some((at, corner, value));
            }
        }
        let best = best.into_iter().flatten().max_by(|one, other| one.2.total_cmp(&other.2));
        best.map(|(at, corner, _)| (at, corner))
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

/// For both sides, how much farther away its plane is for each step along the axes, if one goes along the normal.
///
/// A side that one sees from its edge has no such plane. So the normal is turned until both can be seen.
fn slopes(first: &Polygon, second: &Polygon, normal: Vec3) -> (Vec3, [Vec3; 2]) {
    const MOST_TRIES: usize = 10;

    let mut turned = normal;
    for _ in 0..MOST_TRIES {
        let [along_first, along_second] = [first, second].map(|side| side.normal.dot(turned));
        if along_first * along_first >= f32::EPSILON && along_second * along_second >= f32::EPSILON {
            return (turned, [first.normal / -along_first, second.normal / along_second]);
        }
        turned = (turned + first.normal * 0.001 + second.normal * 0.0015).normalize_or(normal);
    }
    (normal, [Vec3::ZERO; 2])
}

impl Edge {
    /// From where to where this edge is on the inner side of an edge of something clockwise, as parts of its length. It can
    /// go on beyond its ends.
    fn part_inside(self, border: Self) -> (f32, f32) {
        let outside = border.way.perp_dot(self.from - border.from);
        let leaving = border.way.perp_dot(self.way);
        if leaving > 0.0 {
            (0.0, -outside / leaving)
        } else if leaving < 0.0 {
            (-outside / leaving, 1.0)
        } else if outside > 0.0 {
            (f32::INFINITY, 1.0)
        } else {
            (f32::NEG_INFINITY, 1.0)
        }
    }
}
