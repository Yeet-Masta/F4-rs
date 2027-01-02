//! Following a path through the air.
//!
//! What flies does not turn at points, but goes along an [`FlightArc`] through several of them, and then along the next one.

use std::f32::consts::TAU;

use f4_core::{maths, settings::settings};
use glam::Vec3;

use super::{
    Course, Event, Going, Look, Now, Task, Warp, Wish,
    arc::FlightArc,
    facing::{FaceTarget, FacingSettings},
    points,
    track::Track,
};
use crate::{
    Facing,
    walk::{
        Body, Motion,
        angles::{direction_from_body, elevation, heading},
        smoothing::{part_in_frame, part_way},
        speed::{self, running, walking},
    },
};

settings! {
    /// How something flies along a path.
    pub struct FlySettings {
        /// Which part of the way to its goal it is moved in each of 30 frames per second, once it is there.
        last_pull: f32 = Ini("fFlightTweenGain:Pathfinding", 0.1),
        /// Which part of the way to the speed that it wants it gets in each of 30 frames per second.
        speed_gain: f32 = Ini("fFlightSpeedGain:Pathfinding", 0.03),
        /// From how far away it gets slower for a goal where it stops.
        slow_distance: f32 = Ini("fFlightDistToStopGoalForEaseIn:Pathfinding", 400.0),
        /// How slow it gets there, as part of its slowest usual speed.
        slow_part: f32 = Ini("fFlightStopGoalEaseInScale:Pathfinding", 0.1),
        /// Like `speed_gain`, while it gets slower there.
        slow_gain: f32 = Ini("fFlightStopGoalEaseInGain:Pathfinding", 0.1),
        /// How much it leans to the side while it turns.
        bank: f32 = Ini("fFlightBankScale:Pathfinding", 1.0),
        /// How many seconds before the goal it begins to look where it has to.
        look_early: f32 = Ini("fFlightPathFaceTargetDistScale:Pathfinding", 1.5),
    }
}

/// What something that flies does at the moment. The numbers are those in saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FlyStage {
    /// It has no path.
    #[default]
    Rests = 0,
    /// It flies along one.
    Flies = 1,
    /// It is at the goal, and turns to where the goal wants it to look.
    TurnsAtGoal = 2,
    /// It is at the goal.
    Arrived = 3,
}

/// Something that follows a path through the air.
#[derive(Clone, Debug, Default)]
pub struct Flyer {
    pub(super) stage: FlyStage,
    pub(super) task: Option<Task>,
    pub(super) course: Option<Course>,
    /// What it has to look at.
    pub(super) target: Option<FaceTarget>,
    pub(super) arc: FlightArc,
    /// How far it is on the arc, and how long all arcs before it were.
    pub(super) on_arc: f32,
    pub(super) behind: f32,
    /// About how long the path is.
    pub(super) length: f32,
    /// The first point after the arc, and the one where it began.
    pub(super) next: u32,
    pub(super) arc_start: u32,
}

impl Flyer {
    /// What it does at the moment.
    pub fn stage(&self) -> FlyStage {
        self.stage
    }

    /// Its path, if it has one.
    pub fn course(&self) -> Option<&Course> {
        self.course.as_ref()
    }

    /// What it has to look at, if anything.
    pub fn target(&self) -> Option<&FaceTarget> {
        self.target.as_ref()
    }

    /// Lets it look at something, or only ahead.
    pub fn look_at(&mut self, target: Option<FaceTarget>) {
        self.target = target;
    }

    /// Whether it has got to where it wanted, or never wanted anything.
    pub fn has_arrived(&self) -> bool {
        matches!(self.stage, FlyStage::Rests | FlyStage::Arrived)
    }

    /// Whether it has a path that is not done.
    pub fn is_busy(&self) -> bool {
        self.stage == FlyStage::Flies
    }

    /// Whether it is in the air because of a path.
    pub fn is_flying(&self) -> bool {
        self.stage != FlyStage::Rests
    }

    /// Goes along a path from now on.
    pub fn set_path(&mut self, task: Task, course: Course) {
        (self.behind, self.next, self.on_arc, self.length) = (0.0, 0, 0.0, 0.0);
        for pair in course.path.points.windows(2) {
            self.length += pair[0].position.distance(pair[1].position);
            if pair[1].position == task.goal.position {
                break;
            }
        }
        (self.task, self.course) = (Some(task), Some(course));
        self.stage = FlyStage::Flies;
    }

    /// Forgets the path.
    pub fn clear_path(&mut self) {
        let Self { target, arc_start, next, .. } = *self;
        *self = Self { target, arc_start, next, ..Self::default() };
    }

    /// How far it still is to the goal.
    pub fn goal_distance(&self) -> Option<f32> {
        let left = self.length - (self.behind + self.on_arc);
        self.is_busy().then_some(if left >= 0.0 { left } else { 0.0 })
    }

    /// Where it is in some seconds if it goes on like this, and where the path leads there.
    pub fn after_seconds(&self, seconds: f32, now: &Now<'_>) -> Option<(Vec3, Option<Vec3>)> {
        let points = points(self.course.as_ref());
        if !self.is_busy() || points.is_empty() {
            return None;
        }
        let distance = now.current_speed * seconds + self.on_arc;
        let length = self.arc.length();
        if distance < length {
            return Some((self.arc.position(distance)?, self.arc.way(distance)));
        }
        let track = Track::new(points);
        let spot = track.after_walking(self.next.wrapping_sub(1) as f32, distance - length)?;
        Some((spot.position, track.tangent(spot.mark)))
    }

    /// The last point that is closer to it than the one where the arc began.
    pub fn last_point(&self) -> usize {
        let points = points(self.course.as_ref());
        let start = self.arc_start as usize;
        let (Some(here), Some(first)) = (self.arc.position(self.on_arc), points.get(start)) else { return start };
        let distance = |place: Vec3| (place - here).truncate().length();
        let far = distance(first.position);
        let mut ahead = points.iter().enumerate().take(self.next as usize + 1).skip(start + 1);
        ahead.rfind(|(_, point)| distance(point.position) < far).map_or(start, |(number, _)| number)
    }

    /// The heading that the goal wants, if nothing else has to be looked at.
    fn goal_heading(&self) -> Option<f32> {
        match self.task.as_ref().filter(|_| self.target.is_none())?.goal.facing? {
            Facing::Heading(heading) => Some(heading),
            Facing::Toward(_) => None,
        }
    }

    fn stops_at_goal(&self) -> bool {
        self.task.as_ref().is_some_and(|task| task.end_pace == 0.0)
    }

    fn is_at_goal(&self) -> bool {
        matches!(self.stage, FlyStage::TurnsAtGoal | FlyStage::Arrived)
    }

    /// Whether it is time to look where it has to look at the goal.
    fn looks_early(&self, body: &Body, settings: &FlySettings) -> bool {
        let wants_heading = self.task.as_ref().is_some_and(|task| matches!(task.goal.facing, Some(Facing::Heading(_))));
        if !wants_heading && !(self.stops_at_goal() && self.target.is_some()) {
            return false;
        }
        let speed = self.task.as_ref().map_or(running(&body.speeds), |task| body.at_pace(task.usual.pace));
        self.is_at_goal() || self.goal_distance().is_some_and(|left| left < settings.look_early * speed)
    }

    /// How it is to fly in a frame. `most` is how far it can look down and lean.
    pub fn next(&mut self, now: &Now<'_>, most: Vec3, settings: &FlySettings, facing: &FacingSettings) -> Wish {
        let body = now.body;
        let speed = body.motion.speed;
        let mut way = direction_from_body(body.angles, body.motion.direction, false);
        let mut angles = body.angles;
        let goal_heading = self.goal_heading();
        if let (Some(task), Some(course)) = (self.task, &self.course) {
            if course.path.points.len() == 2 && task.start == task.goal.position {
                self.stage = FlyStage::Arrived;
                return Wish::default();
            }
            if self.is_at_goal() && self.stops_at_goal() {
                way = maths::direction(task.goal.position - body.position);
                if self.stage == FlyStage::TurnsAtGoal && is_same_heading(angles.z, goal_heading.unwrap_or(0.0)) {
                    self.stage = FlyStage::Arrived;
                }
            } else if speed != 0.0 {
                way = self.fly(body, speed * now.seconds, goal_heading, way);
                angles.x = -elevation(way);
                angles.z = heading(way);
            }
        }
        let going = Going { direction: Motion::of(way).direction, pace: speed::pace(&body.speeds, speed) };

        let can_look = speed::can_strafe(&body.speeds) || self.looks_early(body, settings);
        match (&self.target, goal_heading) {
            (Some(target), _) if can_look => angles = target.angles(body, &now.viewer, facing),
            (None, Some(heading)) if can_look => angles = Vec3::new(0.0, 0.0, heading),
            _ => angles.y = -(settings.bank * body.turn.z),
        }
        let within = |angle: f32, most: f32| {
            if angle > most {
                most
            } else if angle < -most {
                -most
            } else {
                angle
            }
        };
        angles = Vec3::new(within(angles.x, most.x), within(angles.y, most.y), angles.z);
        Wish { going: Some(going), look: Some(Look::At(angles)), goal: None, action: None }
    }

    /// Goes on along the arc, and begins the next one at its end. Gives the direction there.
    fn fly(&mut self, body: &Body, distance: f32, goal_heading: Option<f32>, way: Vec3) -> Vec3 {
        let is_last = self.is_at_goal() || self.task.is_some_and(|task| self.arc.ends_at(task.goal.position));
        self.on_arc += distance;
        if self.on_arc >= self.arc.length() || self.next == 0 {
            if is_last && self.next > 0 {
                let turns = goal_heading.is_some_and(|heading| !is_same_heading(body.angles.z, heading));
                self.stage = if turns { FlyStage::TurnsAtGoal } else { FlyStage::Arrived };
            }
            self.on_arc -= distance;
            self.next_arc(body.position);
            self.on_arc += distance;
        }
        maths::direction(self.arc.way(self.on_arc).unwrap_or(way))
    }

    /// Makes an arc through the next points, up to the goal.
    fn next_arc(&mut self, position: Vec3) {
        /// At how many places it is measured.
        const SAMPLES: usize = 256;
        let (Some(task), Some(course)) = (&self.task, &self.course) else { return };
        let points = &course.path.points;
        if self.next as usize >= points.len() {
            return;
        }
        self.arc_start = self.next;
        let mut controls = vec![position];
        self.next = self.next.max(1);
        let mut gets_there = false;
        for point in points.iter().skip(self.next as usize).take(FlightArc::MOST_POINTS - 1) {
            controls.push(point.position);
            self.next += 1;
            if point.position == task.goal.position {
                gets_there = true;
                break;
            }
        }
        if !gets_there
            && let Some(next) = points.get(self.next as usize)
            && let [.., before, last] = controls.as_mut_slice()
        {
            // The last point but one is moved so that the next arc goes on in the same direction. It never gets lower.
            let control = *last - (next.position - *last);
            *before = control.with_z(if control.z > before.z { control.z } else { before.z });
        }
        self.arc = FlightArc::new(controls, SAMPLES);
        self.behind += self.on_arc;
        if self.arc.ends_at(task.goal.position) {
            self.length = self.behind + self.arc.length();
        }
        self.on_arc = 0.0;
    }

    /// How fast it is after a frame.
    pub fn speed(&self, now: &Now<'_>, settings: &FlySettings) -> f32 {
        /// Closer than this, it is at the goal.
        const ARRIVED: f32 = 1.0;
        let body = now.body;
        let Some(task) = &self.task else { return body.motion.speed };
        let stops = self.stops_at_goal();
        if self.is_at_goal() && stops {
            let goal = task.goal.position;
            let mut distance = goal.distance(body.position);
            if distance > ARRIVED {
                let next = part_way(body.position, goal, part_in_frame(settings.last_pull, now.seconds));
                distance = next.distance(body.position);
            }
            return distance / now.seconds;
        }
        let slowest = walking(&body.speeds);
        let mut wanted = if self.looks_early(body, settings) { slowest } else { body.at_pace(task.usual.pace) };
        let mut gain = settings.speed_gain;
        if stops && self.goal_distance().is_some_and(|left| left < settings.slow_distance) {
            (wanted, gain) = (slowest * settings.slow_part, settings.slow_gain);
        }
        part_way(body.motion.speed, wanted, part_in_frame(gain, now.seconds))
    }

    /// Puts something that nobody sees to where it has got to after a longer time. It goes straight from stop to stop.
    pub fn jump_ahead(&mut self, body: &Body, seconds: f32) -> Option<Event> {
        /// Shorter ways have no direction.
        const SHORTEST: f32 = 0.1;
        let task = self.task.as_ref().filter(|_| self.is_busy())?;
        let stops = &self.course.as_ref()?.path.stops;
        let last = stops.len().checked_sub(1)?;
        let mut distance = body.at_pace(task.usual.pace) * seconds;
        if distance <= 0.0 || self.next as usize >= last {
            return None;
        }
        let (mut position, mut angles) = (body.position, body.angles);
        let (mut way, mut length) = (Vec3::ZERO, 0.0);
        while distance > 0.0 {
            let next = stops[self.next as usize + 1].position;
            length = (next - position).length();
            way = maths::direction(next - position);
            if length <= 1e-6 {
                length = 0.0;
            }
            if distance <= length {
                position += way * distance;
                break;
            }
            position = next;
            self.next += 1;
            distance -= length;
            if self.next as usize == last {
                self.stage = FlyStage::Arrived;
                break;
            }
        }
        if length > SHORTEST {
            // The original looks up where it flies down.
            angles = Vec3::new(elevation(way), angles.y, heading(way));
        }
        Some(Event::Warps(Warp { position, place: stops[self.next as usize].place, angles }))
    }
}

/// Whether two headings are the same, up to a degree. The original does not see that those on both sides of north are.
fn is_same_heading(angle: f32, goal: f32) -> bool {
    const TOLERANCE: f32 = TAU / 360.0;
    let around = |angle: f32| match angle {
        angle if angle > TAU => angle % TAU,
        angle if angle < 0.0 => angle % TAU + TAU,
        angle => angle,
    };
    (around(goal) - around(angle)).abs() < TOLERANCE
}
