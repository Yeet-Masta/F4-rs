//! Where people get into furniture and onto mounts, and where they come out again.

use std::f32::consts::FRAC_PI_2;

use f4_core::{
    maths::{
        AngleOrder,
        rotation::{from_angles, from_axis, to_angles},
        transform::Transform,
    },
    settings::settings,
};
use f4_forms::activator::Marker;
use f4_navigation::walk::angles::wrapped;
use f4_world::furniture::{Passage, Place, Steps, Way};
use glam::{Mat3, Vec3};

use crate::packages::tree::live::Animation;

settings! {
    /// When somebody can walk into furniture without coming to a halt before.
    pub struct EntrySettings {
        /// How far away the animation has to begin at least, in game units.
        shortest_way: f32 = Ini("fFurnitureWalkingEntryMinAcceptableDistanceSq:Animation", 60.0),
        /// How far somebody goes who begins to walk until they are at full speed, in game units.
        start_walking: f32 = Ini("fApproximateDistanceToWalkSpeedFromStanding:Animation", 25.0),
    }
}

/// How somebody gets into a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WayIn {
    /// The animation. Nothing for a perch, on which one lands.
    pub animation: Option<Animation>,
    /// Where it begins.
    pub position: Vec3,
    /// Where they look there.
    pub heading: f32,
    /// The first step of it, if it can begin while they walk.
    pub step: Option<Step>,
}

/// A step at the start of an animation, to which those fit that were made before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// When the foot touches the ground, in seconds after the start.
    pub seconds: f32,
    /// Whether it is the left one.
    pub is_left: bool,
}

/// A place of furniture, and the way into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Approach {
    /// Which place it is.
    pub place: u32,
    /// The way.
    pub way_in: WayIn,
}

impl Approach {
    /// The way onto a perch. There is only one place, and whoever flies there lands.
    pub const PERCH: Self =
        Self { place: 0, way_in: WayIn { animation: None, position: Vec3::ZERO, heading: 0.0, step: None } };
}

impl Step {
    /// The first of the steps of an animation. If both feet are on the ground at once, the left one counts.
    fn first(steps: Steps) -> Option<Self> {
        let left = steps.left.map(|seconds| Self { seconds, is_left: true });
        let right = steps.right.map(|seconds| Self { seconds, is_left: false });
        match (left, right) {
            (Some(left), Some(right)) => Some(if right.seconds < left.seconds { right } else { left }),
            (left, right) => left.or(right),
        }
    }
}

/// Finds the best way into furniture for somebody who is at `from`: the nearest one that fits.
///
/// An animation with steps begins while they walk. It only fits if they have room to walk before it, and do not come from
/// the other side. One that does not fit is taken if nothing else is there. With `prefers_standing`, those with steps
/// are all second choice, and no step is noted.
///
/// `places` are those that somebody like them can use, and `is_free` says which of them nobody else has.
pub fn best_entry(
    places: &[Place<Animation>],
    from: Vec3,
    is_free: impl Fn(u32) -> bool,
    prefers_standing: bool,
    settings: &EntrySettings,
) -> Option<Approach> {
    let run_up = (settings.shortest_way + settings.start_walking).powi(2);
    // The best that fits, the best that somebody has to turn for, and the best with steps.
    let (mut fitting, mut turning, mut walking) = (None, None, None);
    for place in places {
        let marker = place.marker as u32;
        if !is_free(marker) {
            continue;
        }
        for entry in &place.entries {
            let way = entry.position - from;
            let distance = way.length_squared();
            let has_steps = entry.steps.left.is_some() || entry.steps.right.is_some();
            let has_to_turn = has_steps
                && (distance < run_up
                    || f4_core::maths::raw_heading(way).is_some_and(|heading| wrapped(heading - entry.heading).abs() > FRAC_PI_2));
            let is_second_choice = prefers_standing && has_steps;
            let candidate = (distance, marker, entry);
            if is_second_choice {
                keep_nearer(&mut walking, candidate);
            }
            if has_to_turn {
                keep_nearer(&mut turning, candidate);
            }
            if !is_second_choice && !has_to_turn {
                keep_nearer(&mut fitting, candidate);
            }
        }
    }
    let (_, place, entry) = fitting.or(turning).or(walking)?;
    let step = if prefers_standing { None } else { Step::first(entry.steps) };
    let way_in = WayIn { animation: Some(entry.idle), position: entry.position, heading: entry.heading, step };
    Some(Approach { place, way_in })
}

fn keep_nearer<T, U>(best: &mut Option<(f32, T, U)>, candidate: (f32, T, U)) {
    if best.as_ref().is_none_or(|(distance, ..)| candidate.0 < *distance) {
        *best = Some(candidate);
    }
}

/// How a mount stands, and how far from it people get on and off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stance {
    /// Where it is.
    pub position: Vec3,
    /// How it is turned: how far down it looks, how far it leans, and its heading. A mount that physics does not know
    /// neither looks down nor leans.
    pub angles: Vec3,
    /// From where people of its race get on, seen from the mount.
    pub offset_on: Vec3,
    /// Where they get off, in addition to that.
    pub offset_off: Vec3,
}

/// Where somebody gets on a mount with a back. An `offset` is added to the one of its race.
pub fn mount_point(mount: &Stance, offset: Vec3) -> Vec3 {
    mount.position + from_angles(AngleOrder::Zxy, mount.angles) * (offset + mount.offset_on)
}

/// From where and in which direction an animation into a seat begins. `seat` is where the seat is in the mount, and the
/// point is seen from there too.
pub fn seat_entry<I>(seat: &Transform, way: &Way<I>, scale: f32) -> (Vec3, f32) {
    let start = *seat * way_of(way, scale).inverse();
    (start.translation, to_angles(AngleOrder::Zxy, &start.rotation).z)
}

/// Where a marker of some furniture is, and how somebody is turned there.
pub(super) fn place_of(furniture: &Transform, marker: &Marker) -> (Vec3, Vec3) {
    let place = *furniture * upright(Vec3::from_array(marker.position), marker.heading);
    (place.translation, to_angles(AngleOrder::Zxy, &place.rotation))
}

fn upright(translation: Vec3, heading: f32) -> Transform {
    Transform { rotation: from_axis(Vec3::Z, heading), translation, scale: 1.0 }
}

/// Where an animation ends, seen from its start, for somebody of this size.
fn way_of<I>(way: &Way<I>, scale: f32) -> Transform {
    Transform { rotation: Mat3::from_quat(way.turn), translation: way.end * scale, scale: 1.0 }
}

/// Where somebody can be who has come out of furniture, and goes on from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exit {
    /// The position.
    pub position: Vec3,
    /// In which direction they walk already. Nothing if they stand there.
    pub heading: Option<f32>,
}

/// The ways out of furniture from which a path can begin.
#[derive(Clone, Debug, PartialEq)]
pub struct Exits {
    /// The first one.
    pub first: Exit,
    /// Whether the path really begins in the direction of the first one. It does not if that one was taken although it
    /// leads past the goal.
    pub goes_on: bool,
    /// All others.
    pub others: Vec<Exit>,
}

/// Somebody in furniture who wants to go somewhere.
#[derive(Clone, Copy, Debug)]
pub struct Leaver<'a> {
    /// The marker of their place.
    pub marker: &'a Marker,
    /// Where the furniture is.
    pub position: Vec3,
    /// How it is turned about the z axis.
    pub heading: f32,
    /// Whether they can go through walls on the way out.
    pub ignores_walls: bool,
    /// Their size.
    pub scale: f32,
    /// Where they are now.
    pub from: Vec3,
    /// Where they want to go.
    pub goal: Vec3,
    /// How near to that is near enough.
    pub goal_radius: f32,
}

/// Finds the ways out of furniture, each where its animation ends. Nothing if all are blocked: then a path begins where
/// they are, and they leave without one.
///
/// With `prefers_walking`, only those count after which they walk on, if there are any.
pub fn exits_for<I>(
    leaver: &Leaver<'_>,
    ways: &[Way<I>],
    prefers_walking: bool,
    mut is_blocked: impl FnMut(&Passage) -> bool,
) -> Option<Exits> {
    let walks = |way: &Way<I>| way.steps.left.is_some() || way.steps.right.is_some();
    let only_walking = prefers_walking && ways.iter().any(walks);
    let furniture = upright(leaver.position, leaver.heading);
    let place = furniture * upright(Vec3::from_array(leaver.marker.position), leaver.marker.heading);
    let to_goal = (leaver.goal - leaver.from).truncate().length_squared();

    let mut exits: Option<Exits> = None;
    let mut backup = None;
    for way in ways {
        let end = way_of(way, leaver.scale);
        let point = place * end;
        // Who would walk past the goal stands still first.
        let is_too_far = walks(way) && (end.translation.length() + leaver.goal_radius).powi(2) >= to_goal;
        if is_too_far && exits.is_some() {
            continue;
        }
        let passage = Passage { from: place.translation, to: point.translation, is_entry: false };
        if !leaver.ignores_walls && is_blocked(&passage) || only_walking && !walks(way) {
            continue;
        }
        let heading = walks(way).then(|| to_angles(AngleOrder::Zxy, &point.rotation).z);
        let exit = Exit { position: point.translation, heading };
        match &mut exits {
            Some(exits) => exits.others.push(exit),
            None if is_too_far => backup = Some(exit),
            None => exits = Some(Exits { first: exit, goes_on: heading.is_some(), others: Vec::new() }),
        }
    }
    let backup = backup.map(|first| Exits { first, goes_on: false, others: Vec::new() });
    match exits.or(backup) {
        None if only_walking => exits_for(leaver, ways, false, is_blocked),
        exits => exits,
    }
}
