//! What others ask about somebody who follows a path.

use f4_core::maths::heading;
use glam::Vec3;

use super::{
    Follower, Hold, Now, PathAnimations, Spot, Stage, Surroundings, Task, Way, gait, is_same_space, points, speed,
};
use crate::{
    Destination, PathPoint,
    follow::{
        Course,
        track::{Mark, Nearness, Track},
    },
    walk::{
        Body, Medium, Plan, Step,
        choice::{Path, PathPlace, TurnInPlace},
        speed::SLOWEST,
    },
};

/// Whether somebody stopped when they were told to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// They go on.
    Not,
    /// They are at the goal already, and finish there.
    AtGoal,
    /// They have given up the path.
    OnTheWay,
}

/// The path of a [`Follower`], seen from who walks on it.
#[derive(Clone, Copy, Debug)]
pub struct Walked<'a, A> {
    follower: &'a Follower<A>,
    now: &'a Now<'a>,
    settings: &'a super::FollowSettings,
}

impl<A: Copy> Follower<A> {
    /// What they do at the moment.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// What they are to do, if anything.
    pub fn task(&self) -> Option<&Task> {
        self.task.as_ref()
    }

    /// Their path, if they have one.
    pub fn course(&self) -> Option<&Course> {
        self.course.as_ref()
    }

    /// Where they are on it.
    pub fn spot(&self) -> Spot {
        self.spot
    }

    /// Their path as [`Steering`](crate::walk::steering::Steering) wants to know it.
    pub fn path<'a>(&'a self, now: &'a Now<'a>, settings: &'a super::FollowSettings) -> Walked<'a, A> {
        Walked { follower: self, now, settings }
    }

    /// Whether they have got to where they wanted, or never wanted anything.
    pub fn has_arrived(&self) -> bool {
        match self.stage {
            Stage::Rests | Stage::Arrived => true,
            Stage::Arrives => self.course.as_ref().is_some_and(Course::is_loaded_to_end),
            _ => false,
        }
    }

    /// Whether their last path has ended early.
    pub fn was_interrupted(&self) -> bool {
        self.stage == Stage::Interrupted
    }

    /// Whether they have a path that is not done.
    pub fn is_busy(&self) -> bool {
        self.stage.is_on_path() && self.stage != Stage::Stops
            || matches!(self.stage, Stage::Arrives | Stage::WaitsForPath)
    }

    /// Whether they walk along it now.
    pub fn is_walking(&self) -> bool {
        matches!(self.stage, Stage::Walks | Stage::WalksToEnd | Stage::CutsCorner)
    }

    /// Whether they are so far from their path that they need another one.
    pub fn needs_path(&self, now: &Now<'_>, settings: &super::Settings) -> bool {
        let Some(task) = self.task.as_ref().filter(|_| matches!(self.stage, Stage::Walks | Stage::WalksToEnd)) else {
            return false;
        };
        let farthest = settings.follow.farthest * task.radius;
        let way = now.body.position - self.spot.position;
        let distance = match now.hold {
            Hold::Level => way.truncate().length_squared(),
            Hold::Free => way.length_squared(),
            Hold::Falling => 0.0,
        };
        distance > farthest * farthest
    }

    /// Where they are in some seconds if they go on like this, and where the path leads there. Nothing without a path.
    pub fn after_seconds(&self, seconds: f32, body: &Body) -> Option<(Vec3, Option<Vec3>)> {
        let spot = self.on_path()?.after_walking(self.spot.mark, body.motion.speed * seconds)?;
        Some((spot.position, self.track().tangent(spot.mark)))
    }

    /// The path, if they are somewhere on it.
    fn on_path(&self) -> Option<Track<'_>> {
        self.is_on_path().then(|| self.track())
    }

    /// The place of the path that is closest to somebody.
    pub(super) fn closest(&self, body: &Body) -> Option<Spot> {
        let nearness = match body.medium {
            Medium::Ground => Nearness::Level,
            Medium::Open => Nearness::Straight,
        };
        Some(self.on_path()?.closest(body.position, self.spot.mark, nearness))
    }

    /// The goal of the path and its radius.
    pub fn current_goal(&self) -> Option<(Vec3, f32)> {
        self.goal()
    }

    /// Whether they have to look somewhere at the end.
    pub fn looks_at_goal(&self) -> bool {
        self.has_goal_heading()
    }

    /// Where they will stop, and how far it is there.
    pub fn stop_place(&self) -> Option<(Vec3, f32)> {
        let distance = self.distance_to_stop()?;
        Some((self.track().position(self.stop_mark())?, distance))
    }

    /// How far it is along the path to where they stop.
    pub fn stop_distance(&self) -> Option<f32> {
        self.distance_to_stop()
    }

    /// How far it is to a place on the path.
    pub fn distance_to(&self, mark: Mark) -> Option<f32> {
        Some(gait::length_to(self.on_path()?, self.spot.mark, mark))
    }

    /// How far it is to the goal. Where the path ends before it, the rest counts as the crow flies.
    pub fn goal_distance(&self) -> Option<f32> {
        let track = self.on_path()?;
        let (task, course) = (self.task.as_ref()?, self.course.as_ref()?);
        let end = if self.has_action_before_end() || task.is_soft { track.end() } else { self.next };
        let distance = gait::length_to(track, self.spot.mark, end);
        if course.ends_early() || course.is_elsewhere || task.is_open {
            return Some(distance);
        }
        let way = course.path.points.last()?.position - task.goal.position;
        let is_level = way.z.abs() < task.goal.height_difference;
        Some(distance + if is_level { way.truncate().length() } else { gait::length(way) })
    }

    /// The next point where there is something to do, and its number.
    pub fn next_action(&self) -> Option<(usize, &PathPoint)> {
        self.on_path()?;
        let number = self.next_action? as usize;
        let point = points(self.course.as_ref()).get(number)?;
        point.action.is_some().then_some((number, point))
    }

    /// The points that are still ahead, each with its number and how far it is along the path.
    pub fn ahead(&self) -> impl Iterator<Item = (usize, &PathPoint, f32)> {
        let track = self.track();
        let points = if self.is_on_path() { points(self.course.as_ref()) } else { &[] };
        let first = self.spot.mark.ceil() as usize;
        let ahead = points.iter().enumerate().skip(first);
        ahead.scan((self.spot.mark, 0.0), move |(mark, distance), (number, point)| {
            *distance += track.length_between(*mark, number as f32);
            *mark = number as f32;
            Some((number, point, *distance))
        })
    }

    /// How many points are left behind the one before them.
    pub fn points_left(&self) -> Option<usize> {
        let count = self.course.as_ref()?.path.points.len();
        count.checked_sub(self.spot.mark as usize + 1)
    }

    /// The point behind them and the next one. Who is at a point has it behind them.
    pub fn points_around(&self) -> Option<[Option<&PathPoint>; 2]> {
        /// How close to a point they are at it.
        const SAME: Mark = 0.0001;
        self.on_path()?;
        let mark = self.spot.mark + SAME;
        let points = points(self.course.as_ref());
        Some([mark.floor(), mark.ceil()].map(|number| points.get(number as usize)))
    }

    /// Goes on from another place of the path, and forgets what there was to do before it.
    pub fn go_on_from(&mut self, mark: Mark) {
        let count = points(self.course.as_ref()).len();
        if count == 0 {
            return;
        }
        self.next_action = Some(mark as u32);
        self.find_next_action();
        let pace = self.task.map_or(0.0, |task| task.usual.pace);
        let goes_on = self.has_action_before_end();
        self.next_speed = super::Speed::Pace(if goes_on { pace } else { self.end_pace() });
    }

    /// Ends the path. Who is not at the goal yet only does so if it has to be `now_or_never`.
    pub fn stop_walking<P>(
        &mut self,
        now: &Now<'_>,
        surroundings: &mut Surroundings<'_, P>,
        now_or_never: bool,
    ) -> Stopped
    where
        P: PathAnimations<Animation = A>,
    {
        let Some(task) = self.task.filter(|_| self.is_on_path()) else { return Stopped::Not };
        let at = now.body.position;
        let (goal, radius) = self.goal().unwrap_or((at, 0.0));
        let way = goal - at;
        if way.truncate().length() < radius && way.z.abs() < task.goal.height_difference {
            if self.stage != Stage::PlaysEnd {
                let turns = self.turns_at_goal(now) && !self.course.as_ref().is_some_and(Course::is_incomplete);
                if turns {
                    self.turn_at_goal(surroundings);
                } else {
                    self.arrive();
                }
                self.chosen = None;
            }
            return Stopped::AtGoal;
        }
        if !now_or_never {
            return Stopped::Not;
        }
        (self.task, self.course, self.spot.mark) = (None, None, 0.0);
        self.halt(Stage::Interrupted);
        self.forget_animation(surroundings.animations.as_deref_mut());
        Stopped::OnTheWay
    }

    /// Makes somebody slow enough for the curves ahead.
    ///
    /// `goal` is how far away the next place is where they have to be slow.
    pub fn slow_for_curves(&self, step: &mut Step, plan: &Plan, now: &Now<'_>, goal: f32) {
        if step.motion.speed < SLOWEST {
            return;
        }
        let limits = plan.limits;
        let turn = [now.body.turn.z, limits.turn_acceleration, limits.turn.z];
        let fastest = self.fastest_through_curves(step.motion.speed, turn, limits.deceleration, goal, now);
        if let Some(fastest) = fastest
            && fastest < step.motion.speed
        {
            step.motion.speed = if fastest > SLOWEST { fastest } else { SLOWEST };
        }
    }

    /// The fastest that somebody can go who wants to be as fast as `wanted`, so that they can turn with the path until
    /// they could stop. `turn` is how fast they turn, how quickly that changes, and the fastest they can.
    pub fn fastest_through_curves(
        &self,
        wanted: f32,
        [mut turn, acceleration, fastest]: [f32; 3],
        deceleration: f32,
        goal: f32,
        now: &Now<'_>,
    ) -> Option<f32> {
        /// The least distance between the places where they look how the path turns, and how many there are.
        const NEAREST: f32 = 10.0;
        const MOST: u32 = 5;
        let track = self.on_path()?;
        let speed = now.body.motion.speed;
        if speed < SLOWEST && wanted < SLOWEST || fastest <= 0.0 || deceleration <= 0.0 {
            return None;
        }
        let stop = speed::Change::to_stop(speed, deceleration).map_or(0.0, |stop| stop.distance);
        let nearest = if now.path_radius > NEAREST { now.path_radius } else { NEAREST };
        let distance = if stop > nearest { stop } else { nearest };
        let distance = if distance > goal { goal } else { distance };
        let places = ((distance / nearest) as u32).min(MOST);
        let step = distance / places as f32;
        let turned = step / speed * acceleration;
        let (mut mark, mut slowest) = (self.spot.mark, f32::MAX);
        for _ in 0..places {
            let next = track.at_distance(mark, step, Way::Ahead, 1.0)?;
            let here = heading(track.tangent(mark)?)?;
            let there = track.fastest_to(next.mark, here, step, [turn, acceleration, fastest]);
            slowest = there.filter(|there| *there < slowest).unwrap_or(slowest);
            mark = next.mark;
            turn = if turn >= 0.0 {
                let less = turn - turned;
                if less > 0.0 { less } else { 0.0 }
            } else {
                let less = turn + turned;
                if less < 0.0 { less } else { 0.0 }
            };
        }
        Some(slowest)
    }
}

/// Whether a new path may begin in any direction.
///
/// Who could not get to the goal as fast as they want to go by turning on the way would walk in a circle around it. So
/// they turn first.
pub fn may_start_anywhere(task: &Task, body: &Body, place: Option<f4_forms::navmesh::Place>) -> bool {
    let Destination { position, place: goal, .. } = task.goal;
    let Some(place) = place.filter(|_| !task.is_open) else { return false };
    let speed = speed::at_pace(&body.speeds, task.usual.pace);
    is_same_space(place, goal)
        && !speed::can_reach_by_turning(body.position, body.angles.z, speed, position, &body.speeds)
}

impl<A: Copy> Path for Walked<'_, A> {
    fn direction(&self) -> Option<Vec3> {
        let (track, spot) = (self.follower.on_path()?, self.follower.spot);
        gait::direction(track, spot, spot.position - self.now.body.position, self.follower.task.as_ref()?.radius)
    }

    fn after(&self, distance: f32) -> Option<PathPlace> {
        let track = self.follower.on_path()?;
        let spot = track.at_distance(self.follower.spot.mark, distance, Way::Ahead, 1.0)?;
        Some(PathPlace { position: spot.position, direction: track.tangent(spot.mark)? })
    }

    fn closest(&self, position: Vec3) -> Option<(PathPlace, f32)> {
        let body = Body { position, ..*self.now.body };
        let spot = self.follower.closest(&body)?;
        let track = self.follower.track();
        let to_path = gait::level_on_ground(spot.position - position, &body);
        let direction = gait::direction(track, spot, to_path, self.follower.task.as_ref()?.radius)?;
        let distance = gait::length_to(track, self.follower.spot.mark, spot.mark);
        Some((PathPlace { position: spot.position, direction }, distance))
    }

    fn turn_in_place(&self) -> Option<TurnInPlace> {
        if !self.follower.is_on_path() {
            let waits = self.now.target.is_some() && self.now.body.motion.speed < SLOWEST;
            return waits.then_some(TurnInPlace::WithoutPath);
        }
        match self.follower.stage {
            Stage::TurnsToPath => Some(TurnInPlace::BeforePath),
            Stage::TurnsOnPath | Stage::TurnsNearEnd => Some(TurnInPlace::OnPath),
            Stage::TurnsAtGoal => Some(TurnInPlace::AfterPath),
            _ => None,
        }
    }

    fn direction_after(&self, distance: f32) -> Option<Vec3> {
        let (track, body) = (self.follower.on_path()?, self.now.body);
        let from = self.follower.closest(body)?;
        let spot = track.at_distance(from.mark, distance, Way::Ahead, 1.0)?;
        let room = [self.follower.task.as_ref()?.radius, self.now.path_radius];
        let heading = gait::heading(track, spot, body, room, false, self.settings);
        Some(heading.map_or(Vec3::ZERO, |heading| heading.direction))
    }
}
