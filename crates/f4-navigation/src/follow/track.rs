//! Places on a path: where somebody is on it, and what comes after that.
//!
//! A place has a number, its [`Mark`]: that of the point before it, and how much of the curve to the next point lies
//! behind it. So 2.5 is halfway between the third and the fourth point.

use f4_core::settings::settings;
use glam::Vec3;

use super::gait::length;
use crate::{PathPoint, Spline, walk::speed::through_curve};

settings! {
    /// How finely curves are looked at for how sharp they are.
    pub struct TrackSettings {
        /// Into how many steps a path is divided.
        steps: i32 = Ini("iFindMaxSpeedMinIterationCount:Pathfinding", 10),
        /// The shortest step, as part of the usual one.
        shortest_step: f32 = Ini("fFindMaxSpeedMinParamIncrementPercent:Pathfinding", 0.1),
    }
}

/// The number of a place on a path, see the [module](self).
pub type Mark = f32;

/// A place on a path, with its number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    /// Its number.
    pub mark: Mark,
    /// Where it is.
    pub position: Vec3,
}

/// In which direction something is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// To the end.
    Ahead,
    /// To the start.
    Back,
}

/// How the closest place is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nearness {
    /// As the crow flies.
    Straight,
    /// For somebody on the ground: a place above or below them is as good, up to 180 units.
    Level,
}

/// What a distance is measured from.
#[derive(Clone, Copy, Debug)]
enum Center {
    Point(Vec3),
    /// A post that is this much higher and lower than its middle.
    Post(Vec3, f32),
}

impl Center {
    fn distance_squared(self, position: Vec3) -> f32 {
        match self {
            Self::Point(center) => square(position - center),
            Self::Post(middle, half) => distance_from_post_squared(position, middle, half),
        }
    }
}

/// The square of the length, added up as in the original, as a last bit can decide where somebody is.
fn square(vector: Vec3) -> f32 {
    vector.x * vector.x + vector.y * vector.y + vector.z * vector.z
}

/// The square of the distance from an upright post.
pub(super) fn distance_from_post_squared(position: Vec3, middle: Vec3, half: f32) -> f32 {
    let [x, y] = [middle.x - position.x, middle.y - position.y];
    let level = y * y + x * x;
    let beyond = |end: f32| (end - position.z) * (end - position.z);
    if position.z < middle.z - half {
        level + beyond(middle.z - half)
    } else if position.z > middle.z + half {
        level + beyond(middle.z + half)
    } else {
        level
    }
}

/// The points of a path, and the curves between them.
#[derive(Clone, Copy, Debug)]
pub struct Track<'a> {
    points: &'a [PathPoint],
}

impl<'a> Track<'a> {
    /// The track through some points.
    pub fn new(points: &'a [PathPoint]) -> Self {
        Self { points }
    }

    /// The number of the last point. Without any points, it is 0.
    pub fn end(self) -> Mark {
        self.points.len().saturating_sub(1) as f32
    }

    /// The curve behind a point.
    fn curve(self, number: usize) -> Option<Spline> {
        Some(Spline::new(self.points.get(number)?, self.points.get(number + 1)?))
    }

    /// The straight way from a point to the next.
    fn straight(self, number: usize) -> Option<Vec3> {
        Some(self.points.get(number + 1)?.position - self.points.get(number)?.position)
    }

    /// The point before a place, and how much of the curve lies behind it.
    fn split(mark: Mark) -> (usize, f32) {
        let number = mark as usize;
        (number, mark - number as f32)
    }

    /// Where a place is. Nothing if it is beyond the end.
    pub fn position(self, mark: Mark) -> Option<Vec3> {
        let (number, part) = Self::split(mark);
        match self.curve(number) {
            Some(curve) => Some(curve.point(part)),
            None => self.points.last().filter(|_| mark == self.end()).map(|last| last.position),
        }
    }

    /// Where the path leads from a place. It can have any length. Nothing beyond the end.
    pub fn tangent(self, mark: Mark) -> Option<Vec3> {
        /// How far beyond the end a place can be.
        const SLACK: f32 = 0.0001;
        let (number, part) = Self::split(mark);
        match self.curve(number) {
            Some(curve) => Some(curve.tangent(part)),
            None => self.points.last().filter(|_| mark - self.end() < SLACK).map(|last| last.tangent),
        }
    }

    /// How sharply the path turns at a place: the radius of the circle that fits there, or nothing if it is straight.
    fn turn_radius(self, mark: Mark) -> Option<f32> {
        /// Below this, it counts as straight.
        const STRAIGHT: f32 = 0.1;
        let (number, part) = Self::split(mark);
        let tangent = self.curve(number)?.tangent(part);
        let (from, to) = (&self.points[number], &self.points[number + 1]);
        let cubic = from.position * 2.0 + to.position * -2.0 + from.tangent + to.tangent;
        let quadratic = from.position * -3.0 + to.position * 3.0 + from.tangent * -2.0 + to.tangent * -1.0;
        let change = cubic * (6.0 * part) + quadratic * 2.0;
        let bend = (change.x * tangent.y - change.y * tangent.x).abs();
        let speed = (tangent.x * tangent.x + tangent.y * tangent.y).sqrt();
        (bend > STRAIGHT).then_some(speed * speed * speed / bend)
    }

    /// The first place ahead or back that is so far away from a place, as the crow flies, give or take `tolerance`.
    /// Nothing if the path ends before.
    pub fn at_distance(self, from: Mark, distance: f32, way: Way, tolerance: f32) -> Option<Spot> {
        let center = self.position(from).or(self.points.last().map(|last| last.position))?;
        self.find(Center::Point(center), from, distance, way, tolerance)
    }

    /// The last place before the end that is at the edge of a goal with a radius, which reaches so far up and down.
    pub(super) fn edge_of(self, goal: Vec3, radius: f32, half_height: f32) -> Option<Spot> {
        self.find(Center::Post(goal, half_height), self.end(), radius, Way::Back, 1.0)
    }

    fn find(self, center: Center, from: Mark, distance: f32, way: Way, tolerance: f32) -> Option<Spot> {
        let (first, part) = Self::split(from);
        let search = |number: usize, part: f32| {
            let found =
                find_on_curve((&self.curve(number)?, self.straight(number)?), center, part, distance, way, tolerance)?;
            Some(Spot { mark: found.mark + number as f32, ..found })
        };
        let last = self.points.len().checked_sub(2)?;
        match way {
            Way::Ahead if from >= self.end() => None,
            Way::Ahead => search(first, part).or_else(|| (first + 1..=last).find_map(|number| search(number, 0.0))),
            Way::Back if from <= 0.0 => None,
            Way::Back => {
                let first = first.min(last);
                search(first, from - first as f32).or_else(|| (0..first).rev().find_map(|number| search(number, 1.0)))
            }
        }
    }

    /// The place that is closest to a position, from a place on. The first one that is within 10 units is close enough.
    pub fn closest(self, position: Vec3, from: Mark, nearness: Nearness) -> Spot {
        const CLOSE_ENOUGH: f32 = 10.0;
        let (first, mut part) = Self::split(from);
        if self.curve(first).is_none() {
            let position = self.points.last().map_or(position, |last| last.position);
            return Spot { mark: self.end(), position };
        }
        let mut best = (Spot { mark: 0.0, position: Vec3::MAX }, f32::MAX);
        for (number, curve) in (first..).map_while(|number| Some((number, self.curve(number)?))) {
            let (found, distance) = closest_on_curve(&curve, position, part, nearness);
            part = 0.0;
            if distance <= best.1 {
                let mark = (number as f32 + found.mark).clamp(0.0, self.end());
                best = (Spot { mark, position: found.position }, distance);
                if distance < CLOSE_ENOUGH {
                    break;
                }
            }
        }
        best.0
    }

    /// About how long the path is between two places. It is 0 if the second one is not behind the first.
    pub fn length_between(self, from: Mark, to: Mark) -> f32 {
        /// Places that are closer than this are the same.
        const SAME: f32 = 0.0001;
        if to - from <= SAME {
            return 0.0;
        }
        let ((first, start), last) = (Self::split(from), (to - SAME) as usize);
        let end = to - last as f32;
        let length = |number: usize, [start, end]: [f32; 2]| {
            self.curve(number).map_or(0.0, |curve| about_length(&curve, start, end))
        };
        if first == last {
            return length(first, [start, end]);
        }
        let ends = length(first, [start, 1.0]) + length(last, [0.0, end]);
        (first + 1..last).fold(ends, |sum, number| sum + length(number, [0.0, 1.0]))
    }

    /// Where somebody is who walks so far along the path, and the end if that is closer. It is less exact than
    /// [`Self::at_distance`], but goes along the curves. Without any points, there is nothing.
    pub fn after_walking(self, from: Mark, distance: f32) -> Option<Spot> {
        const TOLERANCE: f32 = 10.0;
        let end = Spot { mark: self.end(), position: self.points.last()?.position };
        let (mut number, mut part) = Self::split(from);
        let mut left = distance;
        while let Some(curve) = self.curve(number) {
            let length = about_length(&curve, part, 1.0);
            if length > left {
                let center = Center::Point(curve.point(part));
                let found = find_on_curve((&curve, self.straight(number)?), center, part, left, Way::Ahead, TOLERANCE);
                let place = |found: Spot| Spot { mark: number as f32 + found.mark, ..found };
                let next = || Spot { mark: (number + 1) as f32, position: self.points[number + 1].position };
                return Some(found.map_or_else(next, place));
            }
            if length == left {
                // The original gives the end of the whole path for who gets exactly to one of its points.
                break;
            }
            left -= length;
            (number, part) = (number + 1, 0.0);
        }
        Some(end)
    }

    /// The radius of the sharpest turn within a distance, or nothing if the path is straight.
    pub fn sharpest_turn(self, from: Mark, distance: f32, settings: &TrackSettings) -> Option<f32> {
        if self.points.is_empty() {
            return None;
        }
        let usual = 1.0 / settings.steps as f32;
        let shortest = settings.shortest_step * usual;
        let step = match self.at_distance(from, distance, Way::Ahead, 1.0) {
            Some(end) => ((end.mark - from) * usual).min(usual).max(shortest),
            None => usual.min(self.end()).max(shortest),
        };
        // Settings can be 0, and then the search would never end.
        if step.is_nan() || step <= 0.0 {
            return None;
        }
        let mut sharpest = f32::MAX;
        let mut look = |mark: Mark| sharpest = self.turn_radius(mark).map_or(sharpest, |radius| radius.min(sharpest));
        let mut mark = from;
        let mut position = self.position(mark).unwrap_or_default();
        let mut walked = 0.0;
        while walked <= distance {
            look(mark);
            let next = mark + step;
            if mark as usize + 1 == next as usize {
                // Curves can turn another way behind a point, so that is looked at too.
                let point = self.points.get(next as usize).map_or(position, |point| point.position);
                walked += length(position - point);
                position = point;
                mark = next.floor();
                look(mark);
            }
            if next > self.end() {
                break;
            }
            let Some(there) = self.position(next) else { break };
            walked += length(position - there);
            (position, mark) = (there, next);
        }
        (sharpest < f32::MAX).then_some(sharpest)
    }

    /// The fastest that somebody can go if they look in a direction now and have to look along the path at a place.
    ///
    /// `turn` is how fast they turn now, `fastest` the most that they can, and `acceleration` how quickly that changes.
    pub(super) fn fastest_to(self, place: Mark, heading: f32, distance: f32, turn: [f32; 3]) -> Option<f32> {
        let [turn, acceleration, fastest] = turn;
        let there = f4_core::maths::heading(self.tangent(place)?)?;
        through_curve(turn, crate::walk::angles::wrapped(there - heading), distance, fastest, acceleration)
    }
}

/// About how long a part of a curve is: as long as two straight lines.
fn about_length(curve: &Spline, from: f32, to: f32) -> f32 {
    let mut before = curve.point(from);
    let mut length = 0.0;
    for step in [1.0, 2.0] {
        let point = curve.point((step * (to - from) * 0.5 + from).clamp(0.0, 1.0));
        let way = point - before;
        length += (way.y * way.y + way.x * way.x + way.z * way.z).sqrt();
        before = point;
    }
    length
}

/// The place of a curve that is closest to a position, and how far away that is. The curve counts as ten straight lines.
fn closest_on_curve(curve: &Spline, position: Vec3, from: f32, nearness: Nearness) -> (Spot, f32) {
    const LINES: u32 = 10;
    const LINE: f32 = 1.0 / LINES as f32;
    let first = (from / LINE) as u32;
    let mut best = (Spot { mark: 0.0, position: curve.point(0.0) }, f32::MAX);
    let (mut start, mut before) = (from, curve.point(from));
    let mut end = (first as f32 + 1.0) * LINE;
    let mut length = end - from;
    for _ in first..LINES {
        let point = curve.point(end);
        let (part, closest, distance) = match nearness {
            Nearness::Straight => {
                let (part, closest) = closest_on_line(position, [before, point]);
                (part, closest, square(position - closest).sqrt())
            }
            Nearness::Level => closest_to_post(position, [before, point]),
        };
        if distance <= best.1 {
            best = (Spot { mark: (part * length + start).clamp(0.0, 1.0), position: closest }, distance);
        }
        (before, start, length) = (point, end, LINE);
        end = (end + LINE).clamp(0.0, 1.0);
    }
    best
}

/// The closest place on a line, and which part of it is before that.
pub(super) fn closest_on_line(position: Vec3, [start, end]: [Vec3; 2]) -> (f32, Vec3) {
    /// Shorter lines are points.
    const SHORTEST: f32 = f32::EPSILON;
    let way = end - start;
    let length = square(way);
    let along = (position - start).dot(way);
    if length < SHORTEST {
        (1.0, end)
    } else if along <= 0.0 {
        (0.0, start)
    } else if length <= along {
        (1.0, end)
    } else {
        let part = along / length;
        (part, way * part + start)
    }
}

/// The place on a line that is closest to a post through a position, and how far away it is from that.
fn closest_to_post(position: Vec3, [start, end]: [Vec3; 2]) -> (f32, Vec3, f32) {
    /// How high the post is above its middle.
    const HALF: f32 = 180.0;
    /// Below this, the line is upright.
    const UPRIGHT: f32 = 0.001;
    let (foot, top) = (position - Vec3::Z * HALF, position + Vec3::Z * HALF);
    let (line, post, apart) = (end - start, top - foot, start - foot);
    let [line_line, line_post, post_post] = [line.dot(line), line.dot(post), post.dot(post)];
    let [line_apart, post_apart] = [line.dot(apart), post.dot(apart)];
    let determinant = line_line * post_post - line_post * line_post;
    let (on_line, on_post) = if determinant < UPRIGHT {
        (0.0, if line_post > post_post { line_apart / line_post } else { post_apart / post_post })
    } else {
        let inverse = 1.0 / determinant;
        (
            (line_post * post_apart - post_post * line_apart) * inverse,
            (line_line * post_apart - line_post * line_apart) * inverse,
        )
    };
    let on_line = on_line.clamp(0.0, 1.0);
    let closest = line * on_line + start;
    let way = closest - (post * on_post.clamp(0.0, 1.0) + foot);
    (on_line, closest, square(way).sqrt())
}

/// Looks for a place on a curve by halving, beginning with a guess. `straight` is the way from its start to its end.
fn find_on_curve(
    (curve, straight): (&Spline, Vec3),
    center: Center,
    from: f32,
    distance: f32,
    way: Way,
    tolerance: f32,
) -> Option<Spot> {
    /// A first guess: the curve is longer than the straight line by this factor.
    const LONGER: f32 = 1.5;
    /// How close to an end the search gives up, as part of the tolerance. It is earlier if the distance does not lie
    /// between those of both ends.
    const FINE: f32 = 0.01;
    const COARSE: f32 = 0.1;
    let from = from.clamp(0.0, 1.0);
    let spot = |part: f32| Spot { mark: part, position: curve.point(part) };
    if tolerance >= distance {
        return Some(spot(from));
    }
    let squared = |part: f32| center.distance_squared(curve.point(part));
    let [least, most] = [distance - tolerance, distance + tolerance].map(|distance| distance * distance);
    let inverse = 1.0 / straight.length();
    let guess = inverse * distance * LONGER;
    let (mut low, mut high, guess) = match way {
        Way::Ahead => (from, 1.0, guess + from),
        Way::Back => (0.0, from, from - guess),
    };
    let mut part = guess.min(high).max(low);
    let over = [low, high].map(|part| squared(part) - distance * distance);
    let precision = if over[0] * over[1] < 0.0 { COARSE } else { FINE };
    let end = (inverse * tolerance * precision).clamp(0.0001, 0.1);
    loop {
        let there = squared(part);
        let (is_before, is_behind) = match way {
            Way::Ahead => (there < least, there > most),
            Way::Back => (there > most, there < least),
        };
        if is_before {
            if part >= 1.0 - end {
                return None;
            }
            low = part;
        } else if is_behind {
            if part <= end {
                return None;
            }
            high = part;
        } else {
            return Some(spot(part));
        }
        let middle = (high + low) * 0.5;
        if middle == part {
            return Some(spot(part));
        }
        part = middle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Footing;

    /// A path along these points, straight from each to the next.
    fn points(places: &[[f32; 2]]) -> Vec<PathPoint> {
        places.iter().map(|&[x, y]| PathPoint::new(Footing::Unknown, Vec3::new(x, y, 0.0), Vec3::ZERO)).collect()
    }

    #[test]
    fn places_are_between_points() {
        let points = points(&[[0.0, 0.0], [100.0, 0.0], [100.0, 200.0]]);
        let track = Track::new(&points);
        assert_eq!(track.end(), 2.0);
        assert_eq!(track.position(0.5), Some(Vec3::new(50.0, 0.0, 0.0)));
        assert_eq!(track.position(2.0), Some(Vec3::new(100.0, 200.0, 0.0)));
        assert_eq!(track.position(2.1), None);
        assert!((track.length_between(0.5, 1.5) - 150.0).abs() < 1e-3);
        assert_eq!(track.length_between(1.5, 0.5), 0.0);
    }

    #[test]
    fn places_are_found_ahead_and_back() {
        let points = points(&[[0.0, 0.0], [100.0, 0.0], [100.0, 200.0]]);
        let track = Track::new(&points);
        let ahead = track.at_distance(0.0, 60.0, Way::Ahead, 1.0).unwrap();
        assert!((ahead.position.x - 60.0).abs() <= 1.0 && ahead.mark < 1.0, "{ahead:?}");
        let back = track.at_distance(2.0, 150.0, Way::Back, 1.0).unwrap();
        assert!((back.position.y - 50.0).abs() <= 1.0 && back.mark > 1.0, "{back:?}");
        assert_eq!(track.at_distance(0.0, 300.0, Way::Ahead, 1.0), None);
        let edge = track.edge_of(Vec3::new(100.0, 200.0, 50.0), 20.0, 60.0).unwrap();
        assert!((edge.position.y - 180.0).abs() <= 1.0, "{edge:?}");
        assert_eq!(track.after_walking(0.0, 1000.0).unwrap().mark, 2.0);
    }

    #[test]
    fn the_closest_place_is_ahead() {
        let points = points(&[[0.0, 0.0], [100.0, 0.0], [100.0, 200.0]]);
        let track = Track::new(&points);
        let spot = track.closest(Vec3::new(120.0, 100.0, 0.0), 0.0, Nearness::Straight);
        assert!((spot.position - Vec3::new(100.0, 100.0, 0.0)).length() < 1e-3, "{spot:?}");
        // What lies behind does not count.
        let spot = track.closest(Vec3::new(0.0, 0.0, 0.0), 1.0, Nearness::Straight);
        assert_eq!(spot.mark, 1.0);
        // Who is above the path is on it.
        let spot = track.closest(Vec3::new(50.0, 0.0, 100.0), 0.0, Nearness::Level);
        assert!((spot.mark - 0.5).abs() < 1e-3, "{spot:?}");
    }

    #[test]
    fn straight_paths_have_no_turns() {
        let straight = points(&[[0.0, 0.0], [100.0, 0.0]]);
        assert_eq!(Track::new(&straight).sharpest_turn(0.0, 50.0, &TrackSettings::default()), None);
        let mut round = points(&[[0.0, 0.0], [100.0, 100.0]]);
        (round[0].tangent, round[1].tangent) = (Vec3::X * 150.0, Vec3::Y * 150.0);
        let radius = Track::new(&round).sharpest_turn(0.0, 200.0, &TrackSettings::default()).unwrap();
        assert!((50.0..130.0).contains(&radius), "{radius}");
    }
}
