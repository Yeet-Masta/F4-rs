//! Staying on the meshes that are loaded.
//!
//! Paths stay on the meshes, but who is fast and turns late would leave them. So somebody who walks knows the edges
//! around them, and asks for another path if they go over one that their path does not cross.

use f4_core::{maths::Sphere, settings::settings};
use glam::Vec3;

use super::{Mover, Verdict, outline::Outline};
use crate::{
    follow::track::{Nearness, Track, Way},
    walk::speed::{self, Change, SLOWEST},
};

settings! {
    /// How somebody looks for edges.
    pub struct BoundsSettings {
        /// Edges that are at least so many seconds away do not matter yet.
        soonest: f32 = Ini("fNavmeshBoundsMinTimeOfImpact:Pathfinding", 0.0333),
        /// How many times half of their width somebody stays away from edges.
        room: f32 = Ini("fNavmeshBoundsActorRadiusMultiplier:Pathfinding", 1.0),
    }
}

/// What somebody knows about the edges around them. The numbers are those in saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Knowledge {
    /// Nothing, and nobody looks.
    #[default]
    None = -1,
    /// Somebody looks for them. Those from before still count.
    Pending = 0,
    /// They know them.
    Known = 1,
}

/// What somebody wants to know: [`around_place`](super::edges::around_place) gives the answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Survey {
    /// Where to look for edges.
    pub circle: Sphere,
    /// How far to move them inward.
    pub room: f32,
}

/// Keeps somebody on the meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounds {
    pub(super) knowledge: Knowledge,
    /// Seconds since they last asked.
    pub(super) age: f32,
    /// Where they were then.
    pub(super) asked_at: Vec3,
    /// The answer, until the next frame.
    answer: Option<Vec<Outline>>,
    pub(super) outlines: Vec<Outline>,
    /// How fast they get slower, in parts of their running speed per second.
    pub(super) deceleration: f32,
    /// How fast they go along the path, where 1 is walking and 2 is running.
    pub(super) pace: f32,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            knowledge: Knowledge::None,
            age: f32::MAX,
            asked_at: Vec3::MAX,
            answer: None,
            outlines: Vec::new(),
            deceleration: 0.0,
            pace: 1.0,
        }
    }
}

impl Bounds {
    /// What they know now.
    pub fn knowledge(&self) -> Knowledge {
        self.knowledge
    }

    /// The edges that they know, for [`Obstacles`](super::choice::Obstacles).
    pub fn outlines(&self) -> &[Outline] {
        &self.outlines
    }

    /// Notes how somebody goes along a path that they have got. They look for edges again at once.
    pub fn set_path(&mut self, pace: f32, deceleration: f32) {
        (self.pace, self.deceleration, self.age) = (pace, deceleration, f32::MAX);
    }

    /// Asks anew in the next frame if an answer will never come, such as after a save was read or the queue was emptied.
    pub fn ask_again(&mut self) {
        if self.knowledge == Knowledge::Pending && self.answer.is_none() {
            self.knowledge = Knowledge::None;
        }
    }

    /// Takes the answer to the last [`Survey`].
    pub fn answer(&mut self, outlines: Vec<Outline>) {
        self.answer = Some(outlines);
    }

    /// Looks after the path in a frame. Gives back what it has to be told, if anything.
    ///
    /// `track` is the path of somebody who walks along one now. Without any, nothing happens.
    pub fn next(
        &mut self,
        mover: &Mover<'_>,
        track: Option<Track<'_>>,
        settings: &BoundsSettings,
    ) -> (Verdict, Option<Survey>) {
        self.age += mover.seconds;
        let Some(track) = track else { return (Verdict::Continue, None) };
        let position = mover.body.position;
        let speed = mover.body.at_pace(self.pace);
        let deceleration = speed::acceleration(&mover.body.speeds, self.deceleration);
        let stop = (deceleration >= SLOWEST).then(|| Change::to_stop(speed, deceleration)).flatten();
        let stop = stop.map_or(0.0, |stop| stop.distance);
        let asks = match self.knowledge {
            Knowledge::None => true,
            Knowledge::Pending => {
                if let Some(outlines) = self.answer.take() {
                    (self.outlines, self.knowledge) = (outlines, Knowledge::Known);
                }
                false
            }
            Knowledge::Known => {
                /// The square of the part of the way to a stop after which they look again.
                const PART_SQUARED: f32 = 0.25;
                let moved = (self.asked_at - position).length_squared();
                speed > 0.0 && (moved > stop * stop * PART_SQUARED || stop / speed < self.age)
            }
        };
        let survey = asks.then(|| {
            (self.knowledge, self.age, self.asked_at, self.answer) = (Knowledge::Pending, 0.0, position, None);
            let room = mover.size.width * 0.5 * settings.room;
            Survey { circle: Sphere { center: position, radius: stop }, room }
        });
        let course = Course { position, velocity: mover.direction * speed, stop, radius: mover.size.radius, track };
        let leaves = self.outlines.iter().any(|outline| course.leaves(outline, settings.soonest));
        (if leaves { Verdict::Repath } else { Verdict::Continue }, survey)
    }
}

/// How somebody goes, and how they are meant to go.
struct Course<'a> {
    position: Vec3,
    velocity: Vec3,
    /// How far they get until they could stop.
    stop: f32,
    radius: f32,
    track: Track<'a>,
}

impl Course<'_> {
    /// Whether somebody is about to go over an outline that their path does not cross.
    fn leaves(&self, outline: &Outline, soonest: f32) -> bool {
        let Self { position, velocity, stop, .. } = *self;
        if soonest <= 0.0 {
            return false;
        }
        let Some(crossings) = outline.crossings([position, position + velocity]) else { return false };
        let first = crossings.first;
        if first.part > soonest {
            return false;
        }
        let [start, end] = [outline.points[first.edge], outline.points[first.edge + 1]];
        let (way, distance) = direction_and_length(closest_on_line(position, start, end) - position);
        let approach = way.dot(velocity);
        // Who walks nearly along the edge does not get to it that soon.
        if approach <= 0.0 || approach.is_nan() || distance / approach > soonest {
            return false;
        }
        // Who is exactly on the edge looks where they came from.
        let distance = if first.part > 0.0 { stop } else { -stop };
        !self.path_crosses(outline, distance)
    }

    /// Whether the path crosses an outline within a distance. A negative distance is one behind somebody.
    fn path_crosses(&self, outline: &Outline, distance: f32) -> bool {
        let track = self.track;
        let way = if distance > 0.0 { Way::Ahead } else { Way::Back };
        let end = match way {
            Way::Ahead => track.end(),
            Way::Back => 0.0,
        };
        let steps = distance.abs() / self.radius;
        // Somebody without any width would take steps for ever.
        let steps = if steps.is_finite() { (steps as usize).saturating_add(1) } else { 1 };
        let mut mark = track.closest(self.position, 0.0, Nearness::Straight).mark;
        let Some(mut before) = track.position(mark) else { return false };
        for _ in 0..steps {
            let spot = track.at_distance(mark, self.radius, way, 1.0);
            let Some(next) = spot.map(|spot| spot.position).or_else(|| track.position(end)) else { return false };
            if outline.edges().any(|edge| do_cross([before, next], edge)) {
                return true;
            }
            // At the end of the path, or if the steps are too short to get ahead, there is nothing new to look at.
            let Some(spot) = spot.filter(|spot| spot.mark != mark) else { return false };
            (mark, before) = (spot.mark, next);
        }
        false
    }
}

/// The point of an endless line that is closest to another point.
fn closest_on_line(point: Vec3, start: Vec3, end: Vec3) -> Vec3 {
    let line = end - start;
    start + line * (line.dot(point - start) / line.length_squared())
}

/// A unit vector and the length, or zeros for what is as good as 0.
pub(super) fn direction_and_length(vector: Vec3) -> (Vec3, f32) {
    const SHORTEST: f32 = 1e-6;
    let length = vector.length();
    if length > SHORTEST { (vector * (1.0 / length), length) } else { (Vec3::ZERO, 0.0) }
}

/// Whether a part of a path crosses an edge, as seen from above. To touch it with its start or end is not enough.
fn do_cross([from, to]: [Vec3; 2], [start, end]: [Vec3; 2]) -> bool {
    let side = |from: Vec3, to: Vec3, origin: Vec3| {
        (from.x - origin.x) * (to.y - origin.y) - (to.x - origin.x) * (from.y - origin.y)
    };
    let (at_end, at_start) = (side(from, to, end), side(from, to, start));
    let at_from = side(start, end, from);
    at_start * at_end <= 0.0 && (at_from + at_start - at_end) * at_from < 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Footing, PathPoint,
        avoid::{Size, outline::Side},
        walk::Body,
    };

    fn path(points: &[[f32; 2]]) -> Vec<PathPoint> {
        let places: Vec<_> = points.iter().map(|&[x, y]| Vec3::new(x, y, 0.0)).collect();
        let way = |place: usize| places[(place + 1).min(places.len() - 1)] - places[place.saturating_sub(1)];
        let point = |place: usize| PathPoint::new(Footing::Unknown, places[place], way(place) * 0.5);
        (0..places.len()).map(point).collect()
    }

    /// Somebody who runs north at 300 with an edge before them. What becomes of their path?
    fn verdict(path: &[PathPoint], edge_at: f32) -> Verdict {
        let mut speeds = f4_forms::movement::Speeds::default();
        speeds[2] = [0.0, 100.0, 300.0, 300.0];
        let body = Body { speeds, ..Body::default() };
        let size = Size { radius: 20.0, width: 40.0, ..Size::default() };
        let mover = Mover { body: &body, direction: Vec3::Y, size, seconds: 0.1 };
        let (mut bounds, settings) = (Bounds::default(), BoundsSettings::default());
        bounds.set_path(2.0, 1.0);
        let (verdict, survey) = bounds.next(&mover, Some(Track::new(path)), &settings);
        // They stop within 300 * 300 / (2 * 300).
        let circle = Sphere { center: Vec3::ZERO, radius: 150.0 };
        assert_eq!((verdict, survey), (Verdict::Continue, Some(Survey { circle, room: 20.0 })));
        let points = [[90.0, edge_at], [-90.0, edge_at]].map(|[x, y]| Vec3::new(x, y, 0.0)).to_vec();
        bounds.answer(vec![Outline { points, side: Side::Right }]);
        let (verdict, survey) = bounds.next(&mover, Some(Track::new(path)), &settings);
        assert_eq!((bounds.knowledge(), survey), (Knowledge::Known, None));
        verdict
    }

    #[test]
    fn who_leaves_the_mesh_needs_another_path() {
        let turns = path(&[[0.0, -50.0], [0.0, 0.0], [200.0, 0.0]]);
        // At 300 per second, 9.9 is less than the 0.0333 seconds for which they look ahead.
        assert_eq!(verdict(&turns, 9.9), Verdict::Repath);
        assert_eq!(verdict(&turns, 10.1), Verdict::Continue);
        // The path may go over an edge.
        assert_eq!(verdict(&path(&[[0.0, -50.0], [0.0, 0.0], [0.0, 200.0]]), 9.9), Verdict::Continue);
    }

    #[test]
    fn somebody_without_a_path_looks_for_nothing() {
        let (body, size) = (Body::default(), Size::default());
        let mover = Mover { body: &body, direction: Vec3::Y, size, seconds: 0.1 };
        let mut bounds = Bounds::default();
        assert_eq!(bounds.next(&mover, None, &BoundsSettings::default()), (Verdict::Continue, None));
        assert_eq!(bounds.knowledge(), Knowledge::None);
    }

    #[test]
    fn touching_is_not_crossing() {
        let edge = [Vec3::ZERO, Vec3::X * 2.0];
        let cross = |from: f32, to: f32| do_cross([Vec3::new(1.0, from, 0.0), Vec3::new(1.0, to, 0.0)], edge);
        assert!(cross(-1.0, 1.0) && !cross(1.0, 2.0) && !cross(0.0, 1.0));
    }
}
