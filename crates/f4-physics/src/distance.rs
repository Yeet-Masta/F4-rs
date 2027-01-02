//! How far two solid shapes are apart, and when one that moves meets the other.
//!
//! Everything solid is some points, all that is between them, and a radius around that. Two such shapes are as far
//! apart as the origin is from all differences between a point of one and a point of the other, which is solid as well.
//! So what is looked for is the point of that difference which is closest to the origin.

use glam::{DVec3, Vec3};

/// Some points, all that is between them, and what is within a radius of that.
#[derive(Clone, Copy, Debug)]
pub struct Hull<'a> {
    /// The points. There has to be one.
    pub points: &'a [Vec3],
    /// The radius.
    pub radius: f32,
}

/// How two hulls are to each other, without their radii.
#[derive(Clone, Copy, Debug)]
struct Gap {
    /// The direction from the first to the second, or the shortest way out if one is in the other.
    normal: DVec3,
    /// Less than 0 for how deep one is in the other.
    distance: f64,
    /// The point of the first hull that is closest to the second.
    point: DVec3,
}

/// Where a hull is closest to another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    /// The point on the surface of the target.
    pub point: Vec3,
    /// The direction from there to the other hull.
    pub normal: Vec3,
    /// How far it is between the surfaces. Less than 0 for how deep one is in the other.
    pub distance: f32,
}

/// Where a moving hull meets another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meeting {
    /// Which part of the way it has gone by then.
    pub fraction: f32,
    /// Where they touch then.
    pub closest: Closest,
}

/// When a moving hull counts as having met another one.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    /// How deep it has to be in the other one.
    pub depth: f32,
    /// How much less is enough, as the way there is found in steps.
    pub tolerance: f32,
}

/// A point of the difference of two hulls.
#[derive(Clone, Copy, Debug)]
struct Corner {
    /// The point of the first hull, minus that of the second.
    place: DVec3,
    /// The point of the first hull.
    point: DVec3,
    /// The places of both in their hulls.
    places: [u16; 2],
}

/// Two hulls, of which the second one has been moved.
#[derive(Clone, Copy, Debug)]
struct Pair<'a> {
    target: &'a [Vec3],
    other: &'a [Vec3],
    moved: DVec3,
}

/// The corners whose closest point to the origin is looked at, and the share that each has in that point.
#[derive(Clone, Copy, Debug)]
struct Simplex {
    corners: [(Corner, f64); 4],
    count: usize,
}

/// Where a hull is closest to a target.
pub fn closest(target: Hull, other: Hull) -> Closest {
    Pair { target: target.points, other: other.points, moved: DVec3::ZERO }.gap(DVec3::X).closest(target, other)
}

/// The nearest points of two hulls without their radii, for contacts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Between {
    /// The direction from the first to the second, or the shortest way out if one is in the other.
    pub normal: Vec3,
    /// The point of the first one.
    pub point: Vec3,
    /// Less than 0 for how deep one is in the other.
    pub distance: f32,
}

/// The points between which two hulls were the nearest. If they have moved only a little since, they still are about there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// The places of a point of the first one and of one of the second one.
    places: [[u16; 2]; 4],
    count: u8,
}

impl Start {
    /// How many points of the second one were the nearest.
    pub fn corners_of_second(&self) -> usize {
        let places = &self.places[..usize::from(self.count)];
        places
            .iter()
            .enumerate()
            .filter(|(at, [_, second])| places[..*at].iter().all(|[_, known]| known != second))
            .count()
    }
}

/// The nearest points of two sets of points. It is faster with the `start` that the last search between the same two left
/// there, and the result is the same.
pub fn between(first: &[Vec3], second: &[Vec3], start: &mut Start) -> Between {
    let pair = Pair { target: first, other: second, moved: DVec3::ZERO };
    let mut simplex = pair.simplex(start).unwrap_or_else(|| Simplex::of(pair.farthest(DVec3::X)));
    let gap = pair.gap_from(&mut simplex);
    start.count = simplex.count as u8;
    for (place, corner) in start.places.iter_mut().zip(simplex.corners()) {
        *place = corner.places;
    }
    Between { normal: gap.normal.as_vec3(), point: gap.point.as_vec3(), distance: gap.distance as f32 }
}

/// When a hull that moves along `way` meets a target, unless that is after the part `limit` of the way.
pub fn meeting(target: Hull, other: Hull, way: Vec3, limit: f32, touch: Touch) -> Option<Meeting> {
    /// The original gives up after as many.
    const MOST_STEPS: usize = 256;

    let way = way.as_dvec3();
    let enough = f64::from(target.radius) + f64::from(other.radius) - f64::from(touch.depth);
    let tolerance = f64::from(touch.tolerance);
    let mut direction = -way;
    let mut fraction = 0.0;
    for _ in 0..MOST_STEPS {
        let gap = Pair { target: target.points, other: other.points, moved: way * fraction }.gap(direction);
        let missing = gap.distance - enough;
        if missing <= tolerance {
            return Some(Meeting { fraction: fraction as f32, closest: gap.closest(target, other) });
        }
        // Nothing of the target is beyond the plane between them, so it is safe to go as far as that.
        let speed = -way.dot(gap.normal);
        if speed <= 0.0 {
            return None;
        }
        fraction += missing / speed;
        if fraction > f64::from(limit) {
            return None;
        }
        direction = gap.normal;
    }
    None
}

impl Gap {
    /// The same with the radii of both.
    fn closest(self, target: Hull, other: Hull) -> Closest {
        Closest {
            point: (self.point + self.normal * f64::from(target.radius)).as_vec3(),
            normal: self.normal.as_vec3(),
            distance: self.distance as f32 - target.radius - other.radius,
        }
    }
}

impl Pair<'_> {
    /// The corner of the difference that is farthest in a direction.
    fn farthest(&self, direction: DVec3) -> Corner {
        let (target, other) = (farthest(self.target, direction), farthest(self.other, -direction));
        self.corner([target, other])
    }

    /// The corner that two points make. Hulls that do not have them have one at their origin instead.
    fn corner(&self, places: [u16; 2]) -> Corner {
        let [point, other] = [(self.target, places[0]), (self.other, places[1])]
            .map(|(points, place)| points.get(usize::from(place)).map_or(DVec3::ZERO, |point| point.as_dvec3()));
        Corner { place: point - other - self.moved, point, places }
    }

    /// The simplex of an earlier search, if there was one.
    fn simplex(&self, start: &Start) -> Option<Simplex> {
        let (&first, rest) = start.places.get(..start.count.into())?.split_first()?;
        let mut simplex = Simplex::of(self.corner(first));
        for &places in rest {
            let corner = self.corner(places);
            if !simplex.has(corner) {
                simplex.add(corner);
            }
        }
        simplex.reduce();
        Some(simplex)
    }

    /// How far apart they are. `towards` is a guess of the direction from the first to the second.
    fn gap(&self, towards: DVec3) -> Gap {
        self.gap_from(&mut Simplex::of(self.farthest(towards)))
    }

    /// The same from some corners on, in whose place come those that were the nearest.
    fn gap_from(&self, simplex: &mut Simplex) -> Gap {
        /// More than any two hulls need, unless rounding leads in a circle.
        const MOST_STEPS: usize = 64;
        /// How much closer a corner has to be to go on, compared with the distance and with how far away the corners are.
        const PRECISION: f64 = 1e-9;
        /// What counts as no distance, compared with how far away the corners are.
        const NOTHING: f64 = 1e-9;

        for _ in 0..MOST_STEPS {
            let closest = simplex.closest();
            let squared = closest.length_squared();
            let size = simplex.corners().map(|corner| corner.place.length_squared()).fold(0.0, f64::max);
            if simplex.count == 4 || squared <= size * NOTHING * NOTHING {
                return self.depth(simplex);
            }
            let corner = self.farthest(-closest);
            let distance = squared.sqrt();
            let is_closer = squared - closest.dot(corner.place) > distance * (distance + size.sqrt()) * PRECISION;
            if !is_closer || simplex.has(corner) {
                break;
            }
            let mut next = *simplex;
            next.add(corner);
            next.reduce();
            // Rounding can lead away again when corners are almost on a plane.
            if next.count < 4 && next.closest().length_squared() >= squared {
                break;
            }
            *simplex = next;
        }
        let closest = simplex.closest();
        let distance = closest.length();
        Gap { normal: -closest / distance, distance, point: simplex.point() }
    }

    /// The shortest way out for hulls that are in each other, where `simplex` has the origin in it.
    fn depth(&self, simplex: &Simplex) -> Gap {
        /// More than the sides that the difference of two hulls of the game mostly has.
        const MOST_STEPS: usize = 128;
        /// How much farther out a corner has to be to go on, compared with how large the sides are.
        const PRECISION: f64 = 1e-7;

        let Some(mut shell) = Shell::around(self, simplex) else { return self.flat(simplex) };
        for _ in 0..MOST_STEPS {
            let side = shell.nearest();
            let corner = self.farthest(side.normal);
            let farther = side.normal.dot(corner.place) - side.distance;
            if farther <= PRECISION * corner.place.length() || !shell.add(corner) {
                break;
            }
        }
        let side = shell.nearest();
        let [a, b, c] = side.corners.map(|corner| shell.corners[corner]);
        let [u, v, w] = shares_in_triangle([a, b, c].map(|corner| corner.place - side.normal * side.distance));
        Gap { normal: side.normal, distance: -side.distance.max(0.0), point: a.point * u + b.point * v + c.point * w }
    }

    /// The same for hulls that only touch, as their difference has no room in it. They are not in each other, and
    /// the way out is straight from the sides that touch.
    fn flat(&self, simplex: &Simplex) -> Gap {
        let normal = normal_of(self.target).or_else(|| normal_of(self.other).map(|normal| -normal));
        Gap { normal: normal.unwrap_or(DVec3::Z), distance: 0.0, point: simplex.point() }
    }
}

/// The place of the point that is farthest in a direction.
fn farthest(points: &[Vec3], direction: DVec3) -> u16 {
    let mut best = (f64::NEG_INFINITY, 0);
    // The largest hulls of the game have some hundred points.
    for (place, point) in (0..).zip(points) {
        let along = point.as_dvec3().dot(direction);
        if along > best.0 {
            best = (along, place);
        }
    }
    best.1
}

/// The direction away from the first three points that are not on one line.
fn normal_of(points: &[Vec3]) -> Option<DVec3> {
    let (first, rest) = points.split_first()?;
    let mut sides = rest.iter().map(|point| (*point - *first).as_dvec3()).filter(|side| side.length_squared() > 0.0);
    let side = sides.next()?;
    sides.find_map(|other| side.cross(other).try_normalize())
}

impl Simplex {
    fn of(corner: Corner) -> Self {
        Self { corners: [(corner, 1.0); 4], count: 1 }
    }

    fn corners(&self) -> impl Iterator<Item = Corner> {
        self.corners[..self.count].iter().map(|&(corner, _)| corner)
    }

    fn add(&mut self, corner: Corner) {
        self.corners[self.count] = (corner, 0.0);
        self.count += 1;
    }

    fn has(&self, corner: Corner) -> bool {
        self.corners().any(|own| own.place == corner.place)
    }

    /// Its point that is closest to the origin, after [`reduce`](Self::reduce).
    fn closest(&self) -> DVec3 {
        self.corners[..self.count].iter().map(|(corner, share)| corner.place * *share).sum()
    }

    /// The point of the first hull there.
    fn point(&self) -> DVec3 {
        self.corners[..self.count].iter().map(|(corner, share)| corner.point * *share).sum()
    }

    /// Finds the shares of the corners in the point that is closest to the origin, and leaves out those that have none.
    ///
    /// All four stay if the origin is between them.
    fn reduce(&mut self) {
        let places = self.corners.map(|(corner, _)| corner.place);
        let shares = match self.count {
            2 => {
                let [u, v] = shares_in_line([places[0], places[1]]);
                [u, v, 0.0, 0.0]
            }
            3 => {
                let [u, v, w] = shares_in_triangle([places[0], places[1], places[2]]);
                [u, v, w, 0.0]
            }
            4 => shares_in_tetrahedron(places),
            _ => return,
        };
        let mut count = 0;
        for (index, share) in shares.into_iter().enumerate().take(self.count) {
            if share > 0.0 {
                self.corners[count] = (self.corners[index].0, share);
                count += 1;
            }
        }
        self.count = count.max(1);
    }
}

/// The shares of two corners in the point between them that is closest to the origin.
fn shares_in_line([a, b]: [DVec3; 2]) -> [f64; 2] {
    let side = b - a;
    let length = side.length_squared();
    let share = if length > 0.0 { (-a.dot(side) / length).clamp(0.0, 1.0) } else { 0.0 };
    [1.0 - share, share]
}

/// The same for three corners.
fn shares_in_triangle([a, b, c]: [DVec3; 3]) -> [f64; 3] {
    let normal = (b - a).cross(c - a);
    let size = normal.length_squared();
    // The parts of the triangle that are opposite of each corner, as seen from the origin.
    let parts = [b.cross(c), c.cross(a), a.cross(b)].map(|part| part.dot(normal));
    if size > 0.0 && parts.iter().all(|&part| part > 0.0) {
        return parts.map(|part| part / size);
    }
    // Otherwise it is on one of the three lines.
    let [ab, bc, ca] = [[a, b], [b, c], [c, a]].map(|line| {
        let [u, v] = shares_in_line(line);
        ((line[0] * u + line[1] * v).length_squared(), [u, v])
    });
    if ab.0 <= bc.0 && ab.0 <= ca.0 {
        [ab.1[0], ab.1[1], 0.0]
    } else if bc.0 <= ca.0 {
        [0.0, bc.1[0], bc.1[1]]
    } else {
        [ca.1[1], 0.0, ca.1[0]]
    }
}

/// The same for four corners. All have a share if the origin is between them.
fn shares_in_tetrahedron(corners: [DVec3; 4]) -> [f64; 4] {
    /// Each side with the corner that is not on it.
    const SIDES: [([usize; 3], usize); 4] = [([0, 1, 2], 3), ([0, 2, 3], 1), ([0, 3, 1], 2), ([1, 3, 2], 0)];
    /// The part of its length that a corner can be away from the plane of the others because of rounding.
    const FLAT: f64 = 1e-9;

    let mut best = (f64::INFINITY, [0.25; 4]);
    for (side, opposite) in SIDES {
        let [a, b, c] = side.map(|corner| corners[corner]);
        let normal = (b - a).cross(c - a);
        let height = (a - corners[opposite]).dot(normal);
        // A flat one has no inside, so each of its sides is looked at. Blocks have many corners on a plane.
        let is_flat = height.abs() <= FLAT * normal.length() * (a - corners[opposite]).length();
        let is_outside = is_flat || a.dot(normal) * height <= 0.0;
        if is_outside {
            let shares = shares_in_triangle([a, b, c]);
            let distance = (a * shares[0] + b * shares[1] + c * shares[2]).length_squared();
            if distance < best.0 {
                let mut all = [0.0; 4];
                for (corner, share) in side.into_iter().zip(shares) {
                    all[corner] = share;
                }
                best = (distance, all);
            }
        }
    }
    best.1
}

/// Triangles around the origin that are inside of the difference of two hulls, and grow until one is on its surface.
struct Shell {
    corners: Vec<Corner>,
    sides: Vec<Side>,
}

/// A triangle of a [`Shell`].
#[derive(Clone, Copy, Debug)]
struct Side {
    /// Places in [`Shell::corners`], counterclockwise as seen from outside.
    corners: [usize; 3],
    /// Points outward.
    normal: DVec3,
    /// How far it is from the origin.
    distance: f64,
}

impl Shell {
    /// Four corners around the origin, or nothing if all corners are on one plane.
    fn around(pair: &Pair, simplex: &Simplex) -> Option<Self> {
        let mut corners: Vec<_> = simplex.corners().collect();
        while corners.len() < 4 {
            corners.push(Self::corner_beside(pair, &corners)?);
        }
        let [a, b, c, d] = [0, 1, 2, 3].map(|index| corners[index].place);
        if (b - a).cross(c - a).dot(d - a) > 0.0 {
            // The last one has to be behind the triangle of the others.
            corners.swap(0, 1);
        }
        let mut shell = Self { corners, sides: Vec::with_capacity(16) };
        for side in [[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]] {
            let side = shell.side(side)?;
            shell.sides.push(side);
        }
        Some(shell)
    }

    /// A corner that is not on the point, the line or the plane that some others make.
    fn corner_beside(pair: &Pair, corners: &[Corner]) -> Option<Corner> {
        let first = corners[0].place;
        let ways: [DVec3; 6] = match corners {
            [_] => [DVec3::X, DVec3::Y, DVec3::Z, -DVec3::X, -DVec3::Y, -DVec3::Z],
            [_, second] => {
                let way = (second.place - first).normalize_or(DVec3::X);
                let (one, other) = way.any_orthonormal_pair();
                [one, other, -one, -other, one + other, -one - other]
            }
            _ => {
                let way = (corners[1].place - first).cross(corners[2].place - first).normalize_or(DVec3::Z);
                [way, -way, way, -way, way, -way]
            }
        };
        let is_beside = |corner: &Corner| {
            let way = corner.place - first;
            let least = 1e-7 * corner.place.length().max(first.length());
            match corners {
                [_] => way.length() > least,
                [_, second] => way.reject_from(second.place - first).length() > least,
                _ => way.dot(ways[0]).abs() > least,
            }
        };
        ways.into_iter().map(|way| pair.farthest(way)).find(is_beside)
    }

    fn side(&self, corners: [usize; 3]) -> Option<Side> {
        let [a, b, c] = corners.map(|corner| self.corners[corner].place);
        let normal = (b - a).cross(c - a).try_normalize()?;
        Some(Side { corners, normal, distance: normal.dot(a) })
    }

    /// The side that is closest to the origin.
    fn nearest(&self) -> Side {
        let mut nearest = self.sides[0];
        for side in &self.sides {
            if side.distance < nearest.distance {
                nearest = *side;
            }
        }
        nearest
    }

    /// Goes out to a corner. Does nothing if that would leave a hole, as happens when corners are too close together.
    fn add(&mut self, corner: Corner) -> bool {
        let new = self.corners.len();
        self.corners.push(corner);
        let sees = |side: &Side| side.normal.dot(corner.place) > side.distance;
        let lines = |side: &Side| {
            let [a, b, c] = side.corners;
            [[a, b], [b, c], [c, a]]
        };
        let seen: Vec<_> = self.sides.iter().filter(|side| sees(side)).flat_map(lines).collect();
        // A line that two seen sides share has both directions. The others are the rim of what is taken away.
        let rim = seen.iter().filter(|[from, to]| !seen.contains(&[*to, *from]));
        let Some(added) = rim.map(|&[from, to]| self.side([from, to, new])).collect::<Option<Vec<_>>>() else {
            return false;
        };
        if added.is_empty() {
            return false;
        }
        self.sides.retain(|side| !sees(side));
        self.sides.extend(added);
        true
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;

    use super::*;
    use crate::shape::Shape;

    fn block(half_size: Vec3, center: Vec3) -> Vec<Vec3> {
        let Shape::Convex { points, .. } = Shape::block(half_size) else { panic!("no block") };
        points.into_iter().map(|point| point + center).collect()
    }

    fn any_vector(random: &mut Random) -> Vec3 {
        Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
    }

    const TOUCH: Touch = Touch { depth: 0.0, tolerance: 1e-4 };

    #[test]
    fn blocks_beside_each_other() {
        let target = block(Vec3::ONE, Vec3::ZERO);
        let other = block(Vec3::ONE, Vec3::new(5.0, 0.5, 0.0));
        let found = closest(Hull { points: &target, radius: 0.25 }, Hull { points: &other, radius: 0.5 });
        assert!((found.distance - 2.25).abs() < 1e-5 && found.normal.abs_diff_eq(Vec3::X, 1e-5), "{found:?}");
        assert!((found.point.x - 1.25).abs() < 1e-5, "{found:?}");
        // Corner against corner.
        let other = block(Vec3::ONE, Vec3::splat(5.0));
        let found = closest(Hull { points: &target, radius: 0.0 }, Hull { points: &other, radius: 0.0 });
        assert!((found.distance - 3.0 * 3.0_f32.sqrt()).abs() < 1e-5 && found.point.abs_diff_eq(Vec3::ONE, 1e-5));
    }

    /// The shortest way out of a block for a smaller one is the one over the side with the least left to go.
    #[test]
    fn blocks_in_each_other() {
        let mut random = Random::new(2);
        for _ in 0..500 {
            let [size, other_size] = [(); 2].map(|()| any_vector(&mut random).abs() + 0.1);
            let center = any_vector(&mut random) * (size + other_size) * 0.95;
            let target = block(size, Vec3::ZERO);
            let other = block(other_size, center);
            let found = closest(Hull { points: &target, radius: 0.0 }, Hull { points: &other, radius: 0.0 });
            let left = size + other_size - center.abs();
            assert!((found.distance + left.min_element()).abs() < 1e-4, "{found:?} for {left}");
            let axis = found.normal.abs().max_position();
            assert!(left[axis] <= left.min_element() + 1e-4 && found.normal[axis] * center[axis] > 0.0, "{found:?}");
            assert!((found.point[axis].abs() - size[axis]).abs() < 1e-4, "{found:?}");
        }
    }

    /// Looks at many points of a triangle, and finds none that is closer.
    #[test]
    fn points_and_triangles() {
        let mut random = Random::new(3);
        for _ in 0..300 {
            let triangle: [Vec3; 3] = std::array::from_fn(|_| any_vector(&mut random));
            let point = any_vector(&mut random) * 2.0;
            let found = closest(Hull { points: &triangle, radius: 0.0 }, Hull { points: &[point], radius: 0.0 });
            let [a, b, c] = triangle;
            let places =
                (0..=100_u8).flat_map(|u| (0..=100 - u).map(move |v| (f32::from(u) / 100.0, f32::from(v) / 100.0)));
            let least =
                places.map(|(u, v)| point.distance(a + (b - a) * u + (c - a) * v)).fold(f32::INFINITY, f32::min);
            assert!(found.distance <= least + 1e-5 && found.distance > least - 0.03, "{found:?}, but {least}");
            assert!((found.point + found.normal * found.distance).abs_diff_eq(point, 1e-4), "{found:?}");
        }
    }

    /// How far two hulls are apart along a direction. No direction has more than the distance between them, and if they
    /// are in each other, none has less than the way out.
    fn apart(target: &[Vec3], other: &[Vec3], normal: Vec3) -> f32 {
        let along = |point: &Vec3| point.as_dvec3().dot(normal.as_dvec3());
        let most = target.iter().map(along).fold(f64::NEG_INFINITY, f64::max);
        (other.iter().map(along).fold(f64::INFINITY, f64::min) - most) as f32
    }

    /// Shapes of the game have many points that are almost on a plane, and sides that are long and thin.
    #[test]
    fn the_normal_proves_the_distance() {
        let mut random = Random::new(4);
        for round in 0..20_000 {
            let count = 1 + random.below(30) as usize;
            let size = (any_vector(&mut random).abs() * 300.0).max(Vec3::splat(0.01)) * Vec3::new(1.0, 0.1, 1.0);
            let mut other: Vec<_> = (0..count).map(|_| any_vector(&mut random) * size).collect();
            if round % 2 == 0 {
                // Almost flat below.
                other.iter_mut().for_each(|point| point.z = point.z.max(-0.1 * size.z) + 1e-3 * random.signed_unit());
            }
            let triangle: [Vec3; 3] = std::array::from_fn(|_| any_vector(&mut random) * Vec3::new(500.0, 500.0, 1.0));
            let way = Vec3::Z * (size.z * 0.1 + random.between(-1.0, 3.0));
            other.iter_mut().for_each(|point| *point += way);
            let hull = |points| Hull { points, radius: 0.0 };
            let found = closest(hull(&triangle), hull(&other));
            let proof = apart(&triangle, &other, found.normal);
            assert!(
                (found.distance - proof).abs() < 1e-3,
                "{round}: {found:?}, but {proof} for {triangle:?} and {other:?}"
            );
        }
    }

    /// The sides of a block have four corners on a plane, and so has the difference of two shapes then.
    #[test]
    fn corners_on_a_plane_are_no_trouble() {
        let mut random = Random::new(5);
        for round in 0..20_000 {
            let size = any_vector(&mut random).abs() * 300.0 + 1.0;
            let turn = glam::Quat::from_scaled_axis(any_vector(&mut random) * 3.0);
            let other: Vec<_> = block(size, Vec3::ZERO).into_iter().map(|corner| turn * corner).collect();
            let triangle: [Vec3; 3] = std::array::from_fn(|_| any_vector(&mut random) * 300.0);
            // Close to the side that the triangle is at.
            let hull = |points| Hull { points, radius: 0.0 };
            let first = closest(hull(&triangle), hull(&other));
            let way = -first.normal * (first.distance - random.between(-0.1, 0.1));
            let other: Vec<_> = other.iter().map(|&corner| corner + way).collect();
            let found = closest(hull(&triangle), hull(&other));
            let proof = apart(&triangle, &other, found.normal);
            assert!((found.distance - proof).abs() < 1e-3, "{round}: {found:?}, but {proof}");
        }
    }

    #[test]
    fn what_only_touches_has_no_distance() {
        let triangle = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let on_it = [Vec3::new(0.25, 0.25, 0.0)];
        let found = closest(Hull { points: &triangle, radius: 0.0 }, Hull { points: &on_it, radius: 0.5 });
        assert_eq!((found.distance, found.normal.abs()), (-0.5, Vec3::Z));
        let same = closest(Hull { points: &on_it, radius: 1.0 }, Hull { points: &on_it, radius: 1.0 });
        assert!(same.distance == -2.0 && same.normal.is_normalized(), "{same:?}");
    }

    #[test]
    fn a_ball_meets_a_block() {
        let target = block(Vec3::ONE, Vec3::ZERO);
        let target = Hull { points: &target, radius: 0.0 };
        let start = [Vec3::new(5.0, 0.0, 0.0)];
        let ball = Hull { points: &start, radius: 0.5 };
        let met = meeting(target, ball, Vec3::X * -7.0, 1.0, TOUCH).expect("it is in the way");
        assert!((met.fraction - 0.5).abs() < 1e-4 && met.closest.point.abs_diff_eq(Vec3::X, 1e-3), "{met:?}");
        // Deeper, over before, away from it, and beside it.
        let deep = Touch { depth: 0.1, tolerance: 1e-5 };
        let met = meeting(target, ball, Vec3::X * -7.0, 1.0, deep).expect("it is in the way");
        assert!((met.fraction - 3.6 / 7.0).abs() < 1e-5, "{met:?}");
        assert_eq!(meeting(target, ball, Vec3::X * -7.0, 0.4, TOUCH), None);
        assert_eq!(meeting(target, ball, Vec3::X, 1.0, TOUCH), None);
        assert_eq!(meeting(target, ball, Vec3::new(-4.0, 4.0, 0.0), 1.0, TOUCH), None);
        // It touches from the start.
        let near = [Vec3::new(1.2, 0.0, 0.0)];
        let met = meeting(target, Hull { points: &near, radius: 0.5 }, Vec3::Y, 1.0, TOUCH).expect("they touch");
        assert!(met.fraction == 0.0 && (met.closest.distance + 0.3).abs() < 1e-5, "{met:?}");
    }
}
