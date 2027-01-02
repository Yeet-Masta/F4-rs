//! Which animation fits, when somebody begins to walk, turns, or changes their speed.
//!
//! The plugins say which animations are possible for a [`Request`]. Here the best of them is chosen: one that ends about
//! as fast and in about the direction that somebody wants, on their path, and not beyond their goal. What is still wrong
//! then becomes a [`Correction`].

use f4_core::{
    maths::{self, AngleOrder, rotation::from_angles},
    settings::settings,
};
use glam::Vec3;

use super::{
    Ahead, Body,
    angles::{self, all_wrapped, length, wrapped},
    correction::{Correction, CorrectionSettings, Goal, Movement, heading_rotation},
    speed::{self, Change, SLOWEST, SLOWEST_TURN, fastest_turn, pace, through_curve},
    transitions::{AHEAD, Purpose, Request, Wanted},
};

settings! {
    /// What makes an animation fit.
    pub struct ChoiceSettings {
        /// How far it can turn somebody too far or not far enough, as part of its own turn. 15 degrees are always possible.
        turn_tolerance: f32 = Ini("fMaxPercentDesiredOrientationAngleToTween:Pathfinding", 1.0),
        /// How much somebody can want to be faster or slower at its end, as part of its own speed.
        end_speed_tolerance: f32 = Ini("fMaxAcceptablePercentDesiredSpeed:Pathfinding", 2.0),
        /// How much faster or slower somebody can be at its start, as part of its own speed.
        start_speed_tolerance: f32 = Ini("fMaxAcceptablePercentStartSpeed:Pathfinding", 2.0),
        /// How much a wrong direction counts.
        direction_weight: f32 = Ini("fWeightOfMovementAnglePercentageToTies:Pathfinding", 0.3),
        /// How much a wrong turn counts.
        turn_weight: f32 = Ini("fWeightOfOrientationPercentageToTies:Pathfinding", 0.5),
        /// How much a wrong speed counts, at the start and at the end.
        speed_weight: f32 = Ini("fWeightOfSpeedPercentageToTies:Pathfinding", 0.2),
        /// What it counts to turn the long way around.
        wrong_way: f32 = Ini("fWrongRotationalDirectionAdditiveToTies:Pathfinding", 0.2),
        /// The square of how far from the path an animation can end, before somebody looks at the path instead of along it.
        near_path_squared: f32 = Ini("fMaxOffsetFromPathToIgnoreSqr:Pathfinding", 400.0),
        /// How many times longer than the animation the path can be to where the animation ends.
        detour: f32 = Ini("fPathToAnimLengthMaxMultiplier:Pathfinding", 2.0),
    }
}

/// An animation that could play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate<A> {
    /// Which one it is.
    pub animation: A,
    /// How it moves somebody.
    pub movement: Movement,
    /// How fast it turns in the middle.
    pub average_turn: Vec3,
    /// From where on somebody turns freely although it still plays, if the animation says so.
    pub release: Option<Release>,
    /// When a foot comes down: the left one, the right one, and both for the second time. In seconds.
    pub steps: [Option<f32>; 4],
}

/// When an animation lets somebody turn by themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Release {
    /// How far it has moved them by then.
    pub translation: Vec3,
    /// How fast they are.
    pub velocity: Vec3,
    /// How fast they turn.
    pub turn: Vec3,
}

/// A place on a path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PathPlace {
    /// Where it is.
    pub position: Vec3,
    /// Where the path leads from there. It can have any length, and is 0 if it is not known.
    pub direction: Vec3,
}

/// When somebody who follows a path turns without walking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TurnInPlace {
    /// Before they begin to walk.
    BeforePath,
    /// On the way.
    OnPath,
    /// After they arrived.
    AfterPath,
    /// While they have no path, to look at something.
    WithoutPath,
}

/// The path that somebody follows, as far as it matters for how they move. Distances are from where they are on it.
pub trait Path {
    /// Where the path leads now.
    fn direction(&self) -> Option<Vec3>;

    /// The place after a distance, if the path is that long.
    fn after(&self, distance: f32) -> Option<PathPlace>;

    /// The place that is closest to a position, and how far it is along the path until there.
    fn closest(&self, position: Vec3) -> Option<(PathPlace, f32)>;

    /// Whether somebody turns at a place now, and when.
    fn turn_in_place(&self) -> Option<TurnInPlace>;

    /// Where somebody has to go to follow the path once they are at a place after this distance. That is 0 if it is not
    /// known, and there is nothing if there is no such place.
    fn direction_after(&self, distance: f32) -> Option<Vec3>;
}

/// The animations of somebody that can move them.
pub trait Animations {
    /// What tells one from the others.
    type Animation: Copy;

    /// Those that could play now for a request, in the order in which the plugins have them.
    fn candidates(&mut self, request: &Request) -> Vec<Candidate<Self::Animation>>;

    /// Plays one of them, and corrects where it leads.
    fn play(&mut self, animation: Self::Animation, correction: Correction);

    /// Forgets the one that was to play.
    fn forget(&mut self);

    /// Whether one is to play that is not loaded yet.
    fn is_waiting(&self) -> bool;

    /// Whether one plays that somebody can leave when they want to walk elsewhere.
    fn is_playing(&self) -> bool;

    /// Ends the one that plays, and blends into the usual ones for some seconds.
    fn stop(&mut self, seconds: f32);
}

/// Which directions have to fit to the path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    /// Where somebody looks, as they can look ahead while they walk.
    Facing,
    /// Where they go.
    Motion,
}

/// The candidates for a request, and what is known about who asks.
struct Judge<'a> {
    request: &'a Request,
    body: &'a Body,
    /// How far it is to the goal. Without a path, there is no goal.
    distance: f32,
    path: Option<(&'a dyn Path, Check)>,
    settings: &'a ChoiceSettings,
}

/// Shorter ways do not count.
const SHORTEST: f32 = 10.0;

impl Judge<'_> {
    /// The best candidate, if any fits.
    fn best<'c, A>(&self, candidates: &'c [Candidate<A>]) -> Option<&'c Candidate<A>> {
        let scored = candidates.iter().filter_map(|candidate| Some((candidate, self.score(candidate)?)));
        // The first one of the same score wins.
        scored
            .fold(None, |best, (candidate, score)| match best {
                Some((_, lowest)) if score >= lowest => best,
                _ if score < f32::MAX => Some((candidate, score)),
                _ => best,
            })
            .map(|(candidate, _)| candidate)
    }

    /// How badly a candidate fits, in percent of what somebody wants. Nothing if it does not fit at all.
    fn score<A>(&self, candidate: &Candidate<A>) -> Option<f32> {
        /// How far somebody can go in another direction than they want: 45 degrees.
        const DIRECTION_TOLERANCE: f32 = std::f32::consts::FRAC_PI_4;
        /// The part of its way that an animation can go beyond the goal.
        const BEYOND_GOAL: f32 = 0.3;

        let Self { request, settings, .. } = *self;
        let movement = &candidate.movement;
        let turn = request.wanted.turned_by.z;
        let (current_speed, _) = speed_and_heading(request.velocity);
        let (start_speed, _) = speed_and_heading(movement.start_velocity);
        let (wanted_speed, wanted_heading) = speed_and_heading(request.wanted.velocity);
        let (end_speed, end_heading) = speed_and_heading(movement.end_velocity);
        let wanted_heading = wanted_heading.unwrap_or(0.0);
        let end_heading = end_heading.map_or(0.0, |heading| wrapped(heading - movement.rotation.z));

        let wrong_turn = wrapped(turn - movement.rotation.z).abs();
        let wrong_heading = wrapped(wanted_heading - end_heading).abs();
        let wrong_end = (wanted_speed - end_speed).abs();
        let wrong_start = (current_speed - start_speed).abs();
        let fits = wrong_turn <= at_least(movement.rotation.z.abs() * settings.turn_tolerance, AHEAD)
            && wrong_heading <= DIRECTION_TOLERANCE
            && wrong_end <= at_least(settings.end_speed_tolerance * end_speed, SLOWEST)
            && wrong_start <= at_least(settings.start_speed_tolerance * start_speed, SLOWEST);
        if !fits {
            return None;
        }

        let way = length(movement.translation);
        if way - at_least(way * BEYOND_GOAL, SHORTEST) > self.distance {
            return None;
        }
        if let Some((path, check)) = self.path
            && wanted_speed >= SLOWEST
            && !self.follows(path, check, candidate, way)
        {
            return None;
        }

        let percent = |wrong: f32, wanted: f32, least: f32| wrong / at_least(wanted.abs(), least) * 100.0;
        let heading = percent(wrong_heading, wanted_heading, SLOWEST_TURN);
        let turned = percent(wrong_turn, turn, SLOWEST_TURN);
        let end = percent(wrong_end, wanted_speed, SLOWEST);
        // Who stands has no speed that could be wrong, but all candidates are alike in that.
        let start = if current_speed >= SLOWEST { percent(wrong_start, current_speed, SLOWEST) } else { 100.0 };
        let long_way = if candidate.average_turn.z * turn >= 0.0 { 0.0 } else { settings.wrong_way } * 100.0;
        Some(
            settings.direction_weight * heading
                + settings.turn_weight * turned
                + settings.speed_weight * end
                + settings.speed_weight * start
                + long_way,
        )
    }

    /// Whether somebody can go on along the path after the candidate, which is as long as `way`.
    fn follows<A>(&self, path: &dyn Path, check: Check, candidate: &Candidate<A>, way: f32) -> bool {
        /// How far somebody can look or go beside the path: 5 degrees.
        const TOLERANCE: f32 = std::f32::consts::PI / 36.0;
        let until_release = candidate.release.map_or(way, |release| length(release.translation));
        let direction = if until_release <= SHORTEST {
            path.direction()
        } else {
            path.after(until_release).map(|place| place.direction)
        };
        let Some(direction) = direction else { return false };
        let Some(path_heading) = maths::heading(direction) else { return true };
        let heading = wrapped(path_heading - self.body.angles.z);
        let wanted = self.request.wanted;
        match check {
            Check::Facing if way > SHORTEST => self.can_stay_on(path, candidate, [until_release, way], path_heading),
            Check::Facing => wrapped(wanted.turned_by.z - heading).abs() <= TOLERANCE,
            Check::Motion => {
                maths::heading(wanted.velocity).is_none_or(|wanted| wrapped(wanted - heading).abs() <= TOLERANCE)
            }
        }
    }

    /// Whether the candidate is slow enough at its end for the next curve of the path, and before that for the curve after
    /// its release.
    fn can_stay_on<A>(
        &self,
        path: &dyn Path,
        candidate: &Candidate<A>,
        [until_release, way]: [f32; 2],
        release_heading: f32,
    ) -> bool {
        /// How fast somebody gets slower, as part of their running speed per second.
        const DECELERATION: f32 = 2.0;
        /// How fast somebody gets to their fastest turn, in parts of it per second.
        const TURN_ACCELERATION: f32 = 1.0;
        let speeds = &self.body.speeds;
        let turn_acceleration = speed::turn_acceleration(speeds, self.body.motion.speed, TURN_ACCELERATION);
        let is_slow_enough = |speed: f32, turn: Vec3, angle: f32, distance: f32| {
            let fastest = fastest_turn(speeds, pace(speeds, speed)).z;
            through_curve(turn.z, angle, distance, fastest, turn_acceleration).is_none_or(|fastest| fastest >= speed)
        };
        let heading_after = |distance| path.after(distance).and_then(|place| maths::heading(place.direction));

        let movement = &candidate.movement;
        let end_speed = length(movement.end_velocity);
        let Some(stop) = Change::to_stop(end_speed, speed::acceleration(speeds, DECELERATION)) else { return false };
        let mut heading = wrapped(self.body.angles.z + self.request.wanted.turned_by.z);
        if let Some(release) = candidate.release {
            let Some(end_heading) = heading_after(way) else { return false };
            let free = way - until_release;
            if free >= stop.distance {
                heading = end_heading;
                let angle = wrapped(end_heading - release_heading);
                if !is_slow_enough(length(release.velocity), release.turn, angle, free) {
                    return false;
                }
            }
        }
        if stop.distance + way > self.distance {
            return true;
        }
        heading_after(stop.distance + way)
            .is_none_or(|next| is_slow_enough(end_speed, movement.end_turn, wrapped(next - heading), stop.distance))
    }
}

/// The speed of a velocity, and its heading if it is fast enough to have one.
fn speed_and_heading(velocity: Vec3) -> (f32, Option<f32>) {
    let speed = velocity.length();
    // The original divides first. That changes the last bit of the heading.
    let heading = if speed >= SLOWEST { maths::heading(velocity / speed) } else { None };
    (speed, heading)
}

fn at_least(value: f32, least: f32) -> f32 {
    if value > least { value } else { least }
}

/// Plays the animation that fits best to change the speed or the direction. Gives whether there is one.
///
/// `must_face` says whether somebody has to look at something while they walk.
pub(super) fn play_transition<A: Animations>(
    animations: &mut A,
    request: &Request,
    body: &Body,
    settings: &ChoiceSettings,
) -> bool {
    let candidates = animations.candidates(request);
    let judge = Judge { request, body, distance: f32::MAX, path: None, settings };
    let Some(candidate) = judge.best(&candidates) else { return false };
    let rest = Leftover::new(request.wanted, body, &candidate.movement, request.wanted.velocity);
    animations.play(candidate.animation, rest.as_way(candidate.movement));
    true
}

/// Like [`play_transition`], for somebody who follows a path.
pub(super) fn play_transition_on_path<A: Animations>(
    animations: &mut A,
    request: &Request,
    body: &Body,
    (path, goal, deceleration): (&dyn Path, Ahead, f32),
    (settings, correction): (&ChoiceSettings, &CorrectionSettings),
) -> bool {
    let candidates = animations.candidates(request);
    let check = if body.must_face { Check::Motion } else { Check::Facing };
    let judge = Judge { request, body, distance: goal.distance, path: Some((path, check)), settings };
    let Some(candidate) = judge.best(&candidates) else { return false };
    let movement = candidate.movement;
    let way = length(movement.translation);
    if !can_slow_down(&movement, goal, way, deceleration, correction) {
        return false;
    }
    if way > SHORTEST && path.after(way).is_none() {
        return false;
    }
    // Who wants to stop turns, and goes on ahead.
    let wanted = request.wanted.velocity;
    let direction = if wanted.length_squared() >= SLOWEST * SLOWEST { wanted } else { Vec3::Y };
    let rest = Leftover::new(request.wanted, body, &movement, direction);
    let correction = if body.must_face { rest.as_goal(body, movement) } else { rest.as_way(movement) };
    animations.play(candidate.animation, correction);
    true
}

/// Whether somebody who is as fast as an animation at its end can be slow enough at their goal.
fn can_slow_down(
    movement: &Movement,
    goal: Ahead,
    way: f32,
    deceleration: f32,
    correction: &CorrectionSettings,
) -> bool {
    let speed = length(movement.end_velocity) * (1.0 - correction.speed_tolerance);
    speed::before(speed, goal.speed, goal.distance - way, deceleration).is_none_or(|fastest| fastest >= speed)
}

/// What an animation leaves to do.
struct Leftover {
    /// Where somebody still has to go in the world.
    translation: Vec3,
    /// How far they still have to turn.
    rotation: Vec3,
}

impl Leftover {
    /// Compares the animation with a way of the same length in a direction, seen from the body after the turn.
    fn new(wanted: Wanted, body: &Body, movement: &Movement, direction: Vec3) -> Self {
        let turned = all_wrapped(wanted.turned_by - movement.rotation);
        let direction = from_angles(AngleOrder::Zxy, movement.rotation) * direction;
        let way = direction.normalize_or_zero() * length(movement.translation);
        Self {
            translation: heading_rotation(body) * (way - movement.translation),
            rotation: Vec3::new(turned.x, 0.0, turned.z),
        }
    }

    fn as_way(&self, movement: Movement) -> Correction {
        Correction::By { translation: self.translation, rotation: self.rotation, movement }
    }

    /// Lets somebody get to where the animation leads by itself, and look at what they have to look at.
    fn as_goal(&self, body: &Body, movement: Movement) -> Correction {
        let position = heading_rotation(body) * movement.translation + body.position;
        let goal = Goal { position, angles: self.rotation, ..Goal::default() };
        Correction::ToGoal { goal, keeps_facing: true, movement }
    }
}

/// How somebody wants to begin a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// How fast they want to go.
    pub speed: f32,
    /// Where the path ends.
    pub goal: Ahead,
    /// How fast they get slower, in game units per second.
    pub deceleration: f32,
    /// Whether any animation is better than none.
    pub needs_any: bool,
    /// Whether it has to lead along the path. Otherwise nothing is corrected.
    pub is_corrected: bool,
}

/// Finds the animation with which somebody begins to follow a path, and what has to be corrected.
///
/// Call [`Animations::play`] with it once they begin.
pub fn path_start<A: Animations>(
    animations: &mut A,
    body: &Body,
    path: &dyn Path,
    start: &Start,
    settings: &ChoiceSettings,
    correction: &CorrectionSettings,
) -> Option<(Candidate<A::Animation>, Option<Correction>)> {
    let request = start_request(body, path, start.speed);
    let candidates = animations.candidates(&request);
    let candidate = *best_for_start(&candidates, body, path, start, settings, correction)?;
    if !start.is_corrected {
        return Some((candidate, None));
    }
    let correction = start_correction(&candidate.movement, body, path, start.goal.distance);
    if correction.is_none() {
        animations.forget();
    }
    Some((candidate, Some(correction?)))
}

fn start_request(body: &Body, path: &dyn Path, speed: f32) -> Request {
    let turned_by = path
        .closest(body.position)
        .map_or(Vec3::ZERO, |(place, _)| Vec3::new(0.0, 0.0, angles::heading(place.direction) - body.angles.z));
    Request {
        purpose: Purpose::PathStart,
        velocity: angles::direction(body.motion.direction) * body.motion.speed,
        turn: body.turn,
        wanted: Wanted { velocity: Vec3::new(0.0, speed, 0.0), turned_by, ..Wanted::default() },
        speeds: [[0.0; 4]; 7],
        is_quick_turn: false,
    }
}

/// The candidate that ends closest to the path, and of those the one that turns best.
fn best_for_start<'c, A>(
    candidates: &'c [Candidate<A>],
    body: &Body,
    path: &dyn Path,
    start: &Start,
    settings: &ChoiceSettings,
    correction: &CorrectionSettings,
) -> Option<&'c Candidate<A>> {
    /// How far an animation can turn the wrong way: 15 degrees.
    const TURN_TOLERANCE: f32 = AHEAD;
    let rotation = from_angles(AngleOrder::Zxy, body.angles);
    let fits = candidates.iter().filter_map(|candidate| {
        let movement = &candidate.movement;
        let end = rotation * movement.translation + body.position;
        let (place, distance_on_path) = path.closest(end)?;

        let to_path = place.position - body.position;
        let is_far = to_path.y * to_path.y + to_path.x * to_path.x > settings.near_path_squared;
        let heading = maths::heading(to_path).filter(|_| is_far).or_else(|| maths::heading(place.direction));
        let turn = heading.map_or(0.0, |heading| wrapped(heading - body.angles.z));
        let animated = candidate.average_turn.z;
        if animated * turn < 0.0 && (animated * movement.duration - turn).abs() >= TURN_TOLERANCE {
            return None;
        }

        let way = length(movement.translation);
        let speed_squared = movement.end_velocity.length_squared();
        let slower = 1.0 - correction.speed_tolerance;
        let fastest = speed::after(start.goal.speed, start.goal.distance - way, start.deceleration).unwrap_or(f32::MAX);
        if speed_squared >= SLOWEST && fastest * fastest <= speed_squared * slower * slower {
            return None;
        }
        if way >= SHORTEST && distance_on_path >= settings.detour * way {
            return None;
        }
        let beside = place.position - end;
        Some((candidate, [beside.y * beside.y + beside.x * beside.x, (turn - movement.rotation.z).abs()]))
    });
    let best = fits.fold(None, |best: Option<(_, [f32; 2])>, fit| match best {
        Some((_, [beside, turn])) if !(fit.1[0] < beside || fit.1[0] == beside && fit.1[1] < turn) => best,
        _ => Some(fit),
    });
    best.map(|(candidate, _)| candidate).or_else(|| candidates.first().filter(|_| start.needs_any))
}

/// Turns somebody to the path at the end of an animation that begins it. Nothing if it is longer than the path.
fn start_correction(movement: &Movement, body: &Body, path: &dyn Path, distance: f32) -> Option<Correction> {
    /// The square of the shortest direction that counts: a tenth of a game unit.
    const SHORTEST: f32 = 0.01;
    let way = length(movement.translation);
    if way > distance {
        return None;
    }
    let direction = path.after(way)?.direction;
    let heading = body.angles.z;
    let level = direction.y * direction.y + direction.x * direction.x;
    let wanted = if level > SHORTEST { angles::heading(direction) } else { heading };
    let rotation = Vec3::new(0.0, 0.0, wanted - heading - movement.rotation.z);
    Some(Correction::By { translation: Vec3::ZERO, rotation, movement: *movement })
}
