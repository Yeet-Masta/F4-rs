//! What an animation does not get right by itself.
//!
//! An animation that moves somebody goes its own way, which rarely ends exactly where it should. A [`Correction`] says
//! what should come of it, and a [`Course`] is what has to be added to the animation for that. Then [`Glide`] adds it
//! evenly, and [`Approach`] looks in each frame how far it still is.

use f4_core::{
    maths::{self, AngleOrder, rotation::from_angles},
    settings::settings,
};
use glam::{Mat3, Vec3};

use super::{
    Body,
    angles::{all_wrapped, direction_from_body},
    saved::{Archive, Saved},
    smoothing::limited,
    speed::SLOWEST_TURN,
};

settings! {
    /// How much an animation may differ from what somebody does.
    pub struct CorrectionSettings {
        /// By which part of an animation's speed somebody can be faster or slower without standing out.
        speed_tolerance: f32 = Ini("fTweeningMaxPercentSpeedDelta:Pathfinding", 0.2),
        /// Whether [`Approach`] goes on correcting until the animation ends.
        corrects_until_end: bool = Ini("bContinueTweeingAfterTweenerEnd:Pathfinding", true),
    }
}

/// From when to when something happens in an animation, in seconds from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Window {
    /// When it begins.
    pub start: f32,
    /// When it ends.
    pub end: f32,
}

/// How an animation moves somebody, seen from where they stood at its start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Movement {
    /// How far it moves them.
    pub translation: Vec3,
    /// How far it turns them.
    pub rotation: Vec3,
    /// How fast it is at the start.
    pub start_velocity: Vec3,
    /// How fast it is at the end.
    pub end_velocity: Vec3,
    /// How fast it turns at the start.
    pub start_turn: Vec3,
    /// How fast it turns at the end.
    pub end_turn: Vec3,
    /// How long it takes, in seconds.
    pub duration: f32,
    /// When the way can be corrected.
    pub window: Window,
    /// When the turn can be corrected.
    pub turn_window: Window,
}

/// Where somebody has to be after an animation, and how they move there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Goal {
    /// The place in the world.
    pub position: Vec3,
    /// How they have to stand.
    pub angles: Vec3,
    /// How fast they have to go.
    pub velocity: Vec3,
    /// How fast they have to turn.
    pub turn: Vec3,
}

/// What should come of an animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Correction {
    /// Somebody gets to a place.
    ToGoal {
        /// The place.
        goal: Goal,
        /// Whether they look at what they have to look at meanwhile, also if that moves.
        keeps_facing: bool,
        /// How the animation moves them.
        movement: Movement,
    },
    /// Somebody gets further than the animation leads.
    By {
        /// How much further in the world.
        translation: Vec3,
        /// How much further they turn.
        rotation: Vec3,
        /// How the animation moves them.
        movement: Movement,
    },
}

/// What has to be added to an animation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Course {
    /// Where somebody is in the end.
    pub position: Vec3,
    /// How they stand in the end.
    pub angles: Vec3,
    /// How far they have to go besides the animation.
    pub translation: Vec3,
    /// How far they have to turn besides the animation.
    pub rotation: Vec3,
    /// How much faster than the animation they are at its start.
    pub start_velocity: Vec3,
    /// How much faster they have to be at its end.
    pub end_velocity: Vec3,
    /// How much faster they turn at its start.
    pub start_turn: Vec3,
    /// How much faster they have to turn at its end.
    pub end_turn: Vec3,
    /// When they can get there.
    pub window: Window,
    /// When they can turn there.
    pub turn_window: Window,
    /// How long the animation takes.
    pub duration: f32,
}

impl Correction {
    /// Sets where somebody has to get, if this leads to a place. Gives whether it does.
    pub fn set_goal(&mut self, position: Vec3) -> bool {
        match self {
            Self::ToGoal { goal, .. } => {
                goal.position = position;
                true
            }
            Self::By { .. } => false,
        }
    }

    /// What has to be added to the animation for somebody who begins it now.
    pub fn course(&self, body: &Body, settings: &CorrectionSettings) -> Course {
        let turned = heading_rotation(body);
        match *self {
            Self::ToGoal { goal, movement, .. } => {
                let now = direction_from_body(body.angles, body.motion.direction, true) * body.motion.speed;
                let [start, end] = [movement.start_velocity, movement.end_velocity];
                let excess = |velocity: Vec3, animated: Vec3| {
                    let animated_there = turned * animated;
                    let tolerance = settings.speed_tolerance * animated.length();
                    adapted(velocity, animated.length(), animated_there, tolerance) - animated_there
                };
                Course {
                    position: goal.position,
                    angles: goal.angles,
                    translation: goal.position - (turned * movement.translation + body.position),
                    rotation: all_wrapped(goal.angles - (body.angles + movement.rotation)),
                    start_velocity: excess(now, start),
                    end_velocity: excess(goal.velocity, end),
                    start_turn: body.turn - movement.start_turn,
                    end_turn: goal.turn - movement.end_turn,
                    window: movement.window,
                    turn_window: movement.turn_window,
                    duration: movement.duration,
                }
            }
            Self::By { translation, rotation, movement } => Course {
                position: translation + (body.position + turned * movement.translation),
                angles: body.angles + movement.rotation + rotation,
                translation,
                rotation: all_wrapped(rotation),
                window: movement.window,
                turn_window: movement.turn_window,
                duration: movement.duration,
                ..Course::default()
            },
        }
    }
}

/// A velocity that has the speed of the animation if it differs too much. What hardly moves goes as the animation does.
fn adapted(velocity: Vec3, speed: f32, animated: Vec3, tolerance: f32) -> Vec3 {
    const SLOWEST: f32 = 0.1;
    let now = velocity.length();
    if (now - speed).abs() <= tolerance {
        velocity
    } else if now > SLOWEST {
        velocity * (speed / now)
    } else {
        animated
    }
}

/// The rotation from what somebody sees to the world. How far they look up or lean does not count.
pub(super) fn heading_rotation(body: &Body) -> Mat3 {
    from_angles(AngleOrder::Zxy, Vec3::new(0.0, 0.0, body.angles.z))
}

/// How far somebody gets in a frame besides their animation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Nudge {
    /// How far they go.
    pub translation: Vec3,
    /// How far they turn.
    pub rotation: Vec3,
}

/// Adds a fixed way to an animation, on a smooth curve.
///
/// The curve begins and ends with the speeds of the [`Course`]. What somebody has to go besides is spread over its time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glide {
    way: Curve,
    turn: Curve,
    /// How long the animation has been playing.
    seconds: f32,
    duration: f32,
}

/// A way with a speed at its start and its end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Curve {
    /// The speed that leads to its end in time.
    average: Vec3,
    start: Vec3,
    end: Vec3,
    window: Window,
}

impl Curve {
    /// The curve over a way, if there is time for it. After its end, one goes on with the speed `end` until the animation
    /// ends after `duration`. If that is below `slowest`, one stops.
    fn new(way: Vec3, [start, end]: [Vec3; 2], window: Window, duration: f32, slowest: f32) -> Option<Self> {
        let seconds = window.end - window.start;
        (seconds > 0.0).then(|| Self {
            average: (way - end * (duration - window.end)) * (1.0 / seconds),
            start,
            end: if end.length_squared() < slowest * slowest { Vec3::ZERO } else { end },
            window,
        })
    }

    /// The speed after some seconds.
    fn speed(&self, seconds: f32) -> Vec3 {
        let Window { start, end } = self.window;
        if seconds < start {
            Vec3::ZERO
        } else if seconds < end {
            let part = (seconds - start) / (end - start);
            hermite_speed(self.average, self.start, self.end, part)
        } else {
            self.end
        }
    }
}

/// The speed at a part of a curve that leads to `way`, with the speeds that it begins and ends with.
fn hermite_speed(way: Vec3, start: Vec3, end: Vec3, part: f32) -> Vec3 {
    let cubic = way * -2.0 + start + end;
    let square = way * 3.0 + start * -2.0 + end * -1.0;
    (cubic * 3.0 * part + square * 2.0) * part + start
}

impl Glide {
    /// Begins with an animation.
    pub fn new(course: &Course) -> Self {
        const SLOWEST: f32 = 0.1;
        let Course { window, turn_window, duration, .. } = *course;
        let way =
            Curve::new(course.translation, [course.start_velocity, course.end_velocity], window, duration, SLOWEST);
        let turns = [course.start_turn, course.end_turn];
        let turn = Curve::new(course.rotation, turns, turn_window, duration, SLOWEST_TURN);
        let has_any = way.is_some() || turn.is_some();
        Self {
            way: way.unwrap_or_default(),
            turn: turn.unwrap_or_default(),
            seconds: 0.0,
            duration: if has_any { duration } else { 0.0 },
        }
    }

    /// What happens in the next frame.
    pub fn next(&mut self, seconds: f32) -> Nudge {
        let now = self.seconds;
        self.seconds += seconds;
        Nudge { translation: self.way.speed(now) * seconds, rotation: self.turn.speed(now) * seconds }
    }

    /// Whether it corrects anything at this time.
    pub fn is_active(&self) -> bool {
        let start = lower(self.way.window.start, self.turn.window.start);
        (start..higher(self.way.window.end, self.turn.window.end)).contains(&self.seconds)
    }

    /// How many seconds are left until it is done.
    pub fn seconds_left(&self) -> f32 {
        higher(higher(self.way.window.end, self.turn.window.end) - self.seconds, 0.0)
    }
}

/// Leads somebody to a place, however far they got by then.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Approach {
    /// Whether somebody has to look at something meanwhile. Then call [`Self::face`] before each frame.
    pub keeps_facing: bool,
    goal: Goal,
    window: Window,
    turn_window: Window,
    duration: f32,
    /// How long the animation has been playing.
    seconds: f32,
    /// Where somebody was in the last frame, and how they stood. Only saves have it.
    last: [Vec3; 2],
}

/// What an animation still does by itself until it ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rest {
    /// How far it moves somebody in the world.
    pub translation: Vec3,
    /// How far it turns them.
    pub rotation: Vec3,
}

impl Approach {
    /// Begins with an animation.
    pub fn new(course: &Course, keeps_facing: bool, body: &Body) -> Self {
        let Course { position, angles, end_velocity, end_turn, window, turn_window, duration, .. } = *course;
        let goal = Goal { position, angles, velocity: end_velocity, turn: end_turn };
        let last = [body.position, body.angles];
        Self { keeps_facing, goal, window, turn_window, duration, seconds: 0.0, last }
    }

    /// Changes how somebody has to stand in the end, as what they have to look at can move.
    pub fn face(&mut self, angles: Vec3) {
        self.goal.angles = angles;
    }

    /// How long the animation will still play, in seconds. Work out the [`Rest`] with it.
    pub fn until_end(&self) -> f32 {
        self.duration - self.seconds
    }

    /// What happens in the next frame.
    pub fn next(&mut self, body: &Body, rest: Rest, seconds: f32, settings: &CorrectionSettings) -> Nudge {
        /// Nobody is pushed faster than this, in game units per second.
        const FASTEST: f32 = 500.0;
        /// Nobody is turned faster than once around in a second.
        const FASTEST_TURN: f32 = std::f32::consts::TAU;
        let way = self.goal.position - body.position - rest.translation;
        let turn = self.goal.angles - body.angles - rest.rotation;
        let velocity = self.velocity(way, seconds, settings);
        let turn = self.turn(turn, seconds, settings);
        self.seconds += seconds;
        self.last = [body.position, body.angles];

        let speed = velocity.length();
        let direction = maths::direction(velocity);
        let velocity = direction * if speed > FASTEST { FASTEST } else { speed };
        Nudge { translation: velocity * seconds, rotation: limited(turn, Vec3::splat(FASTEST_TURN)) * seconds }
    }

    fn velocity(&self, way: Vec3, seconds: f32, settings: &CorrectionSettings) -> Vec3 {
        // The original counts from the beginning of the turn here too.
        let elapsed = self.seconds - self.turn_window.start;
        match self.stage(self.window, elapsed, seconds, settings) {
            Stage::Outside => Vec3::ZERO,
            Stage::Inside(is_late) => {
                let rest = way - self.goal.velocity * (self.duration - self.window.end);
                let left = if is_late { seconds } else { higher(self.window.end - self.seconds, seconds) };
                rest * (1.0 / left)
            }
            Stage::After => (way - self.goal.velocity * self.until_end()) * (1.0 / seconds),
        }
    }

    fn turn(&self, turn: Vec3, seconds: f32, settings: &CorrectionSettings) -> Vec3 {
        let elapsed = self.seconds - self.turn_window.start;
        match self.stage(self.turn_window, elapsed, seconds, settings) {
            Stage::Outside => Vec3::ZERO,
            Stage::Inside(_) => {
                let rest = turn - self.goal.turn * (self.duration - self.turn_window.end);
                let length = 1.0 / (self.turn_window.end - self.turn_window.start);
                let is_late = (elapsed - seconds) * length >= 1.0;
                // The original looks at the end of the way here, and not at that of the turn.
                let left = if is_late { seconds } else { higher(self.window.end - self.seconds, seconds) };
                all_wrapped(rest) * (1.0 / left)
            }
            Stage::After => {
                let left = self.until_end();
                all_wrapped(turn - self.goal.turn * left) * (1.0 / higher(left, seconds))
            }
        }
    }

    /// Where the animation is, for a window and the time that counts for it.
    fn stage(&self, window: Window, elapsed: f32, seconds: f32, settings: &CorrectionSettings) -> Stage {
        let length = window.end - window.start;
        if length > 0.0 {
            if self.seconds < window.start {
                return Stage::Outside;
            }
            let per_second = 1.0 / length;
            if (elapsed - seconds) * per_second <= 1.0 {
                return Stage::Inside(elapsed * per_second >= 1.0);
            }
        }
        let plays = self.duration > 0.0 && self.duration >= self.seconds;
        if plays && settings.corrects_until_end { Stage::After } else { Stage::Outside }
    }

    /// Whether it corrects the way at this time.
    pub fn is_active(&self) -> bool {
        (self.window.start..self.window.end).contains(&self.seconds)
    }

    /// How many seconds are left until the way is corrected.
    pub fn seconds_left(&self) -> f32 {
        higher(self.window.end - self.seconds, 0.0)
    }
}

/// What an [`Approach`] does at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Nothing.
    Outside,
    /// It corrects, and all at once if this is the last moment for it.
    Inside(bool),
    /// It corrects what is still wrong until the animation ends.
    After,
}

impl Saved for Curve {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.average.visit(archive);
        self.start.visit(archive);
        self.end.visit(archive);
    }
}

impl Saved for Glide {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.way.visit(archive);
        self.turn.visit(archive);
        self.way.window.visit(archive);
        archive.number(&mut self.seconds);
        archive.number(&mut self.duration);
        self.turn.window.visit(archive);
    }
}

impl Saved for Approach {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.goal.position.visit(archive);
        self.goal.velocity.visit(archive);
        self.goal.angles.visit(archive);
        self.goal.turn.visit(archive);
        self.window.visit(archive);
        archive.number(&mut self.duration);
        archive.number(&mut self.seconds);
        self.last.iter_mut().for_each(|vector| vector.visit(archive));
        archive.flag(&mut self.keeps_facing);
        self.turn_window.visit(archive);
    }
}

fn lower(first: f32, second: f32) -> f32 {
    if first < second { first } else { second }
}

fn higher(first: f32, second: f32) -> f32 {
    if first > second { first } else { second }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use glam::Vec3;

    use super::*;
    use crate::walk::Motion;

    const FRAME: f32 = 1.0 / 256.0;

    /// Two seconds of 100 ahead. The first one can be corrected.
    fn movement() -> Movement {
        let window = Window { start: 0.0, end: 1.0 };
        let velocity = Vec3::Y * 50.0;
        Movement {
            translation: Vec3::Y * 100.0,
            start_velocity: velocity,
            end_velocity: velocity,
            duration: 2.0,
            window,
            turn_window: window,
            ..Movement::default()
        }
    }

    fn looks_east() -> Body {
        Body {
            position: Vec3::new(10.0, 0.0, 0.0),
            angles: Vec3::Z * FRAC_PI_2,
            motion: Motion { direction: Vec3::ZERO, speed: 50.0 },
            ..Body::default()
        }
    }

    #[test]
    fn what_is_missing_is_added() {
        let goal = Goal {
            position: Vec3::new(120.0, 5.0, 0.0),
            angles: Vec3::Z * 2.0,
            velocity: Vec3::X * 50.0,
            turn: Vec3::ZERO,
        };
        let mut correction = Correction::ToGoal { goal, keeps_facing: false, movement: movement() };
        let course = correction.course(&looks_east(), &CorrectionSettings::default());
        assert!(course.translation.abs_diff_eq(Vec3::new(10.0, 5.0, 0.0), 1e-4), "{course:?}");
        assert!((course.rotation.z - (2.0 - FRAC_PI_2)).abs() < 1e-6, "{course:?}");
        assert!(course.start_velocity.length() < 1e-4 && course.end_velocity.length() < 1e-4, "{course:?}");
        assert!(correction.set_goal(Vec3::ZERO));
        let mut further = Correction::By { translation: Vec3::X, rotation: Vec3::ZERO, movement: movement() };
        assert!(!further.set_goal(Vec3::ZERO));
    }

    #[test]
    fn a_glide_adds_all_of_it() {
        let further = Correction::By { translation: Vec3::X * 8.0, rotation: Vec3::Z * 0.5, movement: movement() };
        let mut glide = Glide::new(&further.course(&looks_east(), &CorrectionSettings::default()));
        let mut sum = Nudge::default();
        for _ in 0..512 {
            let Nudge { translation, rotation } = glide.next(FRAME);
            sum = Nudge { translation: sum.translation + translation, rotation: sum.rotation + rotation };
        }
        assert!((sum.translation.x - 8.0).abs() < 1e-3 && (sum.rotation.z - 0.5).abs() < 1e-3, "{sum:?}");
        assert!(!glide.is_active() && glide.seconds_left() == 0.0);
    }

    #[test]
    fn an_approach_ends_at_its_goal() {
        let goal = Goal { position: Vec3::new(130.0, 20.0, 0.0), angles: Vec3::Z, ..Goal::default() };
        let correction = Correction::ToGoal { goal, keeps_facing: false, movement: movement() };
        let settings = CorrectionSettings::default();
        let mut body = looks_east();
        let mut approach = Approach::new(&correction.course(&body, &settings), false, &body);
        for frame in 0..512_u16 {
            let animated = Vec3::X * 50.0 * FRAME;
            let rest = Rest { translation: Vec3::X * 50.0 * approach.until_end(), rotation: Vec3::ZERO };
            // Somebody gets pushed.
            let pushed = if frame == 100 { Vec3::Y * 3.0 } else { Vec3::ZERO };
            let nudge = approach.next(&body, rest, FRAME, &settings);
            body.position += nudge.translation + animated + pushed;
            body.angles += nudge.rotation;
        }
        assert!(body.position.abs_diff_eq(goal.position, 0.5), "{body:?}");
        assert!(body.angles.abs_diff_eq(goal.angles, 0.01), "{body:?}");
    }
}
