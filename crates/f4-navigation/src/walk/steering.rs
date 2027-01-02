//! Steering of everybody but the player: a plan becomes a step.
//!
//! In each frame, [`Steering::next`] changes speed and direction as far as somebody can in that time. Who cannot go
//! sideways turns first and walks then. If an animation for starting, stopping or turning fits, it is played instead, and
//! moves them until it ends.

use std::f32::consts::{FRAC_PI_2, PI};

use f4_core::{maths, settings::settings};
use glam::Vec3;

use super::{
    Ahead, Body, Medium, Motion, Plan, Step,
    angles::{all_wrapped, level_length, wrapped},
    choice::{Animations, ChoiceSettings, Path, TurnInPlace, play_transition, play_transition_on_path},
    correction::CorrectionSettings,
    smoothing::{Limits, between, limited, steer_and_turn, turn_by, within},
    speed::{self, Change, SLOWEST, can_strafe},
    transitions::{AHEAD, Gait, Purpose, Request, Side, Toward, Transition, Wanted},
};

settings! {
    /// How people steer.
    pub struct SteeringSettings {
        /// Whether animations are played for starting, stopping and turning.
        plays_transitions: bool = Ini("bAttemptMovementTransitionAnimations:Pathfinding", true),
        /// Whether somebody who turns at a place looks for an animation that also leads them along their path.
        turns_to_run: bool = Ini("bAttemptTurnToRunAnimations:Pathfinding", true),
        /// By how many degrees somebody has to change their direction so that animations blend over instead of turning.
        blend_angle: f32 = Ini("fMaxAngleToCrossBlend:Pathfinding", 45.0),
        /// How many degrees somebody can look beside where they go, and still counts as looking there.
        aligned_angle: f32 = Ini("fMaxAngleToConsiderFacingAndDirectionAligned:Pathfinding", 0.75),
    }
}

/// All settings that [`Steering::next`] needs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    /// How people steer.
    pub steering: SteeringSettings,
    /// Which animations fit.
    pub choice: ChoiceSettings,
    /// How much an animation may differ.
    pub correction: CorrectionSettings,
}

/// What somebody does at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum State {
    /// They go by themselves.
    #[default]
    Steers,
    /// An animation moves them.
    Animated,
    /// An animation is to move them that has not begun.
    Waits,
    /// They get faster or slower because of what comes next.
    Adjusts,
    /// They stop with an animation.
    Stops,
    /// An animation has just ended.
    Ended,
    /// They turn at a place.
    Turns,
}

/// What the animations of somebody allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Freedom {
    /// Whether somebody moves by themselves, and not with an animation.
    pub moves_freely: bool,
    /// Whether somebody can turn while an animation plays.
    pub turns_freely: bool,
}

/// What a path asks of the one who follows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Errand {
    /// The usual pace on the path, and how fast somebody gets to it, in parts of their running speed per second.
    pub usual: Option<Usual>,
    /// The pace at its end.
    pub end_pace: f32,
}

/// How somebody usually follows a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usual {
    /// The pace, where 1 is walking and 2 is running.
    pub pace: f32,
    /// How fast they get to it, in parts of their running speed per second.
    pub acceleration: f32,
}

/// What surrounds somebody who steers.
pub struct Surroundings<'a, A> {
    /// Their animations.
    pub animations: &'a mut A,
    /// What these allow.
    pub freedom: Freedom,
    /// The path that they follow.
    pub path: Option<&'a dyn Path>,
    /// What the path is for.
    pub errand: Option<Errand>,
    /// The step that they made in the frame before, if it is known. Otherwise how they move now counts.
    pub last: Option<Step>,
}

/// Animations have to blend from one direction of walking into another, instead of turning through all between.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend {
    /// The heading until now, seen from the body.
    pub from: f32,
    /// The new one.
    pub to: f32,
}

/// Somebody who steers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steering {
    /// What they do.
    pub state: State,
    /// The last change that they asked an animation for. Nobody asks twice for the same.
    pub transition: Transition,
    /// How fast the direction of walking turned in the last frame, in radians per second.
    pub swing: Vec3,
    /// Whether they turned at a place in the last frame, until they look where they want to go.
    pub turned_in_place: bool,
}

/// How somebody moved until now, and where they want to get.
#[derive(Clone, Copy, Debug)]
struct Moment<'a> {
    plan: &'a Plan,
    body: &'a Body,
    /// The last step, seen from the body.
    last: Step,
    /// Where somebody has to look.
    facing: Vec3,
    /// How far they have to turn for that.
    turn: Vec3,
}

impl Steering {
    /// Goes on after something else has moved somebody. `moves_freely` says whether no animation moves them now.
    pub fn resume(&mut self, moves_freely: bool, animations: &mut impl Animations, body: &Body) {
        if self.state == State::Waits && !animations.is_waiting() {
            self.state = State::Animated;
        }
        match self.state {
            State::Animated if moves_freely => animations.forget(),
            State::Turns if moves_freely => self.state = State::Steers,
            State::Stops => self.state = State::Adjusts,
            State::Steers | State::Animated | State::Waits | State::Adjusts | State::Ended | State::Turns => {}
        }
        self.turned_in_place = false;
        if body.motion.speed >= SLOWEST {
            self.swing = body.turn;
        }
    }

    /// Changes `step` to what somebody does in a frame. Some states leave parts of it as they are.
    pub fn next<A: Animations>(
        &mut self,
        plan: &Plan,
        body: &Body,
        mut surroundings: Surroundings<'_, A>,
        settings: &Settings,
        step: &mut Step,
    ) -> Option<Blend> {
        let swing = std::mem::take(&mut self.swing);
        let facing = Vec3::new(0.0, 0.0, wrapped(plan.facing.z));
        let now = Step { motion: body.motion, turn: body.turn };
        let mut last = match self.state {
            State::Animated | State::Turns => now,
            _ => surroundings.last.unwrap_or(now),
        };
        let usual = surroundings.errand.and_then(|errand| errand.usual);
        let usual_speed = usual.map_or(plan.motion.speed, |usual| body.at_pace(usual.pace));
        self.update(plan, body, [last.motion.speed, usual_speed], usual, &mut surroundings);
        if self.state == State::Ended {
            last = self.after_animation(last, body);
            self.state = State::Steers;
            self.transition.to = Default::default();
        }

        let moment = Moment { plan, body, last, facing, turn: all_wrapped(facing - body.angles) };
        match self.state {
            State::Steers | State::Adjusts => {
                let transition = if settings.steering.plays_transitions {
                    self.change(&moment, usual_speed, &mut surroundings, settings)
                } else {
                    Chosen::default()
                };
                self.transition = transition.transition;
                if transition.is_played {
                    self.state = State::Waits;
                    *step = last;
                } else if plan.seconds != 0.0 {
                    return self.steer(&moment, swing, settings, step);
                }
            }
            State::Animated | State::Turns => {
                if surroundings.freedom.turns_freely {
                    step.turn = limited(moment.turn * (1.0 / plan.seconds), plan.limits.turn);
                } else {
                    *step = Step::default();
                }
            }
            State::Waits => *step = last,
            State::Stops => {
                *step = last;
                step.motion.speed = 0.0;
            }
            // It only lasts until the steering above.
            State::Ended => {}
        }
        None
    }

    /// Finds out what somebody does now.
    ///
    /// The speeds are those now and the usual one on the path.
    fn update<A: Animations>(
        &mut self,
        plan: &Plan,
        body: &Body,
        [speed, usual_speed]: [f32; 2],
        usual: Option<Usual>,
        surroundings: &mut Surroundings<'_, A>,
    ) {
        let Freedom { moves_freely, turns_freely } = surroundings.freedom;
        match self.state {
            State::Waits => {
                if !surroundings.animations.is_waiting() {
                    self.state = if moves_freely { State::Steers } else { State::Animated };
                    if moves_freely {
                        // It did not begin.
                        surroundings.animations.forget();
                    }
                }
            }
            State::Animated => {
                if moves_freely {
                    self.state = State::Ended;
                    surroundings.animations.forget();
                }
            }
            State::Turns if moves_freely => self.state = State::Steers,
            _ if turns_freely => self.state = State::Turns,
            State::Steers | State::Adjusts | State::Stops | State::Ended | State::Turns => {}
        }
        if matches!(self.state, State::Animated | State::Waits | State::Turns) {
            return;
        }

        let next = plan.next().filter(|next| (usual_speed - next.speed).abs() >= SLOWEST);
        match next {
            Some(next) if self.state != State::Stops => {
                let fastest = if body.animation_speed > speed { body.animation_speed } else { speed };
                self.adjust(next, fastest, body, usual);
            }
            _ if self.state == State::Adjusts => self.state = State::Steers,
            _ if self.state == State::Stops && speed < SLOWEST && body.animation_speed < SLOWEST => {
                self.state = State::Steers;
            }
            _ => {}
        }
    }

    /// Begins to change the speed for what comes next as soon as the distance to it is needed for that.
    fn adjust(&mut self, next: Ahead, speed: f32, body: &Body, usual: Option<Usual>) {
        /// Somebody begins a third earlier than they have to.
        const MARGIN: f32 = 1.333;
        /// In parts of the running speed per second.
        const USUAL_ACCELERATION: f32 = 2.0;
        let acceleration = usual.map_or(USUAL_ACCELERATION, |usual| usual.acceleration);
        let acceleration = speed::acceleration(&body.speeds, acceleration);
        let needed = Change::of_speed(speed, next.speed, acceleration, acceleration);
        let needed = needed.map_or(0.0, |change| change.distance);
        if next.distance <= needed * MARGIN {
            self.state = State::Adjusts;
        } else if self.state == State::Adjusts {
            self.state = State::Steers;
        }
    }

    /// How somebody moves right after an animation, which has led them to what they wanted.
    fn after_animation(&self, last: Step, body: &Body) -> Step {
        let to = self.transition.to;
        let speed = match to.gait {
            Gait::Standing => 0.0,
            _ if last.motion.speed >= SLOWEST => last.motion.speed,
            Gait::Walking => body.at_pace(1.0),
            Gait::Running => body.at_pace(2.0),
        };
        // The original forgets the turn to the left here.
        let is_ahead = matches!(to.toward, Toward::Side(Side::Forward) | Toward::TurnRight | Toward::TurnAround);
        let direction = if is_ahead { Vec3::ZERO } else { last.motion.direction };
        Step { motion: Motion { direction, speed }, turn: Vec3::ZERO }
    }

    /// Looks for an animation that gets somebody from how they move now to how they want to.
    fn change<A: Animations>(
        &self,
        moment: &Moment<'_>,
        usual_speed: f32,
        surroundings: &mut Surroundings<'_, A>,
        settings: &Settings,
    ) -> Chosen {
        if surroundings.animations.is_waiting() {
            return Chosen::default();
        }
        let turned = self.change_on_turn(moment, usual_speed, surroundings, settings);
        if let Some(chosen) = turned
            && chosen.is_played
        {
            return chosen;
        }
        let speed = moment.plan.motion.speed;
        let chosen = self.ask(moment, moment.turn, speed, turned.is_some(), surroundings, settings);
        let Transition { from, to } = chosen.transition;
        let starts = from.gait == Gait::Standing && to.gait != Gait::Standing;
        if !chosen.is_played && chosen.transition != self.transition && starts && moment.turn.z.abs() > AHEAD {
            // At least they can turn to where they want to go.
            let turn = self.ask(moment, moment.turn, 0.0, true, surroundings, settings);
            if turn.is_played {
                return turn;
            }
        }
        chosen
    }

    /// For somebody who turns at a place and then follows a path: looks for an animation that does both. Nothing if they do
    /// not turn, or if the path is not known.
    fn change_on_turn<A: Animations>(
        &self,
        moment: &Moment<'_>,
        usual_speed: f32,
        surroundings: &mut Surroundings<'_, A>,
        settings: &Settings,
    ) -> Option<Chosen> {
        let Moment { plan, body, last, .. } = *moment;
        let path = surroundings.path.filter(|_| settings.steering.turns_to_run)?;
        let speed = match path.turn_in_place()? {
            TurnInPlace::BeforePath | TurnInPlace::OnPath => usual_speed,
            TurnInPlace::AfterPath => body.at_pace(surroundings.errand?.end_pace),
            TurnInPlace::WithoutPath => return None,
        };
        let Limits { acceleration, deceleration, .. } = plan.limits;
        if (speed - plan.motion.speed).abs() < SLOWEST || acceleration <= 0.0 || deceleration <= 0.0 {
            return None;
        }
        let change = Change::of_speed(last.motion.speed, speed, acceleration, deceleration)?;
        // Who is too far from the path first has to get back to it.
        path.closest(body.position)?;
        let heading = maths::heading(path.direction_after(change.distance)?);
        let turn = heading.map_or(moment.turn, |heading| all_wrapped(Vec3::new(0.0, 0.0, heading) - body.angles));
        Some(self.ask(moment, turn, speed, false, surroundings, settings))
    }

    /// Looks for an animation that turns somebody by `turn` and leaves them with a speed.
    fn ask<A: Animations>(
        &self,
        moment: &Moment<'_>,
        turn: Vec3,
        speed: f32,
        is_quick_turn: bool,
        surroundings: &mut Surroundings<'_, A>,
        settings: &Settings,
    ) -> Chosen {
        let Moment { plan, body, last, facing, .. } = *moment;
        let direction = all_wrapped(plan.motion.direction - facing);
        let velocity = Motion { direction, speed }.velocity();
        let mut request = Request {
            purpose: Purpose::Transition,
            velocity: last.motion.velocity(),
            turn: last.turn,
            wanted: Wanted { turned_by: turn, velocity, ..Wanted::default() },
            speeds: body.speeds,
            is_quick_turn,
            is_corrected: true,
        };
        let transition = Transition::of(&request);
        let stops = transition.from.gait != Gait::Standing && transition.to.gait == Gait::Standing;
        let is_new = transition.is_change() && transition != self.transition && !stops;
        let mut play = |request: &Request| match surroundings.path {
            Some(path) => play_transition_on_path(
                surroundings.animations,
                request,
                body,
                (path, plan.goal.unwrap_or_default(), plan.limits.deceleration),
                (&settings.choice, &settings.correction),
            ),
            None => play_transition(surroundings.animations, request, body, &settings.choice),
        };
        let mut is_played = is_new && play(&request);
        if is_new && !is_played && is_quick_turn {
            request.is_quick_turn = false;
            is_played = play(&request);
        }
        Chosen { transition, is_played }
    }

    /// Changes speed and direction without an animation.
    fn steer(&mut self, moment: &Moment<'_>, swing: Vec3, settings: &Settings, step: &mut Step) -> Option<Blend> {
        /// Who is this close to the place where they stop is there.
        const TOLERANCE: f32 = 0.1;
        let Moment { plan, body, last, .. } = *moment;
        // Who begins to walk begins ahead.
        let begins = last.motion.speed < SLOWEST && plan.motion.speed >= SLOWEST;
        let direction = if begins { Vec3::ZERO } else { last.motion.direction };
        let from = Motion { direction: all_wrapped(body.angles + direction), speed: last.motion.speed };

        let next = plan.next();
        let gets_slower = next.is_some_and(|next| next.speed >= SLOWEST || body.stops_within.is_none());
        let mut wanted = plan.motion;
        if let Some(next) = next
            && self.state == State::Adjusts
            && gets_slower
            && has_to_adjust(wanted.speed, next, last.motion.speed, plan)
        {
            wanted.speed = next.speed;
        }
        let (mut motion, angles) = self.turn_and_go(moment, from, wanted, swing, &settings.steering);
        if let (Some(next), Some(way)) = (next, body.stops_within)
            && self.state == State::Adjusts
            && !gets_slower
            && next.distance - motion.speed * plan.seconds * 0.5 <= way + TOLERANCE
        {
            self.state = State::Stops;
            motion.speed = 0.0;
        }

        let per_second = 1.0 / plan.seconds;
        self.swing = all_wrapped(motion.direction - from.direction) * per_second;
        step.turn = all_wrapped(angles - body.angles) * per_second;
        step.motion = Motion { direction: all_wrapped(motion.direction - angles), speed: motion.speed };

        let blend = Blend { from: last.motion.direction.z, to: step.motion.direction.z };
        let is_sharp = wrapped(blend.from - blend.to).abs() > settings.steering.blend_angle.to_radians();
        (can_strafe(&body.speeds) && is_sharp).then_some(blend)
    }

    /// The next motion in the world, and how somebody stands then.
    fn turn_and_go(
        &mut self,
        moment: &Moment<'_>,
        from: Motion,
        wanted: Motion,
        swing: Vec3,
        settings: &SteeringSettings,
    ) -> (Motion, Vec3) {
        let Moment { plan, body, last, facing, .. } = *moment;
        let limits = &plan.limits;
        let tolerance = settings.aligned_angle.to_radians();
        let is_tied = body.must_face || !body.can_turn;
        let level = [from, wanted].map(|motion| level_motion(motion, body.medium, tolerance));
        let [moves, wants_to_move] = level.map(|motion| motion.speed >= SLOWEST);

        let was_turning = std::mem::take(&mut self.turned_in_place);
        let course =
            if is_tied { tied(level, moment, tolerance) } else { free(level, moment, from, (tolerance, was_turning)) };
        self.turned_in_place = course.look == Look::BeforeWalking;

        let mut motion = course.from;
        if course.look != Look::BeforeWalking {
            let least = tolerance / plan.seconds;
            let gain = plan.seconds * limits.turn_acceleration;
            let gain = if gain > least { gain } else { least };
            let turn = limited(swing.abs() + Vec3::splat(gain), limits.turn);
            motion = steer_and_turn(course.from, course.to, &Limits { turn, ..*limits }, plan.seconds);
            let change = wrapped(course.to.direction.z - course.from.direction.z).abs();
            let is_sharp = change >= settings.blend_angle.to_radians();
            if is_tied && moves && wants_to_move && is_sharp && motion.speed < SLOWEST {
                motion = Motion { direction: course.to.direction, speed: SLOWEST };
            }
        }

        let angles = match course.look {
            Look::AsBefore => Vec3::new(0.0, 0.0, body.angles.z),
            Look::Ahead if motion.speed >= SLOWEST => motion.direction,
            Look::Ahead => body.angles,
            Look::Turning | Look::BeforeWalking => {
                let target = if is_tied { facing.z } else { course.to.direction.z };
                let turn = turn_by(last.turn.z, wrapped(target - body.angles.z), limits, plan.seconds);
                let angles = Vec3::new(0.0, 0.0, turn * plan.seconds + body.angles.z);
                if !is_tied {
                    motion.direction = angles;
                }
                angles
            }
        };
        if body.medium == Medium::Open {
            rise(&mut motion, [from, wanted], limits.acceleration * plan.seconds);
        }
        (motion, angles)
    }
}

/// What came of looking for an animation.
#[derive(Clone, Copy, Debug, Default)]
struct Chosen {
    /// What it was looked for.
    transition: Transition,
    /// Whether one was found.
    is_played: bool,
}

/// How somebody turns their body in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// They look where they looked before.
    AsBefore,
    /// They look where they go.
    Ahead,
    /// They turn while they walk.
    Turning,
    /// They turn at a place, and walk once that is done.
    BeforeWalking,
}

/// From which motion to which one somebody gets. Both are level.
#[derive(Clone, Copy, Debug)]
struct Course {
    from: Motion,
    to: Motion,
    look: Look,
}

/// For somebody who looks where they go. They have to turn for that, so they stop if they go aside or begin elsewhere.
fn free(
    [mut from, mut to]: [Motion; 2],
    moment: &Moment<'_>,
    whole: Motion,
    (tolerance, was_turning): (f32, bool),
) -> Course {
    let Moment { plan, body, .. } = *moment;
    let [moves, wants_to_move] = [from, to].map(|motion| motion.speed >= SLOWEST);
    if moves && wrapped(whole.direction.z - body.angles.z).abs() > tolerance {
        return Course { from, to: Motion { direction: whole.direction, speed: 0.0 }, look: Look::AsBefore };
    }
    let heading = if moves { whole.direction.z } else { body.angles.z };
    let turn = wrapped(to.direction.z - heading).abs();
    if moves {
        if !wants_to_move && turn > tolerance {
            to.direction = from.direction;
        }
        return Course { from, to, look: Look::Ahead };
    }
    // Who has begun to turn at a place goes on until they look there.
    if turn > if wants_to_move && !was_turning { AHEAD } else { tolerance } {
        if whole.speed >= SLOWEST && is_steep(whole, body.medium, tolerance) {
            from.direction = Vec3::new(0.0, 0.0, body.angles.z);
        }
        return Course { from, to, look: Look::BeforeWalking };
    }
    if turn > tolerance {
        let gained = plan.limits.acceleration * plan.seconds;
        from.speed = if gained > SLOWEST { gained } else { SLOWEST };
    }
    Course { from, to, look: Look::Ahead }
}

/// For somebody who has to look at something, or cannot turn. Who can go sideways does so.
fn tied([mut from, to]: [Motion; 2], moment: &Moment<'_>, tolerance: f32) -> Course {
    let Moment { body, facing, .. } = *moment;
    let moves = from.speed >= SLOWEST;
    if can_strafe(&body.speeds) {
        if !moves {
            from.direction = to.direction;
        }
        return Course { from, to, look: Look::Turning };
    }
    let is_beside = |heading: f32| wrapped(heading - body.angles.z).abs() > tolerance;
    if !is_beside(facing.z) || !is_beside(PI + to.direction.z) {
        return Course { from, to, look: Look::Turning };
    }
    if moves {
        Course { from, to: Motion { direction: from.direction, speed: 0.0 }, look: Look::AsBefore }
    } else {
        Course { from, to, look: Look::BeforeWalking }
    }
}

/// Whether somebody goes straight up or down, who can.
fn is_steep(motion: Motion, medium: Medium, tolerance: f32) -> bool {
    medium == Medium::Open && FRAC_PI_2 - motion.direction.x.abs() < tolerance
}

/// The level part of a motion.
fn level_motion(motion: Motion, medium: Medium, tolerance: f32) -> Motion {
    let speed = if is_steep(motion, medium, tolerance) { 0.0 } else { level_length(motion.velocity()) };
    Motion { direction: Vec3::new(0.0, 0.0, motion.direction.z), speed }
}

/// Adds to a level motion how somebody goes up or down, which changes by no more than `most`.
fn rise(motion: &mut Motion, [from, wanted]: [Motion; 2], most: f32) {
    let now = from.velocity().z;
    let rise = within(wanted.velocity().z - now, most) + now;
    let speed = rise.abs();
    if speed < SLOWEST {
        return;
    }
    motion.speed = (speed * speed + motion.speed * motion.speed).sqrt();
    let slope = between(speed / motion.speed, 0.0, 1.0).asin();
    motion.direction.x = slope * if rise > 0.0 { -1.0 } else { 1.0 };
}

/// Whether somebody who wants to go at a speed has to have the speed of what comes next from now on.
fn has_to_adjust(speed: f32, next: Ahead, last_speed: f32, plan: &Plan) -> bool {
    if next.distance <= 0.0 && next.speed < SLOWEST {
        return true;
    }
    let wanted = if !next.is_soft && next.speed < SLOWEST { SLOWEST } else { next.speed };
    let left = next.distance - speed * plan.seconds;
    let left = if left > 0.0 { left } else { 0.0 };
    let Limits { acceleration, deceleration, .. } = plan.limits;
    let acceleration = if next.speed > last_speed { acceleration } else { deceleration };
    speed::before(speed, wanted, left, acceleration)
        .is_some_and(|possible| speed > wanted && speed > possible || speed < wanted && speed < possible)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::walk::{
        angles::direction,
        fixtures::{OneAnimation, body},
    };

    const FRAME: f32 = 1.0 / 60.0;

    /// Goes north at a speed.
    fn plan(speed: f32) -> Plan {
        let turn = Vec3::splat(3.0);
        let limits = Limits { acceleration: 600.0, deceleration: 600.0, turn, turn_acceleration: 20.0 };
        Plan { motion: Motion { direction: Vec3::ZERO, speed }, limits, seconds: FRAME, ..Plan::default() }
    }

    fn next(steering: &mut Steering, plan: &Plan, body: &mut Body, animations: &mut OneAnimation) -> Step {
        let freedom = Freedom { moves_freely: !animations.plays, turns_freely: false };
        let surroundings = Surroundings { animations, freedom, path: None, errand: None, last: None };
        let mut step = Step::default();
        steering.next(plan, body, surroundings, &Settings::default(), &mut step);
        body.angles += step.turn * FRAME;
        body.position += direction(body.angles + step.motion.direction) * step.motion.speed * FRAME;
        (body.motion, body.turn) = (step.motion, step.turn);
        step
    }

    #[test]
    fn who_cannot_strafe_turns_before_they_walk() {
        let (mut steering, mut body, mut animations) = (Steering::default(), body(), OneAnimation::default());
        body.speeds[..2].fill([0.0; 4]);
        body.angles.z = PI - 0.1;
        next(&mut steering, &plan(100.0), &mut body, &mut animations);
        assert!(steering.turned_in_place && body.motion.speed < SLOWEST, "{body:?}");
        for _ in 0..180 {
            next(&mut steering, &plan(100.0), &mut body, &mut animations);
        }
        assert!(!steering.turned_in_place && wrapped(body.angles.z).abs() < 0.02, "{body:?}");
        assert!((body.motion.speed - 100.0).abs() < 1e-3 && body.position.y > 100.0, "{body:?}");
    }

    #[test]
    fn people_stop_at_their_goal() {
        let (mut steering, mut body, mut animations) = (Steering::default(), body(), OneAnimation::default());
        body.motion.speed = 300.0;
        let mut adjusted = false;
        for _ in 0..240 {
            let distance = 400.0 - body.position.y;
            let goal = Some(Ahead { distance, speed: 0.0, is_soft: false });
            next(&mut steering, &Plan { goal, ..plan(300.0) }, &mut body, &mut animations);
            adjusted |= steering.state == State::Adjusts;
        }
        assert!(adjusted && (body.position.y - 400.0).abs() < 10.0, "{body:?}");
    }

    #[test]
    fn an_animation_starts_somebody() {
        let (mut steering, mut body) = (Steering::default(), body());
        let mut animations = OneAnimation::for_starting();
        assert_eq!(next(&mut steering, &plan(300.0), &mut body, &mut animations), Step::default());
        assert_eq!((steering.state, animations.waits), (State::Waits, true));
        (animations.waits, animations.plays) = (false, true);
        next(&mut steering, &plan(300.0), &mut body, &mut animations);
        assert_eq!(steering.state, State::Animated);
        // It ends, and they go on as fast as it led them.
        animations.plays = false;
        body.motion.speed = 300.0;
        let step = next(&mut steering, &plan(300.0), &mut body, &mut animations);
        assert_eq!((steering.state, step.motion.speed, animations.asked.len()), (State::Steers, 300.0, 1));
    }

    #[test]
    fn somebody_goes_on_after_others_moved_them() {
        let mut animations = OneAnimation::default();
        let resumed = |state, moves_freely: bool, animations: &mut OneAnimation| {
            let mut steering = Steering { state, turned_in_place: true, ..Steering::default() };
            steering.resume(moves_freely, animations, &body());
            assert!(!steering.turned_in_place);
            steering.state
        };
        assert_eq!(resumed(State::Turns, true, &mut animations), State::Steers);
        assert_eq!(resumed(State::Turns, false, &mut animations), State::Turns);
        assert_eq!(resumed(State::Stops, false, &mut animations), State::Adjusts);
        assert_eq!(resumed(State::Waits, false, &mut animations), State::Animated);
        animations.waits = true;
        assert_eq!(resumed(State::Waits, true, &mut animations), State::Waits);
    }
}
