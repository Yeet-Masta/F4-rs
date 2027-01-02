//! Following a path where nobody sees it.
//!
//! Places that are not loaded have no triangles, so there is only the way over whole meshes. Somebody there does not walk.
//! Now and then they are put to where they would have got to.

use std::ops::ControlFlow;

use f4_forms::navmesh::Place;
use glam::Vec3;

use super::{Course, Event, Task, Warp, goal_heading, track::closest_on_line};
use crate::{Stop, map::is_same_space, walk::Body};

/// What a [`Traveler`] does at the moment. The numbers are those in saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TravelStage {
    /// They have no path.
    #[default]
    Rests = 0,
    /// They follow one.
    Travels = 1,
    /// They are at the goal.
    Arrived = 2,
    /// Their path does not go through any place close to them, or was taken away.
    Lost = 3,
}

/// Answers where places are that are not loaded.
pub trait Places {
    /// Whether two positions, each with the cell around it, are as close as this.
    fn is_close(&self, here: (Vec3, Place), there: (Vec3, Place), distance: f32) -> bool;

    /// The cell around a position in the same space as another place, if there is one.
    fn cell_at(&self, position: Vec3, near: Place) -> Option<Place>;
}

/// Somebody who follows a path where nobody sees them.
#[derive(Clone, Debug, Default)]
pub struct Traveler {
    pub(super) stage: TravelStage,
    pub(super) task: Option<Task>,
    pub(super) course: Option<Course>,
}

/// A place on a way over stops, by the stop before it and the part of the way to the next.
#[derive(Clone, Copy, Debug)]
struct Passed {
    stop: usize,
    part: f32,
}

impl Traveler {
    /// What they do at the moment.
    pub fn stage(&self) -> TravelStage {
        self.stage
    }

    /// Their path, if they have one.
    pub fn course(&self) -> Option<&Course> {
        self.course.as_ref()
    }

    /// Whether they have got to where they wanted, or never wanted anything.
    pub fn has_arrived(&self) -> bool {
        matches!(self.stage, TravelStage::Rests | TravelStage::Arrived)
    }

    /// Whether they were on a path that ended early.
    pub fn was_interrupted(&self) -> bool {
        self.stage == TravelStage::Lost
    }

    /// Whether they need another path.
    pub fn needs_path(&self) -> bool {
        self.was_interrupted()
    }

    /// Whether they are on their way.
    pub fn is_busy(&self) -> bool {
        self.stage == TravelStage::Travels
    }

    /// Stops them where they are. They have not arrived then.
    pub fn stop(&mut self) {
        *self = Self { stage: TravelStage::Lost, ..Self::default() };
    }

    /// Goes along a path from now on.
    pub fn set_path(&mut self, task: Task, course: Course) {
        (self.task, self.course, self.stage) = (Some(task), Some(course), TravelStage::Travels);
    }

    /// Forgets the path. Who was on it has not arrived.
    pub fn clear_path(&mut self) {
        let stage = match self.stage {
            TravelStage::Rests | TravelStage::Arrived => TravelStage::Rests,
            TravelStage::Travels | TravelStage::Lost => TravelStage::Lost,
        };
        *self = Self { stage, ..Self::default() };
    }

    /// Goes on for some seconds. `place` is the cell around them.
    pub fn next(&mut self, body: &Body, place: Place, seconds: f32, places: &dyn Places) -> Vec<Event> {
        let mut events = Vec::new();
        if self.stage != TravelStage::Travels || seconds <= 0.0 {
            return events;
        }
        let (Some(task), Some(course)) = (&self.task, &self.course) else { return events };
        let stops = &course.path.stops;
        let goal = (task.goal.position, task.goal.place);
        if task.is_open || places.is_close((body.position, place), goal, task.goal.radius) {
            self.stage = TravelStage::Arrived;
            return events;
        }
        let Some(mark) = closest(stops, body.position, place, places) else {
            self.stage = TravelStage::Lost;
            return events;
        };
        // Who is exactly at a door with which the way begins never goes through it.
        let Some(passed) = passed(stops, mark) else { return events };
        let speed = body.at_pace(task.usual.pace);
        if speed <= 0.0 {
            return events;
        }
        let mut left = speed * seconds;
        let mut to_goal = length_from(stops, mark);
        if !task.is_soft {
            to_goal -= task.goal.radius;
        }
        let gets_there = to_goal >= 0.0 && left > to_goal;
        if gets_there {
            left = to_goal;
        }
        let mut trip = Trip { task, stops, body, places, gets_there, events: &mut events };
        let Passed { mut stop, mut part } = passed;
        while left > 0.0 && stop + 1 < stops.len() {
            match trip.go(Passed { stop, part }, left) {
                ControlFlow::Continue(length) => left -= length,
                ControlFlow::Break(()) => break,
            }
            (stop, part) = (stop + 1, 0.0);
        }
        events
    }
}

/// The way of somebody in one go.
struct Trip<'a> {
    task: &'a Task,
    stops: &'a [Stop],
    body: &'a Body,
    places: &'a dyn Places,
    gets_there: bool,
    events: &'a mut Vec<Event>,
}

impl Trip<'_> {
    /// Goes to the next stop, or as far as there is time. Gives how long the way was if there is time left.
    fn go(&mut self, from: Passed, left: f32) -> ControlFlow<(), f32> {
        let length = length_of(self.stops, from.stop);
        if length * (1.0 - from.part) <= left {
            let next = &self.stops[from.stop + 1];
            let angles = self.goal_angles(self.body.angles.y).unwrap_or(self.body.angles);
            self.warp(next.position, next.place, Vec3 { x: self.body.angles.x, ..angles });
            if next.door.is_some() {
                self.events.push(Event::Acts(from.stop + 1));
            }
            return ControlFlow::Continue(length);
        }
        let inverse = 1.0 / length;
        let mut part = inverse * left + from.part;
        let mut found = self.place_at(from.stop as f32 + part);
        if self.gets_there && !self.task.is_open {
            /// How far to go on at a time until the goal is close.
            const STEP: f32 = 10.0;
            let goal = (self.task.goal.position, self.task.goal.place);
            while let Some(here) = found
                && part < 1.0
                && !self.places.is_close(here, goal, self.task.goal.radius)
            {
                part = (inverse * STEP + part).min(1.0);
                found = self.place_at(from.stop as f32 + part);
            }
        }
        if let Some((position, place)) = found {
            let looks = self.gets_there && matches!(self.task.goal.facing, Some(crate::Facing::Heading(_)));
            let angles = self.goal_angles(0.0).filter(|_| looks);
            self.warp(position, place, angles.unwrap_or(self.body.angles.with_x(0.0)));
        }
        ControlFlow::Break(())
    }

    /// A place on the way, if no door is there.
    fn place_at(&self, mark: f32) -> Option<(Vec3, Place)> {
        let passed = passed(self.stops, mark)?;
        let [from, to] = [passed.stop, passed.stop + 1].map(|stop| &self.stops[stop]);
        let way = (to.position - from.position) * passed.part;
        let position = from.position + way;
        let place = is_same_space(from.place, to.place).then(|| self.places.cell_at(position, from.place))??;
        Some((position, place))
    }

    /// How the goal wants somebody to stand who leans by this.
    fn goal_angles(&self, lean: f32) -> Option<Vec3> {
        let goal = &self.task.goal;
        goal.facing?;
        let heading = goal_heading(goal, goal.position).unwrap_or(self.body.angles.z);
        Some(Vec3::new(0.0, lean, heading))
    }

    fn warp(&mut self, position: Vec3, place: Place, angles: Vec3) {
        let position = position + Vec3::Z * self.task.float_height.unwrap_or(0.0);
        self.events.push(Event::Warps(Warp { position, place, angles }));
    }
}

/// How long the way from a stop to the next is, as seen from above. To go through a door takes no time.
fn length_of(stops: &[Stop], stop: usize) -> f32 {
    if stops[stop].door.is_some() { 0.0 } else { level_distance(stops, stop) }
}

/// How far a stop is from the next, as seen from above.
fn level_distance(stops: &[Stop], stop: usize) -> f32 {
    (stops[stop + 1].position - stops[stop].position).truncate().length()
}

/// How long the rest of the way is, as the original has it.
///
/// Somebody who has more than one stop ahead counts what lies behind them since the last one, and not what is ahead. Both
/// sides of a door count as far apart as they are. So they can stop too early, or walk on beyond the edge of the goal.
fn length_from(stops: &[Stop], mark: f32) -> f32 {
    /// Shorter ways count as nothing.
    const SHORTEST: f32 = 0.0001;
    let last = stops.len() - 2;
    let left = (last + 1) as f32 - mark;
    if left <= SHORTEST {
        return 0.0;
    }
    let stop = mark as usize;
    if stop == last {
        return length_of(stops, last) * left;
    }
    let ends = level_distance(stops, stop) * (mark - stop as f32) + level_distance(stops, last);
    (stop + 1..last).fold(ends, |sum, stop| sum + level_distance(stops, stop))
}

/// The place on the way that is closest to somebody: the number of the stop before it, and the part of the way behind
/// that. Only stops in the same space count.
fn closest(stops: &[Stop], position: Vec3, place: Place, places: &dyn Places) -> Option<f32> {
    let mut best: Option<(f32, f32)> = None;
    let mut keep = |distance: f32, mark: f32| {
        if best.is_none_or(|(least, _)| distance < least) {
            best = Some((distance, mark));
        }
    };
    let is_here = |stop: usize| stops.get(stop).is_some_and(|stop| is_same_space(stop.place, place));
    for stop in 0..stops.len() {
        if !is_here(stop) {
            continue;
        }
        if is_here(stop + 1) {
            let (part, there) = closest_on_line(position, [stops[stop].position, stops[stop + 1].position]);
            if places.cell_at(there, stops[stop].place).is_some() {
                keep(there.distance_squared(position), stop as f32 + part);
            }
        } else if stop == 0 || !is_here(stop - 1) {
            keep(stops[stop].position.distance_squared(position), stop as f32);
        }
    }
    best.map(|(_, mark)| mark)
}

/// The numbers of the stops behind and before somebody, for who asks whether more of the way is loaded by now.
pub fn stops_around(stops: &[Stop], position: Vec3, place: Place, places: &dyn Places) -> Option<[usize; 2]> {
    let Passed { stop, .. } = passed(stops, closest(stops, position, place, places)?)?;
    Some([stop, stop + 1])
}

/// The stop before a place. Who is exactly at a door counts as behind the way there.
fn passed(stops: &[Stop], mark: f32) -> Option<Passed> {
    let last = stops.len().checked_sub(2)?;
    let stop = mark as usize;
    let stop = if stop > last {
        last
    } else if mark == stop as f32 && stops[stop].door.is_some() {
        stop.checked_sub(1)?
    } else {
        stop
    };
    Some(Passed { stop, part: mark - stop as f32 })
}
