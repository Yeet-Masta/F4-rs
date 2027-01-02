//! Procedures with which people spend time: they [sit and sleep](rest), [eat](meal), do something at an
//! [idle marker](idle_marker), or choose among all of that in a [sandbox].
//!
//! Each has a type for what is remembered of it, and a function `go_on` for a frame. What they have to know and what they
//! want done goes through one trait, [`Resident`]. Ways, the use of an object and strolls belong to others: these
//! procedures only keep what those remember, as the types `P`, `U` and `S` of their parameters.

pub mod idle_marker;
pub mod loading;
pub mod meal;
pub mod rest;
pub mod sandbox;
pub mod saves;
#[cfg(test)]
mod tests;

use f4_core::{
    formulas::activities::{DailyRoutine, Pastimes},
    random::Random,
    settings::settings,
};
use f4_forms::{Any, Link, furnishing::IdleMarker, idle::Idle, keyword::Keyword, package::PackageTarget};
use f4_navigation::PathPoint;
use f4_world::{
    ReferenceKey,
    furniture::{Entry, Place},
};
use glam::Vec3;

use super::{Outcome, behavior::Person};
use crate::{
    life::{Flight, Interacting},
    packages::{
        choose::Closeness,
        places::{Area, Kind, Nearness, Space, Surroundings},
    },
};

settings! {
    /// How near people come to what they use.
    pub struct Arrival {
        /// How near somebody has to come to a marker or to furniture.
        marker: f32 = Game("fAIMarkerDestinationRadius", 25.0),
        /// How exactly they turn at an idle marker, in degrees.
        marker_angle: f32 = Game("fIdleMarkerAngleTolerance", 1.0),
    }
}

/// All settings that decide how people spend time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Habits {
    /// How near they come to what they use.
    pub arrival: Arrival,
    /// How near is near, for places.
    pub nearness: Nearness,
    /// What they do in a sandbox.
    pub sandbox: sandbox::Preferences,
    /// When they sleep and eat.
    pub routine: DailyRoutine,
    /// How long they do one thing.
    pub pastimes: Pastimes,
}

/// Somebody who spends time somewhere: what they have to know, and what they do.
///
/// Times are in seconds on the clock of the AI, which stands still while the game is paused.
pub trait Resident: Person + Surroundings {
    /// A way that was asked for. Two are equal if they come from the same request.
    type Path: Clone + PartialEq;
    /// What is remembered while somebody uses an object.
    type Use;
    /// What is remembered while somebody strolls around.
    type Stroll;

    /// The person themselves.
    fn me(&self) -> ReferenceKey;
    /// The player.
    fn player(&self) -> ReferenceKey;
    /// How closely the game looks at the person. Nothing if it does not think for them at all.
    fn closeness(&self) -> Option<Closeness>;
    /// The time on the clock of the AI.
    fn now(&self) -> f32;
    /// The hour of the day.
    fn hour(&self) -> f32;
    /// How many midnights have passed since the game began.
    fn day(&self) -> u32;
    /// Whether the player sleeps or waits, so that hours pass at once.
    fn is_time_skipped(&self) -> bool;
    /// Decides what comes by chance.
    fn random(&mut self) -> &mut Random;

    /// How far they are in sitting or lying down.
    fn rest(&self) -> Posture;
    /// Whether they sit or sleep, or are about to, but not on a mount.
    fn is_resting(&self) -> bool;
    /// Whether somebody else sits or sleeps.
    fn does_rest(&self, other: ReferenceKey) -> bool;
    /// Whether an animation is about to lead them into furniture. Until it has, they cannot use anything else.
    fn is_entering_furniture(&self) -> bool;
    /// How they fly.
    fn flight(&self) -> Flight;
    /// Whether they can fly.
    fn can_fly(&self) -> bool;
    /// Whether they are somebody who flies and does not walk.
    fn always_flies(&self) -> bool;
    /// How high above the ground they float.
    fn float_height(&self) -> f32;
    /// Whether they speak, or want to greet somebody.
    fn is_talking(&self) -> bool;
    /// Whether they are paralyzed.
    fn is_paralyzed(&self) -> bool;
    /// Whether they wear power armor.
    fn wears_power_armor(&self) -> bool;

    /// The way that they have now.
    fn path(&self) -> Option<Self::Path>;
    /// What kind of way it is.
    fn path_kind(&self, path: &Self::Path) -> PathKind;
    /// Where a way leads.
    fn path_goal(&self, path: &Self::Path) -> (Vec3, Option<Space>);
    /// Where they go, if they know it.
    fn destination(&self) -> Option<Vec3>;
    /// Whether they are on a way.
    fn is_walking(&self) -> bool;
    /// Whether they wait until a way is found.
    fn waits_for_path(&self) -> bool;
    /// Whether they have come to the end of their way.
    fn has_arrived(&self) -> bool;
    /// Whether no way was found, or they could not go on.
    fn has_path_failed(&self) -> bool;
    /// Whether another way can be looked for in this frame. With `counts`, it is one of those that are allowed.
    fn allows_path(&mut self, counts: bool) -> bool;
    /// Counts a way that is looked for in this frame, whether it is allowed or not.
    fn count_path(&mut self);
    /// Goes somewhere.
    fn go(&mut self, walk: &Walk) -> Self::Path;
    /// Looks for a way without taking it. What comes of it is the [next answer](Self::next_answer) at some time.
    fn search(&mut self, walk: &Walk) -> Self::Path;
    /// What came of a [search](Self::search). Each one is given once.
    fn next_answer(&mut self) -> Option<Answer<Self::Path>>;
    /// Turns to a heading, as exactly as `tolerance`, in radians. Returns whether they do.
    fn turn(&mut self, heading: f32, tolerance: f32) -> bool;

    /// The furniture that they use, or are on the way to.
    fn furniture(&self) -> Option<ReferenceKey>;
    /// The furniture that they are in.
    fn occupied_furniture(&self) -> Option<ReferenceKey>;
    /// Which place of their [furniture](Self::furniture) they want. Nothing if they did not choose one.
    fn place_in_furniture(&self) -> Option<u32>;
    /// Chooses a place in their [furniture](Self::furniture) and the animation into it. Returns whether there is one.
    fn choose_place(&mut self) -> bool;
    /// From where they get into that place: a position and a heading.
    fn way_in(&self) -> (Vec3, f32);
    /// From where they can get into the free places of some furniture.
    fn ways_in(&self, furniture: ReferenceKey) -> Vec<Place<Animation>>;
    /// Who uses a place, or has reserved it if `counts_reserved` says so.
    fn user(&self, furniture: ReferenceKey, place: u32, counts_reserved: bool) -> Option<ReferenceKey>;
    /// The first place that the person can have. Without `counts_reserved`, those count that others only have reserved.
    fn free_place(&self, furniture: ReferenceKey, counts_reserved: bool) -> Option<u32>;
    /// Reserves a place for the person, or frees it. Returns whether that was possible.
    fn reserve(&mut self, furniture: ReferenceKey, place: u32, is_reserved: bool) -> bool;
    /// Reserves the first place that the person can have, and says which one it is.
    fn reserve_free(&mut self, furniture: ReferenceKey) -> Option<u32>;
    /// Whether the person would fill furniture that several people use together.
    fn completes_group(&self, furniture: ReferenceKey) -> bool;
    /// Whether an object is disabled.
    fn is_disabled(&self, object: ReferenceKey) -> bool;
    /// Whether the person may use an object without stealing it. With `needs_owner`, only what belongs to somebody
    /// counts.
    fn may_use(&self, object: ReferenceKey, needs_owner: bool) -> bool;
    /// What some furniture is for. Nothing if it has no places.
    fn purpose(&self, furniture: ReferenceKey) -> Option<Purpose>;
    /// Whether some furniture is a perch for those who fly.
    fn is_perch(&self, furniture: ReferenceKey) -> bool;
    /// Whether some furniture is a power armor that one can get into.
    fn is_power_armor(&self, furniture: ReferenceKey) -> bool;
    /// The record of an idle marker.
    fn idle_marker(&self, object: ReferenceKey) -> Option<&IdleMarker>;
    /// Which idles of a marker the person can play now, in the order of its record.
    fn possible_idles(&self, marker: ReferenceKey) -> Vec<Link<Idle>>;
    /// Whether the person can play any idle of a marker. Without idles, anybody can.
    fn has_idle_for(&self, marker: ReferenceKey) -> bool;

    /// Whether the package has said where the person spends time.
    fn has_area(&self) -> bool;
    /// How many seconds somebody who patrols stays at a marker, if it says so.
    fn patrol_pause(&self, marker: ReferenceKey) -> Option<f32>;
    /// Whether they can look around in this frame. Only so many people do in each.
    fn may_look_around(&mut self) -> bool;
    /// Counts somebody who looks around in this frame.
    fn count_look(&mut self);
    /// All [furniture](Kind::Furniture) or [idle markers](Kind::IdleMarker) that are loaded and around a position, in
    /// the order of the cells.
    fn objects_near(&self, position: Vec3, radius: f32, kind: Kind) -> Vec<ReferenceKey>;
    /// Whether a sandbox may offer an object to the person. It does not if the object is ignored, if its data say that
    /// sandboxes ignore it, or if it is nothing for a child.
    fn is_offered(&self, object: ReferenceKey) -> bool;
    /// Whether an object is locked.
    fn is_locked(&self, object: ReferenceKey) -> bool;
    /// Whether the person has animations for some furniture, and nothing forbids them to use it.
    fn can_use(&self, furniture: ReferenceKey) -> bool;
    /// Whether an object has a label.
    fn has_keyword(&self, object: ReferenceKey, keyword: Link<Keyword>) -> bool;

    /// Who or what an input of the package stands for now.
    fn target(&self, input: u8) -> Option<ReferenceKey>;
    /// Who or what a target that is no input stands for.
    fn stands_for(&self, target: &PackageTarget) -> Option<ReferenceKey>;
    /// Whether an input of the package stands for this reference.
    fn is_target(&self, input: u8, reference: ReferenceKey) -> bool;
    /// Lets an input stand for the next of the objects that were found for it. Returns false if there are no more.
    fn next_target(&mut self, input: u8) -> bool;

    /// The idle that they play now.
    fn idle(&self) -> Option<Link<Idle>>;
    /// Whether it is time for another idle.
    fn wants_new_idle(&self) -> bool;
    /// Plays an idle, or any that fits if none is named. Returns whether it began.
    fn play(&mut self, idle: Option<Link<Idle>>) -> bool;
    /// Plays the animation of eating something. Returns whether there is one.
    fn play_eating(&mut self, food: Link<Any>) -> bool;
    /// Whether they eat now.
    fn is_eating(&self) -> bool;

    /// Begins to use an object.
    fn begin_use(&mut self, order: UseOrder<Self::Path>) -> Self::Use;
    /// Goes on with it for a frame.
    fn go_on_use(&mut self, usage: &mut Self::Use);
    /// The way to the object.
    fn path_of_use(&self, usage: &Self::Use) -> Option<Self::Path>;
    /// Lets them take this way to the object.
    fn follow_in_use(&mut self, usage: &mut Self::Use, path: Self::Path);
    /// Tells what the object is, after loading.
    fn aim_use(&mut self, usage: &mut Self::Use, target: Target);
    /// Begins to stroll around in an area.
    fn begin_stroll(&mut self, stroll: Stroll) -> Self::Stroll;
    /// Goes on with it for a frame.
    fn go_on_stroll(&mut self, stroll: &mut Self::Stroll) -> Outcome;
    /// Ends the pause of somebody who strolls.
    fn end_pause(&mut self, stroll: &mut Self::Stroll);

    /// Does one thing that needs no answer.
    fn act(&mut self, deed: Deed<Self::Path>);
}

/// How far somebody is in sitting or lying down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Posture {
    /// They do neither.
    #[default]
    Up = 0,
    /// They want to sit.
    WantsToSit = 1,
    /// They wait for the animation.
    WaitsToSit = 2,
    /// They sit.
    Sitting = 3,
    /// They want to get up from sitting.
    WantsToStand = 4,
    /// They want to sleep.
    WantsToSleep = 5,
    /// They wait for the animation.
    WaitsToSleep = 6,
    /// They sleep.
    Sleeping = 7,
    /// They want to get up from sleeping.
    WantsToWake = 8,
}

impl Posture {
    /// Whether they sit or lie, and have finished doing so.
    pub const fn is_done(self) -> bool {
        matches!(self, Self::Sitting | Self::Sleeping)
    }

    /// How far the animation is that leads there or away, whether it is for a seat or a bed.
    pub const fn interacting(self) -> Interacting {
        match self {
            Self::Up => Interacting::No,
            Self::WantsToSit | Self::WaitsToSit | Self::WantsToSleep | Self::WaitsToSleep => Interacting::Beginning,
            Self::Sitting | Self::Sleeping => Interacting::Yes,
            Self::WantsToStand | Self::WantsToWake => Interacting::Ending,
        }
    }

    /// Whether an animation leads them into furniture or out of it.
    pub const fn is_changing(self) -> bool {
        matches!(self.interacting(), Interacting::Beginning | Interacting::Ending)
    }
}

/// What kind of way somebody has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    /// To some goal.
    Ordinary,
    /// To a point so close that no way has to be looked for.
    ClosePoint,
    /// To nowhere: they come to a halt.
    Stop,
}

/// Where somebody is to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    /// The goal.
    pub position: Vec3,
    /// What that is in.
    pub space: Option<Space>,
    /// How near to it is near enough.
    pub radius: f32,
    /// Whether it is an area that one can be anywhere in, and not a point that one goes to as exactly as possible.
    pub is_area: bool,
    /// In which direction they have to look there, and how exactly, both in radians.
    pub facing: Option<(f32, f32)>,
    /// How they begin and end it.
    pub manner: WalkManner,
}

/// How somebody begins and ends a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WalkManner {
    /// As always.
    Ordinary,
    /// To furniture that they use from afar. What the original calls "flag 1" of the search is off.
    ToFurniture,
    /// They fly, and land on this perch.
    Land(ReferenceKey),
    /// To a point from which an animation leads into furniture.
    IntoFurniture {
        /// Whether that animation begins while they walk, so that they do not slow down before.
        keeps_walking: bool,
    },
}

/// What came of a search for a way.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer<P> {
    /// The way that was asked for.
    pub path: P,
    /// What was found.
    pub found: Option<FoundPath>,
}

/// A way that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundPath {
    /// The points of it.
    pub points: Vec<PathPoint>,
    /// Where it could begin: first where the person is, then other places. The heading is there if it has to begin in that
    /// direction, as for somebody who comes out of furniture.
    pub starts: Vec<(Vec3, Option<f32>)>,
}

/// The animation into a place of furniture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animation {
    /// The idle.
    pub idle: Link<Idle>,
    /// The number of the behavior graph that plays it.
    pub graph: u64,
}

/// What some furniture is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// To sit on.
    Seat,
    /// To sleep in.
    Bed,
    /// For something else, such as a workbench. Only a flag of its record says so.
    Special,
}

/// What somebody rests on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// What an input of their package stands for.
    Input(u8),
    /// What they chose themselves.
    Chosen(Option<ReferenceKey>),
}

impl Target {
    /// The reference that it is now.
    pub fn reference(self, person: &impl Resident) -> Option<ReferenceKey> {
        match self {
            Self::Input(input) => person.target(input),
            Self::Chosen(reference) => reference,
        }
    }

    /// Whether it is this reference.
    pub fn is(self, reference: ReferenceKey, person: &impl Resident) -> bool {
        match self {
            Self::Input(input) => person.is_target(input, reference),
            Self::Chosen(chosen) => chosen == Some(reference),
        }
    }

    fn go_on(self, person: &mut impl Resident) -> bool {
        match self {
            Self::Input(input) => person.next_target(input),
            Self::Chosen(_) => false,
        }
    }
}

/// How somebody is to use an object once.
#[derive(Clone, Debug, PartialEq)]
pub struct UseOrder<P> {
    /// The object.
    pub target: Target,
    /// From where they use it.
    pub area: Area,
    /// Whether that is exactly where the animation into the furniture begins.
    pub is_exact: bool,
    /// The way there, if they have one.
    pub path: Option<P>,
}

/// How somebody is to stroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroll {
    /// Where.
    pub area: Area,
    /// Whether they stay on preferred paths.
    pub only_preferred: bool,
    /// How far they go at least.
    pub least_distance: f32,
}

/// Something that somebody does, without an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed<P> {
    /// They have done what their package is about now.
    FinishAction,
    /// They turn their mind to something, or to nothing.
    Target(Option<ReferenceKey>),
    /// They do not look at anything special any more.
    LookAhead,
    /// They do not turn any more to whom they have warned.
    StopFacing,
    /// Their package begins anew, as [`Errands::reset`](crate::packages::choose::Errands::reset) does it.
    BeginAnew,
    /// They do not think about packages again for so many seconds.
    WaitToThink(f32),
    /// They spend time in this area.
    StayIn(Area),
    /// They do not spend time anywhere.
    LeaveArea,
    /// They close their eyes.
    CloseEyes,

    /// They take a way that was found.
    TakePath(P),
    /// Answers to all searches up to now do not matter any more.
    ForgetSearches,
    /// They forget their way.
    ForgetPath,
    /// They get a package for somebody who cannot go on.
    GiveUpPath,
    /// They walk, however fast their package wants it.
    Walk,
    /// They choose how fast to go by how far away they are.
    Approach {
        /// The square of the distance.
        distance_squared: f32,
        /// How near is near enough.
        radius: f32,
    },
    /// They are put somewhere.
    Warp {
        /// The position.
        position: Vec3,
        /// Where they look.
        heading: f32,
        /// What that is in.
        space: Option<Space>,
    },
    /// They fly in this way from now on.
    Fly(Flight),

    /// They choose furniture.
    ChooseFurniture(ReferenceKey),
    /// They choose the way into it as well.
    ChooseWayIn {
        /// The furniture.
        furniture: ReferenceKey,
        /// Which place it is.
        place: u32,
        /// The way into it.
        entry: Entry<Animation>,
    },
    /// They do not want their furniture any more.
    ForgetFurniture,
    /// They remember where the furniture is.
    Remember(Vec3),
    /// They use furniture at once, without an animation.
    UseAtOnce {
        /// The furniture.
        furniture: ReferenceKey,
        /// Which place it is.
        place: u32,
    },
    /// They are in this posture now.
    Pose(Posture),
    /// They stand at once, without an animation.
    StandAtOnce,
    /// They get a package to get up.
    GetUp,
    /// They get into power armor.
    EnterPowerArmor(ReferenceKey),

    /// Their idle ends.
    StopIdle,
    /// Idles are about this object.
    AimIdle(Option<ReferenceKey>),
    /// They move as somebody of this kind from now on.
    ChangeArchetype(Link<Keyword>),
    /// They do things in this way from now on.
    ChangeFlavor(Link<Keyword>),
    /// They eat something that they have.
    Eat(Link<Any>),
    /// Whether they eat now.
    SetEating(bool),
}

/// The way from one thing to another. Nothing if the second one is disabled or deleted, or if they are not in the same
/// room, or in worlds that share their land.
fn between(from: ReferenceKey, to: ReferenceKey, world: &impl Surroundings) -> Option<Vec3> {
    let (from, to) = (world.presence(from)?, world.presence(to).filter(|to| !to.is_absent)?);
    let is_same_space = match (from.space, to.space) {
        (Some(Space::World(one)), Some(Space::World(other))) => one == other || world.land(one) == world.land(other),
        (one, other) => one == other,
    };
    is_same_space.then(|| to.position - from.position)
}
