//! Following a path on foot.
//!
//! A [`Follower`] first turns to the path, or plays an animation that leads onto it. Then it walks: a fifth of the way to
//! the next point where there is something to do, and there decides how to go on. So it knows early enough whether an
//! animation can end its way. At the goal, it stops and turns to where the goal wants it to look.

mod ends;
mod queries;

use std::ops::ControlFlow;

use glam::Vec3;

pub use self::queries::{Stopped, Walked, may_start_anywhere};

use super::{
    Around, Course, Event, FollowSettings, Going, Hold, Look, Now, PathAnimations, Settings, Surroundings, Task, Wish,
    door_at,
    facing::FaceTarget,
    gait::{self, length, length_to, level_on_ground, square},
    points,
    shortcut::Shortcut,
    track::{Mark, Nearness, Spot, Track, Way, distance_from_post_squared},
};
use crate::{
    Action,
    map::is_same_space,
    walk::{
        Ahead, Body, Medium, Motion,
        angles::wrapped,
        choice::Candidate,
        correction::Correction,
        speed::{self, SLOWEST},
    },
};

/// What somebody on a path does at the moment. The numbers are those in saves. The original knows one more, 5, which
/// nobody ever gets to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stage {
    /// They have no path.
    #[default]
    Rests = 0,
    /// They have a path, and decide how to begin.
    Begins = 1,
    /// An animation leads them onto it.
    PlaysStart = 2,
    /// They turn to it at a place.
    TurnsToPath = 3,
    /// They walk.
    Walks = 4,
    /// An animation leads them to its end.
    PlaysEnd = 6,
    /// They turn to where the goal wants them to look.
    TurnsAtGoal = 7,
    /// They come to a halt.
    Stops = 8,
    /// Something has ended their way before the goal.
    Interrupted = 9,
    /// They are at the end of the part that is loaded.
    Arrives = 10,
    /// They wait for the next part, or their path has no points yet.
    WaitsForPath = 11,
    /// They are at the goal.
    Arrived = 12,
    /// They walk to the next place where there is something to do, or to the goal.
    WalksToEnd = 13,
    /// They wait until an animation is possible.
    WaitsForAnimation = 14,
    /// They go directly to a later point.
    CutsCorner = 15,
    /// They turn at a place, and then walk on.
    TurnsOnPath = 16,
    /// They turn at a place, and then walk on to the end.
    TurnsNearEnd = 17,
}

impl Stage {
    /// Whether they are somewhere on a path.
    fn is_on_path(self) -> bool {
        match self {
            Self::Begins
            | Self::PlaysStart
            | Self::TurnsToPath
            | Self::Walks
            | Self::PlaysEnd
            | Self::TurnsAtGoal
            | Self::Stops
            | Self::WalksToEnd
            | Self::CutsCorner
            | Self::TurnsOnPath
            | Self::TurnsNearEnd => true,
            Self::Rests
            | Self::Interrupted
            | Self::Arrives
            | Self::WaitsForPath
            | Self::Arrived
            | Self::WaitsForAnimation => false,
        }
    }
}

/// How fast to be somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Speed {
    /// As a pace, where 1 is walking and 2 is running.
    Pace(f32),
    /// In game units per second.
    Units(f32),
}

impl Speed {
    fn of(self, body: &Body) -> f32 {
        match self {
            Self::Pace(pace) => body.at_pace(pace),
            Self::Units(speed) => speed,
        }
    }

    pub(super) fn number(self) -> f32 {
        match self {
            Self::Pace(number) | Self::Units(number) => number,
        }
    }
}

/// An animation that was chosen for the start or the end of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Chosen<A> {
    pub(super) candidate: Candidate<A>,
    pub(super) correction: Option<Correction>,
    /// The heading at its start, for who looks at something else than the path.
    pub(super) heading: f32,
    /// Whether it ends in the direction that the goal wants.
    pub(super) uses_goal_heading: bool,
    /// Whether they look at something else than the path meanwhile.
    pub(super) is_facing: bool,
}

/// How far an animation is that leads somebody onto a path, or to its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Playing {
    /// None was wanted yet.
    #[default]
    Never,
    /// It plays, or is going to.
    Plays,
    /// It is over, or there was none.
    Over,
    /// It has ended, but another one can be about to begin.
    Ended,
    /// It is being asked for.
    Starting,
    /// It has ended while it was asked for, as it cannot play.
    EndedAtOnce,
}

/// What ends a walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Until {
    /// A place on the path.
    Mark,
    /// The goal.
    Goal,
    /// That they stand still.
    Still,
}

/// A walk to a place on the path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Walk {
    pub(super) until: Option<Until>,
    /// The next place where there is something to do, and how fast to be there.
    pub(super) next: Mark,
    pub(super) next_speed: Speed,
    /// Where that is, if it is the goal.
    pub(super) goal: Vec3,
    pub(super) is_goal: bool,
    /// Whether they go back to the path.
    pub(super) leads_back: bool,
    /// Whether the animation that was chosen begins there.
    pub(super) has_animation: bool,
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            until: None,
            next: 0.0,
            next_speed: Speed::Units(0.0),
            goal: Vec3::ZERO,
            is_goal: false,
            leads_back: false,
            has_animation: false,
        }
    }
}

/// Going on in the last direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Glide {
    pub(super) angles: Vec3,
    pub(super) pace: f32,
    pub(super) until_still: bool,
}

/// Somebody who follows a path on foot. `A` tells one animation from another.
#[derive(Clone, Debug)]
pub struct Follower<A> {
    pub(super) stage: Stage,
    pub(super) task: Option<Task>,
    pub(super) course: Option<Course>,
    /// Where they are on the path.
    pub(super) spot: Spot,
    /// The place where they stop: the edge of the goal's radius.
    pub(super) edge: Mark,
    /// The next place where there is something to do, and how fast to be there.
    pub(super) next: Mark,
    pub(super) next_speed: Speed,
    /// The next point with an action.
    pub(super) next_action: Option<u32>,
    /// In which direction they went last.
    pub(super) last_direction: Vec3,
    /// How far they are to be moved beside their walk.
    pub(super) drift: Vec3,
    pub(super) chosen: Option<Chosen<A>>,
    /// The animation that plays, or is to play.
    pub(super) playing: Playing,
    pub(super) animation: Option<A>,
    pub(super) walk: Walk,
    pub(super) turn: Option<FaceTarget>,
    pub(super) glide: Glide,
    pub(super) shortcut: Shortcut,
    /// The places that end a walk.
    pub(super) walk_end: Mark,
    pub(super) goal_end: Mark,
    /// Whether the first animation has to wait for something else.
    pub(super) is_held: bool,
    /// For how many frames the path had no points.
    frames_without_points: u32,
}

impl<A> Default for Follower<A> {
    fn default() -> Self {
        Self {
            stage: Stage::Rests,
            task: None,
            course: None,
            // Nowhere yet. Saves have that.
            spot: Spot { mark: f32::MAX, position: Vec3::MAX },
            edge: 0.0,
            next: f32::MAX,
            next_speed: Speed::Units(0.0),
            next_action: None,
            last_direction: Vec3::ZERO,
            drift: Vec3::ZERO,
            chosen: None,
            playing: Playing::Never,
            animation: None,
            walk: Walk::default(),
            turn: None,
            glide: Glide::default(),
            shortcut: Shortcut::default(),
            walk_end: 0.0,
            goal_end: 0.0,
            is_held: false,
            frames_without_points: 0,
        }
    }
}

/// Whether what somebody does goes on after this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    Continues,
    Finished,
}

/// What was known at the start of a frame.
#[derive(Clone, Copy, Debug)]
struct Frame {
    mark: Mark,
    /// How far it is along the path to where they stop.
    until_stop: f32,
}

/// What a frame is made of: who walks, what surrounds them, and what comes out of it.
struct Scene<'a, 'b, A> {
    now: &'a Now<'a>,
    surroundings: &'a mut Surroundings<'b, A>,
    frame: Frame,
    wish: &'a mut Wish,
    events: &'a mut Vec<Event>,
}

/// What somebody on a path does in a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Steps {
    /// How they are to move.
    pub wish: Wish,
    /// How far they are to be moved beside that in this frame, to get back to the path.
    pub drift: Vec3,
    /// What happens.
    pub events: Vec<Event>,
}

impl<A: Copy> Follower<A> {
    fn track(&self) -> Track<'_> {
        Track::new(points(self.course.as_ref()))
    }

    /// Whether they are somewhere on a path with points.
    fn is_on_path(&self) -> bool {
        self.stage.is_on_path() && !points(self.course.as_ref()).is_empty()
    }

    /// Goes along a path from now on.
    pub fn set_path<P>(&mut self, task: Task, course: Course, now: &Now<'_>, surroundings: &mut Surroundings<'_, P>)
    where
        P: PathAnimations<Animation = A>,
    {
        if matches!(self.stage, Stage::PlaysStart | Stage::PlaysEnd)
            && let Some(animations) = &mut surroundings.animations
        {
            /// For how many seconds an animation blends into the usual ones if the path changes.
            const BLEND: f32 = 0.0;
            animations.stop(BLEND);
        }
        let position = now.body.position;
        (self.task, self.course, self.chosen) = (Some(task), Some(course), None);
        self.spot = self.track().closest(position, 0.0, Nearness::Straight);
        if points(self.course.as_ref()).is_empty() {
            self.stage = Stage::WaitsForPath;
            return;
        }
        self.stage = Stage::Begins;
        self.remember_direction(now.body);
        self.edge = self.edge_of_goal();
        let first = self.spot.mark as u32;
        self.next_action = Some(first);
        // What there is to do right here has been done already, such as going through the door of the path before.
        for (number, point) in points(self.course.as_ref()).iter().enumerate().take(first as usize + 1).rev() {
            let beside = (point.position - position).abs();
            if point.action.is_some() && beside.x < task.radius && beside.y < task.radius {
                self.next_action = (number as u32).checked_sub(1);
            }
        }
        self.find_next_action();
        let goes_on = self.has_action_before_end();
        self.next_speed = Speed::Pace(if goes_on { task.usual.pace } else { self.end_pace() });
    }

    /// Forgets the path. Who was on it has not arrived.
    pub fn clear_path<P: PathAnimations<Animation = A>>(&mut self, animations: Option<&mut P>) {
        (self.task, self.course, self.spot.mark) = (None, None, 0.0);
        self.stage = match self.stage {
            Stage::Rests | Stage::Arrived => Stage::Rests,
            Stage::PlaysStart | Stage::PlaysEnd | Stage::WalksToEnd | Stage::WaitsForAnimation => {
                self.forget_animation(animations);
                Stage::Interrupted
            }
            _ => Stage::Interrupted,
        };
    }

    fn forget_animation<P: PathAnimations<Animation = A>>(&mut self, animations: Option<&mut P>) {
        if let Some(animations) = animations {
            animations.forget();
        }
        self.chosen = None;
    }

    /// Somebody who walks goes on in the direction of their movement, and others in that of their body.
    fn remember_direction(&mut self, body: &Body) {
        let beside = if body.motion.speed >= SLOWEST { body.motion.direction.z } else { 0.0 };
        self.last_direction.z = wrapped(beside + body.angles.z);
    }

    /// The animation that they asked for is over, or cannot play.
    pub fn animation_ended(&mut self) {
        self.playing = if self.playing == Playing::Starting { Playing::EndedAtOnce } else { Playing::Ended };
        self.animation = None;
    }

    /// Goes on after something else has moved them for a while.
    pub fn resume<P>(&mut self, now: &Now<'_>, surroundings: &Surroundings<'_, P>) {
        self.remember_direction(now.body);
        match self.stage {
            Stage::TurnsToPath => {
                if let Some(found) = self.closest(now.body) {
                    self.spot = found;
                }
                self.walk_in(self.spot.mark, now, surroundings.around);
            }
            Stage::Stops | Stage::Interrupted | Stage::Arrives | Stage::WaitsForPath | Stage::Arrived => {
                self.glide.angles = self.last_direction;
            }
            Stage::TurnsOnPath | Stage::TurnsNearEnd => self.walk_after_turn(),
            _ => {}
        }
    }

    /// Takes part in moving somebody from now on. `is_held` says whether the first animation has to wait.
    pub fn enter<P: PathAnimations<Animation = A>>(&mut self, is_held: bool, animations: Option<&mut P>) {
        self.is_held = is_held;
        if matches!(self.stage, Stage::PlaysStart | Stage::PlaysEnd) {
            self.forget_animation(animations);
        }
    }

    /// What somebody does in a frame.
    pub fn next<P>(&mut self, now: &Now<'_>, surroundings: &mut Surroundings<'_, P>) -> Steps
    where
        P: PathAnimations<Animation = A>,
    {
        let mut steps = Steps::default();
        self.drift = Vec3::ZERO;
        if self.task.is_none() || self.course.is_none() {
            return steps;
        }
        if points(self.course.as_ref()).is_empty() {
            self.frames_without_points += 1;
            if self.frames_without_points > surroundings.settings.follow.patience {
                self.frames_without_points = 0;
                self.clear_path(surroundings.animations.as_deref_mut());
            }
            return steps;
        }
        let nearness = match now.body.medium {
            Medium::Ground => Nearness::Level,
            Medium::Open => Nearness::Straight,
        };
        self.spot = self.track().closest(now.body.position, self.spot.mark, nearness);
        let until_stop = self.stop_distance().unwrap_or(f32::MAX);
        let frame = Frame { mark: self.spot.mark, until_stop };
        let mut scene = Scene { now, surroundings, frame, wish: &mut steps.wish, events: &mut steps.events };
        self.turn_back(&mut scene);
        while self.advance(&mut scene).is_continue() {}
        if let Some(going) = steps.wish.going {
            self.last_direction = going.direction;
        }
        self.frames_without_points = 0;
        steps.drift = self.drift;
        steps
    }

    /// Stops somebody who walks in a wrong direction, so that they turn first.
    fn turn_back<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        let Some(task) = self.task else { return };
        let settings = scene.surroundings.settings;
        if settings.follow.turns_back
            && matches!(self.stage, Stage::Walks | Stage::WalksToEnd)
            && self.has_to_turn(scene, true)
            && scene.frame.until_stop >= settings.follow.short_path * task.radius
        {
            let direction = self.heading(scene.now, scene.frame, &settings.follow, false).map(|(way, _)| way);
            self.turn = Some(turn_to(direction, scene.now.body, &settings.follow));
            self.stage = if self.stage == Stage::Walks { Stage::TurnsOnPath } else { Stage::TurnsNearEnd };
        }
    }

    /// Does what the stage says, and goes on to the next one if that is done. Breaks if the frame is over.
    fn advance<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) -> ControlFlow<()> {
        if self.task.is_none() {
            // They have just given up.
            return ControlFlow::Break(());
        }
        let progress = match self.stage {
            Stage::PlaysStart | Stage::PlaysEnd => self.play(scene),
            Stage::TurnsToPath | Stage::TurnsAtGoal | Stage::TurnsOnPath | Stage::TurnsNearEnd => self.turn(scene),
            Stage::Walks | Stage::WalksToEnd => self.walk(scene),
            Stage::Stops | Stage::Interrupted | Stage::Arrives | Stage::WaitsForPath => self.glide(scene),
            Stage::CutsCorner => self.cut_corner(scene),
            Stage::Rests | Stage::Begins | Stage::Arrived | Stage::WaitsForAnimation => Progress::Finished,
        };
        if progress == Progress::Continues {
            if matches!(self.stage, Stage::Walks | Stage::WalksToEnd) && self.sees_shortcut(scene) {
                self.stage = Stage::CutsCorner;
            }
            return ControlFlow::Break(());
        }
        match self.stage {
            Stage::Begins => self.begin(scene),
            Stage::WaitsForAnimation if self.is_held => return ControlFlow::Break(()),
            Stage::WaitsForAnimation => self.play_start(scene),
            Stage::PlaysStart => {
                self.forget_animation(scene.surroundings.animations.as_deref_mut());
                match &mut self.task {
                    Some(task) if task.manner.needs_start => {
                        task.manner.needs_start = false;
                        self.stage = Stage::Begins;
                    }
                    _ => self.walk_in(scene.frame.mark, scene.now, scene.surroundings.around),
                }
            }
            Stage::TurnsToPath => self.walk_in(scene.frame.mark, scene.now, scene.surroundings.around),
            Stage::Walks => self.decide_end(scene),
            Stage::TurnsOnPath | Stage::TurnsNearEnd => self.walk_after_turn(),
            Stage::PlaysEnd | Stage::WalksToEnd | Stage::CutsCorner => {
                if self.stage == Stage::PlaysEnd {
                    self.forget_animation(scene.surroundings.animations.as_deref_mut());
                }
                self.end_walk(scene);
            }
            Stage::TurnsAtGoal => self.halt(Stage::Stops),
            Stage::Stops => self.arrive(),
            Stage::Arrives => self.end_part(scene),
            Stage::Rests | Stage::Interrupted | Stage::WaitsForPath | Stage::Arrived => {
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    }

    /// Decides how to begin a path.
    fn begin<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        let Some(task) = self.task else { return };
        let body = scene.now.body;
        self.goal_end = self.edge;
        if self.is_at_goal(scene) {
            if self.turns_at_goal(scene.now) {
                self.turn_at_goal(scene.surroundings);
            } else {
                self.arrive();
            }
            return;
        }
        let short = scene.surroundings.settings.follow.short_path * task.radius;
        if speed::can_strafe(&body.speeds) && self.stop_distance().is_some_and(|distance| distance < short) {
            self.walk_to_end(scene);
            return;
        }
        let turns = body.motion.speed < SLOWEST && self.has_to_turn(scene, false);
        if !turns && !task.manner.needs_start {
            self.walk_in(scene.frame.mark, scene.now, scene.surroundings.around);
            return;
        }
        if self.choose_start(scene) {
            if self.is_held { self.stage = Stage::WaitsForAnimation } else { self.play_start(scene) }
        } else if task.manner.needs_start {
            (self.task, self.course, self.spot.mark) = (None, None, 0.0);
            self.forget_animation(scene.surroundings.animations.as_deref_mut());
            self.stage = Stage::Interrupted;
        } else if turns {
            self.turn_to_path(scene);
        } else {
            self.walk_in(scene.frame.mark, scene.now, scene.surroundings.around);
        }
    }

    /// Ends somewhere on the path: at an action, or at the goal.
    fn end_walk<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        if self.has_action_before_end() {
            if let Some(number) = self.next_action {
                self.act(scene, number as usize);
            }
            self.find_next_action();
            self.walk_in(scene.frame.mark, scene.now, scene.surroundings.around);
        } else if self.can_end_with_animation(scene) {
            self.play_end(scene);
        } else if self.turns_at_goal(scene.now) {
            self.turn_at_goal(scene.surroundings);
        } else if self.end_pace() > 0.0 {
            self.arrive();
        } else {
            self.halt(Stage::Stops);
        }
    }

    /// Does what is to do at the last point, and ends the path, or waits for its next part.
    fn end_part<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        let last = points(self.course.as_ref()).len().saturating_sub(1);
        self.act(scene, last);
        let Some(course) = &self.course else { return };
        if course.is_incomplete() {
            self.halt(Stage::Interrupted);
        } else if course.is_loaded_to_end() {
            self.stage = Stage::Arrived;
        } else {
            self.halt(Stage::WaitsForPath);
        }
    }

    fn arrive(&mut self) {
        let pace = self.task.map_or(0.0, |task| task.end_pace);
        self.glide = Glide { angles: self.last_direction, pace, until_still: true };
        self.stage = Stage::Arrives;
    }

    /// Comes to a halt, and is at another stage meanwhile.
    fn halt(&mut self, stage: Stage) {
        self.glide = Glide { angles: self.last_direction, pace: 0.0, until_still: true };
        self.stage = stage;
    }

    /// Goes on in the last direction until they stand still.
    fn glide<P>(&mut self, scene: &mut Scene<'_, '_, P>) -> Progress {
        scene.wish.going = Some(Going { direction: self.glide.angles, pace: self.glide.pace });
        scene.wish.look = Some(Look::Ahead);
        let is_still = scene.now.body.motion.speed < SLOWEST;
        if self.glide.until_still && is_still { Progress::Finished } else { Progress::Continues }
    }

    /// Waits for the animation that moves them.
    fn play<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) -> Progress {
        match self.playing {
            Playing::Never | Playing::Plays | Playing::Starting => Progress::Continues,
            Playing::EndedAtOnce => {
                self.playing = Playing::Ended;
                Progress::Continues
            }
            Playing::Ended if scene.surroundings.animations.as_ref().is_some_and(|all| all.is_waiting()) => {
                Progress::Continues
            }
            Playing::Ended | Playing::Over => {
                self.playing = Playing::Over;
                Progress::Finished
            }
        }
    }

    /// Plays the animation that was chosen.
    fn begin_animation<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        let (Some(animations), Some(chosen)) = (&mut scene.surroundings.animations, &self.chosen) else {
            (self.animation, self.playing) = (None, Playing::Over);
            return;
        };
        self.animation = Some(chosen.candidate.animation);
        animations.forget();
        self.playing = Playing::Starting;
        if animations.begin(chosen.candidate.animation, chosen.correction.as_ref()) {
            self.playing = Playing::Plays;
        } else {
            self.animation_ended();
        }
    }

    fn play_start<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        self.begin_animation(scene);
        self.stage = Stage::PlaysStart;
    }

    /// Turns at a place until they look where they have to.
    fn turn<P>(&mut self, scene: &mut Scene<'_, '_, P>) -> Progress {
        let (Some(task), Some(target)) = (&self.task, &self.turn) else { return Progress::Finished };
        let Now { body, viewer, .. } = scene.now;
        let settings = &scene.surroundings.settings.facing;
        if body.must_face || target.is_met(body, viewer, settings) {
            return Progress::Finished;
        }
        let is_moving = body.motion.speed >= SLOWEST;
        let angles = if is_moving { body.angles } else { target.angles(body, viewer, settings) };
        scene.wish.look = Some(Look::At(angles));
        scene.wish.going = Some(Going { direction: angles, pace: 0.0 });
        scene.wish.goal =
            Some(Ahead { distance: scene.frame.until_stop, speed: body.at_pace(task.end_pace), is_soft: task.is_soft });
        Progress::Continues
    }

    /// Looks for a place to leave the path.
    fn sees_shortcut<P>(&mut self, scene: &mut Scene<'_, '_, P>) -> bool {
        let (Some(task), Some(course)) = (&self.task, &self.course) else { return false };
        let Now { body, time, .. } = *scene.now;
        self.shortcut.look(task, course, [scene.frame.mark, time], body.position, scene.surroundings.around)
    }

    /// Goes directly to a later point.
    fn cut_corner<P>(&mut self, scene: &mut Scene<'_, '_, P>) -> Progress {
        /// How close they have to get.
        const ARRIVED: f32 = 64.0;
        let is_free = self.sees_shortcut(scene);
        let Some(task) = self.task else { return Progress::Finished };
        scene.wish.look = Some(Look::Ahead);
        let Some(way) = self.shortcut.way(points(self.course.as_ref()), scene.now.body.position) else {
            // They are behind the last point that they could go to.
            return Progress::Finished;
        };
        let distance = way.length();
        if distance <= 0.0 {
            return Progress::Continues;
        }
        let direction = Motion::of(way * (1.0 / distance)).direction;
        if !is_free {
            scene.wish.goal = None;
            scene.wish.going = Some(Going { direction, pace: 0.0 });
            return Progress::Finished;
        }
        scene.wish.goal = Some(Ahead { distance, speed: 0.0, is_soft: task.is_soft });
        scene.wish.going = Some(Going { direction, pace: task.usual.pace });
        if distance <= ARRIVED {
            self.shortcut.is_free = false;
            return Progress::Finished;
        }
        Progress::Continues
    }

    /// Where they have to go, and whether that leads back to the path.
    fn heading(
        &self,
        now: &Now<'_>,
        frame: Frame,
        settings: &FollowSettings,
        leads_back: bool,
    ) -> Option<(Vec3, bool)> {
        let radius = self.task.as_ref()?.radius;
        let spot = Spot { mark: frame.mark, ..self.spot };
        let heading = gait::heading(self.track(), spot, now.body, [radius, now.path_radius], leads_back, settings)?;
        Some((heading.direction, heading.leads_back))
    }

    /// Walks along the path.
    fn walk<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) -> Progress {
        let Some(task) = self.task else { return Progress::Finished };
        let is_over = match self.walk.until {
            Some(Until::Mark) => self.is_at(self.walk_end, scene),
            Some(Until::Goal) => self.is_at_goal(scene),
            Some(Until::Still) => scene.now.body.motion.speed < SLOWEST,
            None => false,
        };
        if is_over {
            return Progress::Finished;
        }
        let settings = scene.surroundings.settings;
        let heading = self.heading(scene.now, scene.frame, &settings.follow, self.walk.leads_back);
        self.walk.leads_back = heading.is_some_and(|(_, leads_back)| leads_back);
        let Some((way, _)) = heading else { return Progress::Finished };

        let body = scene.now.body;
        let pace = task.usual.pace;
        let direction = Motion::of(way).direction;
        scene.wish.going = Some(Going { direction, pace });
        scene.wish.look = Some(match body.medium {
            Medium::Ground => Look::Ahead,
            Medium::Open => Look::At(Vec3::new(0.0, 0.0, direction.z)),
        });
        let distance = if self.walk.is_goal {
            let way = self.walk.goal - self.spot.position;
            length(if body.medium == Medium::Open { way } else { way.with_z(0.0) })
        } else {
            scene.frame.until_stop
        };
        scene.wish.goal = Some(Ahead { distance, speed: body.at_pace(task.end_pace), is_soft: task.is_soft });
        let animation = self.chosen.filter(|_| self.walk.has_animation);
        scene.wish.action = (!self.walk.is_goal || animation.is_some()).then(|| {
            let next = if self.walk.next == f32::MAX { self.track().end() } else { self.walk.next };
            let distance = length_to(self.track(), scene.frame.mark, next);
            Ahead { distance, speed: self.walk.next_speed.of(body), is_soft: false }
        });
        self.drift_to_path(way, scene);
        if let (Some(animation), Some(animations)) = (animation, &mut scene.surroundings.animations) {
            let speed = body.at_pace(pace);
            let distance = scene.wish.action.map_or(0.0, |action| action.distance);
            let wanted = animations.speed_for_steps(speed, distance, &animation.candidate.steps);
            self.drift += way * wanted.map_or(0.0, |wanted| (wanted - speed) * scene.now.seconds);
        }
        Progress::Continues
    }

    /// Moves somebody who goes in the right direction beside the path onto it, a bit in each frame.
    fn drift_to_path<P>(&mut self, way: Vec3, scene: &Scene<'_, '_, P>) {
        /// They go in the right direction up to 15 degrees.
        const TOLERANCE: f32 = std::f32::consts::PI / 12.0;
        /// How far beside the path they can be: a tenth of a unit at 30 frames per second.
        const FRAME: f32 = 1.0 / 30.0;
        const BESIDE: f32 = 0.1;
        /// How fast they are moved, as part of how fast they move now.
        const SHARE: f32 = 0.033;
        let Now { body, seconds, .. } = *scene.now;
        let beside = if body.motion.speed >= SLOWEST { body.motion.direction.z } else { 0.0 };
        let now = body.angles.z + beside;
        let off = f4_core::maths::heading(way).map_or(std::f32::consts::PI, |heading| wrapped(heading - now));
        if self.walk.leads_back || off.abs() >= TOLERANCE || !scene.surroundings.settings.follow.drifts_back {
            return;
        }
        let to_path = (self.spot.position - body.position).with_z(0.0);
        let distance = length(to_path);
        if distance > FRAME / seconds * BESIDE {
            self.drift = gait::unit(to_path) * distance.min(scene.now.current_speed * SHARE * seconds);
        }
    }

    /// Whether a place of the path is reached.
    fn is_at<P>(&self, end: Mark, scene: &Scene<'_, '_, P>) -> bool {
        /// Who stands is there if they are this close.
        const CLOSE: Mark = 0.1;
        const CLOSE_SQUARED: f32 = 1.0;
        let (body, mark) = (scene.now.body, scene.frame.mark);
        if end <= mark {
            return true;
        }
        if body.motion.speed >= SLOWEST {
            return false;
        }
        if end - CLOSE <= mark {
            return true;
        }
        let place = self.track().position(end).or(points(self.course.as_ref()).last().map(|last| last.position));
        let way = level_on_ground(place.unwrap_or(self.spot.position) - self.spot.position, body);
        square(way) < CLOSE_SQUARED
    }

    /// Whether the goal is reached. Who may get close to it goes on as far as they can without turning back.
    fn is_at_goal<P>(&self, scene: &Scene<'_, '_, P>) -> bool {
        let (body, mark) = (scene.now.body, scene.frame.mark);
        if mark < self.goal_end {
            return false;
        }
        let is_soft = self.task.as_ref().is_some_and(|task| task.is_soft);
        if !is_soft || mark >= self.track().end() || body.motion.speed < SLOWEST {
            return true;
        }
        let last = points(self.course.as_ref()).last().map_or(Vec3::ZERO, |last| last.position);
        let way = level_on_ground(body.position - last, body);
        length(way) < body.motion.speed * scene.now.seconds
    }

    /// Walks a part of the way to the next place where there is something to do.
    fn walk_in(&mut self, mark: Mark, now: &Now<'_>, around: &dyn Around) {
        self.walk_on(mark, around);
        self.shortcut = Shortcut::new(mark, points(self.course.as_ref()), now.time);
    }

    /// Walks on after turning at a place.
    fn walk_after_turn(&mut self) {
        self.stage = if self.stage == Stage::TurnsOnPath { Stage::Walks } else { Stage::WalksToEnd };
        self.walk.leads_back = false;
    }

    /// The next point after one where there is something to do.
    fn find_next_action(&mut self) {
        let first = self.next_action.map_or(0, |number| number as usize + 1);
        let found = points(self.course.as_ref()).iter().skip(first).position(|point| point.action.is_some());
        self.next_action = found.map(|number| (number + first) as u32);
        self.next = match self.next_action {
            Some(number) if self.has_action_before_end() => number as f32,
            _ => self.edge,
        };
    }

    /// Whether there is something to do before the last point.
    fn has_action_before_end(&self) -> bool {
        let last = points(self.course.as_ref()).len().saturating_sub(1);
        self.next_action.is_some_and(|number| (number as usize) < last)
    }

    /// Does what is to do at a point, if they are there.
    fn act<P>(&mut self, scene: &mut Scene<'_, '_, P>, number: usize) {
        let Some(point) = points(self.course.as_ref()).get(number).copied() else { return };
        let Some(action) = point.action.filter(|_| scene.surroundings.around.is_on(point.footing)) else { return };
        let track = self.track();
        let next = match action {
            Action::Door(_) => scene.frame.mark,
            Action::Jump => landing(track, scene, scene.surroundings.settings.follow.longest_jump),
        };
        self.spot.mark = if next > track.end() { track.end() } else { next };
        scene.events.push(Event::Acts(number));
    }

    /// Whether they go, or look, in a direction that is too far from that of the path.
    fn has_to_turn<P>(&self, scene: &Scene<'_, '_, P>, is_walking: bool) -> bool {
        /// Who stands can be off by 15 degrees, and who walks by 120.
        const STANDING: f32 = std::f32::consts::PI / 12.0;
        const WALKING: f32 = std::f32::consts::PI / 1.5;
        let Some(task) = &self.task else { return false };
        let (now, settings) = (scene.now, &scene.surroundings.settings.follow);
        let body = now.body;
        if !body.can_turn || !now.moves_freely {
            return false;
        }
        let is_moving = body.motion.speed >= SLOWEST;
        let heading = body.angles.z + if is_moving { body.motion.direction.z } else { 0.0 };
        let way = if is_walking {
            self.heading(now, scene.frame, settings, false).map(|(way, _)| way)
        } else {
            let to_path = self.spot.position - body.position;
            gait::direction(self.track(), self.spot, to_path, task.radius)
        };
        let Some(wanted) = way.and_then(f4_core::maths::heading) else { return false };
        let off = wrapped(heading - wanted).abs();
        let walks_sideways = speed::can_strafe(&body.speeds) && now.target.is_some();
        if off < if is_moving { WALKING } else { STANDING } || walks_sideways {
            return false;
        }
        let velocity = gait::unit(way.unwrap_or_default()) * body.at_pace(task.usual.pace);
        let hit = scene.surroundings.around.seconds_to_others(velocity);
        hit.is_none_or(|seconds| seconds >= settings.collision_time)
    }

    /// Turns to the path at a place.
    fn turn_to_path<P>(&mut self, scene: &Scene<'_, '_, P>) {
        let Some(task) = &self.task else { return };
        let to_path = self.spot.position - scene.now.body.position;
        let direction = gait::direction(self.track(), self.spot, to_path, task.radius);
        self.turn = Some(turn_to(direction, scene.now.body, &scene.surroundings.settings.follow));
        self.stage = Stage::TurnsToPath;
    }
}

/// The heading of a path, or that of who stands where it has none.
fn turn_to(direction: Option<Vec3>, body: &Body, settings: &FollowSettings) -> FaceTarget {
    let heading = direction.and_then(f4_core::maths::heading).unwrap_or(body.angles.z);
    FaceTarget::heading(heading, settings.turn_tolerance.to_radians())
}

/// Where on the path somebody is after a jump: at the next point, or closer if that is too far.
fn landing<P>(track: Track<'_>, scene: &Scene<'_, '_, P>, longest: f32) -> Mark {
    let mark = scene.frame.mark;
    let next = (mark + 1.0).floor();
    let is_far = track.position(next).is_some_and(|goal| {
        let way = scene.now.body.position - goal;
        longest > 0.0 && way.truncate().length() > longest
    });
    let found = is_far.then(|| track.at_distance(mark, longest, Way::Ahead, 1.0)).flatten();
    let next = found.map_or(next, |spot| spot.mark);
    if next > track.end() { track.end() } else { next.max(mark) }
}
