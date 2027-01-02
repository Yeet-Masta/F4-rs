//! How a path begins and ends: which animations, where to stop, and where to look.

use std::f32::consts::PI;

use f4_core::maths::{AngleOrder, heading, rotation::from_angles};
use glam::Vec3;

use super::{
    Chosen, Follower, Mark, Now, PathAnimations, Scene, Speed, Spot, Stage, Surroundings, Until, Walk, Way,
    distance_from_post_squared, door_at, gait, points,
};
use crate::{
    Action, Facing,
    follow::{
        Around, Event,
        facing::{FaceTarget, LookAt},
        track::Track,
    },
    walk::{
        Ahead, Motion,
        angles::{all_wrapped, wrapped},
        choice::{Start, path_start},
        correction::Correction,
        speed::{self, Change, SLOWEST},
        transitions::{Purpose, Request, Wanted},
    },
};

/// The heading of a direction, or north if it has none.
fn heading_or_north(direction: Vec3) -> f32 {
    heading(direction).unwrap_or(0.0)
}

impl<A: Copy> Follower<A> {
    /// The goal and how close to get to it. Where the path ends before, its last point is the goal.
    pub(super) fn goal(&self) -> Option<(Vec3, f32)> {
        /// How close to get to the last point.
        const CLOSE: f32 = 10.0;
        let (Some(task), Some(course)) = (&self.task, &self.course) else { return None };
        let last = course.path.points.last().filter(|_| self.is_on_path())?;
        let ends_there = course.ends_early() || door_at(last).is_some() || course.is_elsewhere || task.is_open;
        Some(if ends_there {
            (last.position, CLOSE)
        } else {
            (task.goal.position, course.radius.filter(|radius| *radius >= 0.0).unwrap_or(task.goal.radius))
        })
    }

    /// Where the path gets into the goal's radius.
    pub(super) fn edge_of_goal(&self) -> Mark {
        /// How much closer than the radius it has to be.
        const INSIDE: f32 = 1.0;
        let (Some(task), Some((goal, radius))) = (&self.task, self.goal()) else { return 0.0 };
        let [Some(first), Some(last)] = [<[_]>::first, <[_]>::last].map(|end| end(points(self.course.as_ref()))) else {
            return 0.0;
        };
        if radius <= 0.0 {
            return 0.0;
        }
        let radius = radius - INSIDE;
        let half_height = if last.is_in_water { 0.0 } else { task.goal.height_difference };
        match self.track().edge_of(goal, radius, half_height) {
            Some(edge) => edge.mark,
            None if distance_from_post_squared(first.position, goal, half_height) < radius * radius => 0.0,
            None => self.track().end(),
        }
    }

    /// Where they stop: at the edge of the goal, or at the end if they get as close as they can.
    pub(super) fn stop_mark(&self) -> Mark {
        if self.task.as_ref().is_some_and(|task| task.is_soft) { self.track().end() } else { self.edge }
    }

    /// How far it is along the path to where they stop.
    pub(super) fn distance_to_stop(&self) -> Option<f32> {
        self.is_on_path().then(|| gait::length_to(self.track(), self.spot.mark, self.stop_mark()))
    }

    /// How fast they are at the end of the path, as a pace.
    pub(super) fn end_pace(&self) -> f32 {
        let (Some(task), Some(course)) = (&self.task, &self.course) else { return 0.0 };
        let last = course.path.points.last().filter(|_| self.is_on_path());
        let goes_on = last.is_some_and(|last| !course.ends_early() && door_at(last).is_none());
        if goes_on { task.end_pace } else { 0.0 }
    }

    /// Whether the goal, or the last point, wants them to look somewhere.
    pub(super) fn has_goal_heading(&self) -> bool {
        let at_last = self.course.as_ref().filter(|_| self.is_on_path()).is_some_and(|course| {
            let is_door = course.path.points.last().is_some_and(|last| door_at(last).is_some());
            course.is_incomplete() || !course.is_loaded_to_end() && is_door
        });
        at_last || self.task.as_ref().is_some_and(|task| task.goal.facing.is_some())
    }

    /// What they have to look at when they are at the end of the path.
    fn goal_target(&self, around: &dyn Around, door_tolerance: f32) -> Option<FaceTarget> {
        if let Some(course) = self.course.as_ref().filter(|_| self.is_on_path())
            && let Some(last) = course.path.points.last()
            && (course.is_incomplete() || !course.is_loaded_to_end() && door_at(last).is_some())
        {
            // They go into the door, and its heading is that of who comes out.
            let into_door = door_at(last).and_then(|door| around.door_heading(door)).map(|heading| heading + PI);
            let heading = into_door.unwrap_or_else(|| crate::walk::angles::heading(last.tangent));
            return Some(FaceTarget::heading(heading, door_tolerance.to_radians()));
        }
        let task = self.task.as_ref()?;
        let at = match task.goal.facing? {
            Facing::Heading(heading) => LookAt::Heading(heading),
            Facing::Toward(point) => LookAt::Level(point),
        };
        Some(FaceTarget { at, left: task.facing_tolerance, right: task.facing_tolerance })
    }

    /// Whether they stop and then turn to where the goal wants them to look.
    pub(super) fn turns_at_goal(&self, now: &Now<'_>) -> bool {
        now.body.can_turn && self.has_goal_heading() && self.end_pace() <= 0.0 && now.target.is_none()
    }

    pub(super) fn turn_at_goal<P>(&mut self, surroundings: &Surroundings<'_, P>) {
        self.turn = self.goal_target(surroundings.around, surroundings.settings.follow.door_tolerance);
        self.stage = Stage::TurnsAtGoal;
    }

    /// Walks a fifth of the sum of where they are and where the next thing to do is. That is where the original decides
    /// how to go on, and not halfway, as it is called there.
    pub(super) fn walk_on(&mut self, mark: Mark, around: &dyn Around) {
        const SHARE: f32 = 0.2;
        let mut next = (self.next + self.spot.mark) * SHARE;
        if let Some(number) = self.next_action
            && let Some(door) = points(self.course.as_ref()).get(number as usize).and_then(door_at)
        {
            let distance = around.door_distance(door);
            if distance > 0.0 {
                // The door has to know about them early enough to open.
                let before = self.track().at_distance(number as f32, distance, Way::Back, 1.0);
                next = before.map_or(0.0, |spot| spot.mark).max(mark);
            }
        }
        self.walk_end = next;
        self.walk = Walk {
            until: Some(Until::Mark),
            next,
            next_speed: Speed::Pace(self.task.map_or(0.0, |task| task.usual.pace)),
            is_goal: false,
            leads_back: false,
            has_animation: false,
            ..self.walk
        };
        self.stage = Stage::Walks;
    }

    /// Decides how to get to the next place where there is something to do, or to the end.
    pub(super) fn decide_end<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        self.prepare_action(scene);
        if self.has_action_before_end() { self.walk_to_next(false) } else { self.walk_to_end(scene) }
    }

    /// Walks to the end, with an animation there if one fits.
    pub(super) fn walk_to_end<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        if self.choose_end(scene) { self.walk_to_next(true) } else { self.walk_to_goal(scene) }
    }

    /// Finds out how fast to be at the next point where there is something to do, and tells its door.
    fn prepare_action<P>(&mut self, scene: &mut Scene<'_, '_, P>) {
        let point = self.next_action.and_then(|number| points(self.course.as_ref()).get(number as usize));
        let pace = self.task.map_or(0.0, |task| task.usual.pace);
        self.next_speed = match point.and_then(|point| point.action) {
            None => Speed::Pace(self.end_pace()),
            Some(Action::Jump) => Speed::Units(scene.now.body.at_pace(pace)),
            Some(Action::Door(door)) if scene.surroundings.around.door_distance(door) > 0.0 => {
                scene.events.push(Event::Approaches(door));
                Speed::Units(scene.now.body.at_pace(pace))
            }
            Some(Action::Door(_)) => Speed::Units(0.0),
        };
    }

    /// Where a walk leads that ends at the goal.
    fn walk_to_mark(&mut self, next: Mark, until: Until, is_goal: bool) {
        let place = self.track().position(next);
        let end = points(self.course.as_ref()).last().map(|last| last.position);
        self.walk = Walk {
            until: Some(until),
            next,
            next_speed: self.next_speed,
            goal: if is_goal { place.or(end).unwrap_or_default() } else { self.walk.goal },
            is_goal: is_goal && place.is_some(),
            leads_back: false,
            has_animation: until == Until::Mark && self.chosen.is_some(),
        };
        self.stage = Stage::WalksToEnd;
    }

    fn walk_to_next(&mut self, is_goal: bool) {
        self.walk_end = self.next;
        self.walk_to_mark(self.next, Until::Mark, is_goal);
    }

    /// Walks to the goal. Who has to stop at its edge begins to do so a bit before that.
    ///
    /// If an animation was found that is longer than the path, the edge has been forgotten, and they stop right away.
    fn walk_to_goal<P>(&mut self, scene: &Scene<'_, '_, P>) {
        const BEFORE: f32 = 10.0;
        let is_soft = self.task.as_ref().is_none_or(|task| task.is_soft);
        self.goal_end = self.next;
        if !is_soft {
            let before = self.track().at_distance(self.next, BEFORE, Way::Back, 1.0);
            let is_near = |(goal, radius): (Vec3, f32)| {
                let body = scene.now.body;
                let way = gait::level_on_ground(goal - body.position, body);
                way.x * way.x + way.y * way.y + way.z * way.z < (radius + BEFORE) * (radius + BEFORE)
            };
            self.goal_end = match before {
                Some(spot) => spot.mark,
                None if self.goal().is_some_and(is_near) => 0.0,
                None => self.next,
            };
        }
        let end = if is_soft { self.track().end() } else { self.next };
        self.walk_to_mark(end, Until::Goal, true);
    }

    /// Looks for an animation that leads onto the path.
    pub(super) fn choose_start<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) -> bool {
        let (now, settings) = (scene.now, scene.surroundings.settings);
        let Some(task) = self.task else { return false };
        let Some(animations) = scene.surroundings.animations.as_deref_mut() else { return false };
        self.spot.mark = 0.0;
        let turn = self.track().sharpest_turn(0.0, 0.0, &settings.track);
        let is_sharp = turn.is_some_and(|radius| radius <= settings.follow.sharp_turn * now.radius);
        let is_slow = is_sharp || scene.surroundings.around.has_others();
        let start = Start {
            speed: if is_slow { 0.0 } else { now.body.at_pace(task.usual.pace) },
            goal: Ahead {
                distance: gait::length_to(self.track(), 0.0, self.next),
                // The original takes the pace for a speed here, so nearly every animation counts as too fast.
                speed: self.next_speed.number(),
                is_soft: false,
            },
            deceleration: speed::acceleration(&now.body.speeds, task.deceleration),
            needs_any: task.manner.needs_start,
            is_corrected: task.manner.corrects_start,
        };
        let walk = &settings.walk;
        let found =
            path_start(animations, now.body, &self.path(now, &settings.follow), &start, &walk.choice, &walk.correction);
        let Some((candidate, correction)) = found else { return false };
        self.chosen = Some(Chosen { candidate, correction, heading: 0.0, uses_goal_heading: false, is_facing: false });
        true
    }

    /// Looks for an animation that ends at the goal, and finds out where it has to begin.
    fn choose_end<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) -> bool {
        let settings = scene.surroundings.settings;
        let Some(task) = self.task.filter(|task| !task.manner.skips_end) else { return false };
        if !settings.follow.ends_with_animation || scene.surroundings.animations.is_none() {
            return false;
        }
        let body = scene.now.body;
        let end = if self.next_action.is_none() { self.stop_mark() } else { self.edge };
        let speeds = [task.usual.pace, task.end_pace].map(|pace| body.at_pace(pace));
        let deceleration = speed::acceleration(&body.speeds, task.usual.acceleration);
        let until_still = Change::to_stop(speeds[0], deceleration).filter(|_| speeds[0] >= SLOWEST);
        let distance = until_still.map_or(0.0, |stop| stop.distance) * settings.follow.end_animation_distance;
        let Some(ends) = Ends::find(self.track(), self.spot.mark, end, distance) else { return false };

        let facing = body.must_face.then(|| {
            let heading_at = |position| {
                let target = scene.now.target.as_ref();
                target.map_or(0.0, |target| target.heading_at(position, Vec3::ZERO, &settings.facing))
            };
            ends.positions.map(heading_at)
        });
        let goal_target = self.goal_target(scene.surroundings.around, settings.follow.door_tolerance);
        let goal_heading = goal_target.filter(|_| facing.is_none()).map(|target| {
            target.heading_at(ends.positions[1], Vec3::new(0.0, 0.0, ends.headings[1]), &settings.facing)
        });
        let goal =
            Ahead { distance: self.track().length_between(self.spot.mark, end), speed: speeds[1], is_soft: false };
        let mut uses_goal_heading = goal_heading.is_some();
        let request = ends.request(facing, goal_heading, speeds, scene.now);
        let mut find = |request: &Request| {
            let path = self.path(scene.now, &settings.follow);
            scene.surroundings.animations.as_mut()?.along_path(request, body, &path, goal, deceleration)
        };
        let mut found = find(&request);
        if found.is_none()
            && let Some(other) = ends.without_goal(goal_heading, speeds[1], &request)
        {
            found = find(&other);
            uses_goal_heading = false;
        }
        let Some(candidate) = found else { return false };
        let release = candidate.release.map(|release| release.translation);
        let way = release.unwrap_or(candidate.movement.translation);
        let forward = way * request.velocity;
        if forward.x + forward.y + forward.z < 0.0 {
            return false;
        }
        let begin = self.track().at_distance(end, gait::length(way), Way::Back, 1.0);
        self.next = begin.map_or(0.0, |begin| begin.mark);
        if begin.is_none() {
            return false;
        }
        self.next_speed = Speed::Units(speeds[0]);
        self.chosen = Some(Chosen {
            candidate,
            correction: None,
            heading: facing.map_or(ends.headings[0], |[start, _]| start),
            uses_goal_heading,
            is_facing: facing.is_some(),
        });
        true
    }

    /// Whether the animation that was chosen for the end still fits. Otherwise it is forgotten.
    pub(super) fn can_end_with_animation<P>(&mut self, scene: &Scene<'_, '_, P>) -> bool {
        /// How far the thing that they look at can have moved: 30 degrees.
        const TOLERANCE: f32 = PI / 6.0;
        let (now, settings) = (scene.now, scene.surroundings.settings);
        let is_possible = now.moves_freely && self.task.as_ref().is_some_and(|task| !task.manner.skips_end);
        let mut chosen = self.chosen.take().filter(|_| is_possible);
        let fits = chosen.as_mut().is_some_and(|chosen| {
            if !chosen.is_facing {
                let end_pace = self.task.as_ref().map_or(0.0, |task| task.end_pace);
                let velocity = chosen.candidate.movement.end_velocity.truncate();
                let moves = velocity.length_squared() >= SLOWEST * SLOWEST;
                return moves == (now.body.at_pace(end_pace) >= SLOWEST);
            }
            if !now.body.must_face {
                return false;
            }
            let target = now.target.as_ref();
            let heading = target.map_or(0.0, |it| it.heading_at(now.body.position, Vec3::ZERO, &settings.facing));
            if wrapped(chosen.heading - heading).abs() >= TOLERANCE {
                return false;
            }
            chosen.heading = heading;
            true
        });
        self.chosen = chosen.filter(|_| fits);
        fits
    }

    /// Plays the animation at the end, and corrects it so that it ends at the goal.
    pub(super) fn play_end<P: PathAnimations<Animation = A>>(&mut self, scene: &mut Scene<'_, '_, P>) {
        let (body, settings) = (scene.now.body, scene.surroundings.settings);
        let end = if self.next_action.is_none() { self.stop_mark() } else { self.edge };
        let goal_target = self.goal_target(scene.surroundings.around, settings.follow.door_tolerance);
        let track = Track::new(points(self.course.as_ref()));
        if let Some(chosen) = &mut self.chosen {
            let movement = chosen.candidate.movement;
            let turned = movement.rotation + body.angles;
            let wanted = if chosen.uses_goal_heading {
                goal_target.map_or(turned.z, |it| it.heading_at(body.position, body.angles, &settings.facing))
            } else if chosen.is_facing {
                chosen.heading
            } else {
                heading_or_north(track.tangent(end).unwrap_or_default())
            };
            let way = chosen.candidate.release.map_or(movement.translation, |release| release.translation);
            let there = from_angles(AngleOrder::Zxy, body.angles) * way + body.position;
            let goal = track.position(end).or(points(self.course.as_ref()).last().map(|last| last.position));
            chosen.correction = Some(Correction::By {
                translation: goal.unwrap_or(there) - there,
                rotation: all_wrapped(Vec3::new(0.0, 0.0, wanted - turned.z)),
                movement,
            });
        }
        self.begin_animation(scene);
        self.stage = Stage::PlaysEnd;
    }
}

/// Where an animation for the end of a path could begin, and where it has to end.
struct Ends {
    positions: [Vec3; 2],
    /// The headings of the path there.
    headings: [f32; 2],
    /// Whether the path has a heading at the first place.
    starts_level: bool,
}

impl Ends {
    fn find(track: Track<'_>, mark: Mark, end: Mark, distance: f32) -> Option<Self> {
        if end <= mark {
            return None;
        }
        let Spot { mark: begin, position } = track.at_distance(end, distance, Way::Back, 1.0)?;
        let tangent = track.tangent(begin)?;
        if end <= begin {
            return None;
        }
        Some(Self {
            positions: [position, track.position(end)?],
            headings: [heading_or_north(tangent), heading_or_north(track.tangent(end)?)],
            starts_level: heading(tangent).is_some(),
        })
    }

    /// What the animation has to do. `facing` has the headings at both places for who looks at something.
    fn request(
        &self,
        facing: Option<[f32; 2]>,
        goal_heading: Option<f32>,
        [speed, end_speed]: [f32; 2],
        now: &Now<'_>,
    ) -> Request {
        let [start, stop] = self.headings;
        let level = |heading: f32| Vec3::new(0.0, 0.0, heading);
        let toward = |heading: f32, speed: f32| Motion { direction: level(heading), speed }.velocity();
        // Who looks at something goes on in the direction of the start, whatever the path does.
        let (turned_by, end_velocity) = match facing {
            Some([from, to]) => (to - from, toward(start - to, end_speed)),
            None if self.starts_level => (goal_heading.unwrap_or(stop) - start, toward(0.0, end_speed)),
            None => (0.0, toward(0.0, end_speed)),
        };
        let from = facing.map_or(start, |[from, _]| from);
        Request {
            purpose: Purpose::Transition,
            velocity: toward(start - from, speed),
            turn: Vec3::ZERO,
            wanted: Wanted { turned_by: level(wrapped(turned_by)), velocity: end_velocity, ..Wanted::default() },
            speeds: now.body.speeds,
            is_quick_turn: false,
            is_corrected: true,
        }
    }

    /// The same for who looks along the path at the end, if the goal wants something else.
    fn without_goal(&self, goal_heading: Option<f32>, end_speed: f32, request: &Request) -> Option<Request> {
        /// Up to 15 degrees are not worth another try.
        const TOLERANCE: f32 = PI / 12.0;
        let [start, stop] = self.headings;
        if wrapped(goal_heading? - stop).abs() < TOLERANCE {
            return None;
        }
        let turn = Vec3::new(0.0, 0.0, wrapped(if self.starts_level { stop - start } else { 0.0 }));
        let velocity = Motion { direction: turn, speed: end_speed }.velocity();
        Some(Request { wanted: Wanted { turned_by: turn, velocity, ..request.wanted }, ..*request })
    }
}
