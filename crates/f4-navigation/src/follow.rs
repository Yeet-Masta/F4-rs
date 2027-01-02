//! Following a path: where somebody is on it, where they go next, and what they do on the way.
//!
//! [`Follower`](walker::Follower) is for those who walk, swim or float, [`Flyer`](flyer::Flyer) for those who fly along
//! curves, and [`Traveler`](traveler::Traveler) for those whom nobody sees: they are put from place to place. Each says in
//! a [`Wish`] how somebody is to move. [`Steering`](crate::walk::steering::Steering) makes steps out of that.

pub mod arc;
pub mod facing;
pub mod flyer;
mod gait;
pub mod listeners;
pub mod saved;
pub mod seen;
mod shortcut;
#[cfg(test)]
mod tests;
pub mod track;
pub mod traveler;
pub mod walker;

use std::fmt::Debug;

use f4_core::settings::settings;
use f4_forms::{Any, Link, navmesh::Place};
use glam::Vec3;

use self::facing::{FaceTarget, Viewer};
use crate::{
    Destination, Facing, Footing, Outcome, Path, PathPoint,
    walk::{
        Ahead, Body, Motion, Plan,
        choice::{Animations, Candidate, Path as Walked},
        correction::Correction,
        smoothing::Limits,
        steering::Usual,
        transitions,
    },
};

settings! {
    /// How closely somebody follows a path.
    pub struct FollowSettings {
        /// Whether somebody who walks in a wrong direction stops to turn to the path.
        turns_back: bool = Ini("bShouldTurnBackToPathDuringFollow:Pathfinding", true),
        /// Whether somebody looks for an animation that ends at the goal.
        ends_with_animation: bool = Ini("bShouldTryPathEndIdles:Pathfinding", true),
        /// Whether somebody beside the path is moved back to it bit by bit.
        drifts_back: bool = Ini("bPathFollowerTweenBackToPathCenter:Pathfinding", true),
        /// Up to how many times somebody's radius a path is short. On such a path nobody turns first.
        short_path: f32 = Ini("fShortPathRadiusMult:Pathfinding", 2.0),
        /// How many times their radius somebody can be away from the path before they need another one.
        farthest: f32 = Ini("fMaxDistFromPathRadiusMult:Pathfinding", 5.0),
        /// At how many times their radius beside the path somebody goes straight to it.
        straight_back: f32 = Ini("fDistFromPathForFollowingRadiusMult:Pathfinding", 4.0),
        /// How exactly somebody turns to a path before they walk, in degrees.
        turn_tolerance: f32 = Ini("fRotateTowardsPathThreshold:Pathfinding", 5.0),
        /// How exactly somebody turns to a door that they go through, in degrees.
        door_tolerance: f32 = Ini("fTeleportNodeAngleTolerance:Pathfinding", 5.0),
        /// In how many frames somebody gives up if a path has no points.
        patience: u32 = Ini("uiMaxFailedUpdatesWaitingForPath:Pathfinding", 60),
        /// How far before the goal an animation that ends there is looked for, as part of the way that it takes to stop.
        end_animation_distance: f32 = Ini("fPathEndIdlePickLocationDistanceMult:Pathfinding", 2.0),
        /// Up to how many times somebody's radius a turn is too sharp for an animation that starts fast.
        sharp_turn: f32 = Ini("fAvoidanceDistanceRadiusMult:Pathfinding", 1.0),
        /// Nobody turns to a path on which they would hit somebody within so many seconds.
        collision_time: f32 = Ini("fMaxCollisionTime:Pathfinding", 1.0),
        /// How far somebody can jump from a ledge.
        longest_jump: f32 = Ini("fDropDownLedgeMaxXYJumpDistance:Pathfinding", 150.0),
    }
}

/// What somebody is to do with a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Task {
    /// Where the path was asked for from.
    pub start: Vec3,
    /// Where they want to go.
    pub goal: Destination,
    /// Whether the goal is only a direction, and no place that one can get to.
    pub is_open: bool,
    /// Whether the path goes on inside of the goal's radius. Otherwise, somebody stops at its edge.
    pub is_soft: bool,
    /// How exactly somebody has to look where the goal says, in radians.
    pub facing_tolerance: f32,
    /// How fast they are at the goal, as a pace, where 1 is walking and 2 is running.
    pub end_pace: f32,
    /// How they move on the way.
    pub usual: Usual,
    /// How fast they get slower, in parts of their running speed per second.
    pub deceleration: f32,
    /// The radius of who walks, as the path was made for.
    pub radius: f32,
    /// How far above the ground they float, if they do.
    pub float_height: Option<f32>,
    /// Whether they leave the path where they can see a later point of it. Only those who float do.
    pub cuts_corners: bool,
    /// What they do with animations.
    pub manner: Manner,
}

/// What somebody does with animations at both ends of a path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Manner {
    /// Whether they begin with an animation, whichever there is, or do not go at all.
    pub needs_start: bool,
    /// Whether that animation is corrected, so that it leads along the path.
    pub corrects_start: bool,
    /// Whether they do not end with one.
    pub skips_end: bool,
}

/// A path that somebody has got, with what the search has changed about their goal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Course {
    /// The path.
    pub path: Path,
    /// How close to the goal it has to get, if that is not what the [`Task`] says.
    pub radius: Option<f32>,
    /// Whether it leads somewhere else than to the goal of the task.
    pub is_elsewhere: bool,
}

impl From<Path> for Course {
    fn from(path: Path) -> Self {
        Self { path, ..Self::default() }
    }
}

impl Course {
    fn is_incomplete(&self) -> bool {
        self.path.outcome == Outcome::Incomplete
    }

    /// Whether the loaded part gets to the last stop.
    fn is_loaded_to_end(&self) -> bool {
        let last = self.path.loaded.as_ref().map(|loaded| *loaded.end() + 1);
        last.unwrap_or(0) == self.path.stops.len()
    }

    /// Whether it leads anywhere. Stops that follow each other have to be in the same space, unless a door is between them.
    pub fn is_valid(&self) -> bool {
        let Path { stops, points, loaded, .. } = &self.path;
        let joins =
            |pair: &[crate::Stop]| pair[0].door.is_some() || crate::map::is_same_space(pair[0].place, pair[1].place);
        stops.len() > 1 && (loaded.is_none() || points.len() > 1) && stops.windows(2).all(joins)
    }

    /// Whether the points end before the goal.
    fn ends_early(&self) -> bool {
        self.is_incomplete() || !self.is_loaded_to_end()
    }
}

/// How somebody is to move in a frame, as far as the path says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// How they go. Nothing if somebody else decides, such as an animation.
    pub going: Option<Going>,
    /// Where they look.
    pub look: Option<Look>,
    /// The end of the path.
    pub goal: Option<Ahead>,
    /// The next place on it where they do something.
    pub action: Option<Ahead>,
}

/// A direction, and a pace.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Going {
    /// The angles in the world in which they go.
    pub direction: Vec3,
    /// How fast they go, where 1 is walking and 2 is running.
    pub pace: f32,
}

/// Where somebody looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// Where they go.
    Ahead,
    /// At these angles.
    At(Vec3),
}

impl Wish {
    /// The plan for a frame, if the path has any.
    pub fn plan(&self, body: &Body, limits: Limits, seconds: f32) -> Option<Plan> {
        let Going { direction, pace } = self.going?;
        let motion = Motion { direction, speed: body.at_pace(pace) };
        let facing = match self.look {
            Some(Look::At(angles)) => angles,
            Some(Look::Ahead) | None => motion.direction,
        };
        Some(Plan { motion, facing, goal: self.goal, action: self.action, limits, seconds })
    }
}

/// Something that happens on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Somebody comes close to a door that they will go through.
    Approaches(Link<Any>),
    /// Somebody is at the point of the path with this number, and does what it says: jump, or go through a door.
    Acts(usize),
    /// Somebody is put to another place.
    Warps(Warp),
}

/// Where somebody is put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warp {
    /// The position.
    pub position: Vec3,
    /// The cell around it, or one that is close.
    pub place: Place,
    /// How they stand there.
    pub angles: Vec3,
}

/// Somebody in a frame, with what only who follows a path needs to know.
#[derive(Clone, Copy, Debug)]
pub struct Now<'a> {
    /// How they stand and move.
    pub body: &'a Body,
    /// From where they look.
    pub viewer: Viewer,
    /// What they have to look at whatever they do, if there is something.
    pub target: Option<FaceTarget>,
    /// How much room they need on paths.
    pub path_radius: f32,
    /// How wide they are.
    pub radius: f32,
    /// How fast they really get ahead, in game units per second.
    pub current_speed: f32,
    /// How they stay on the path.
    pub hold: Hold,
    /// Whether they move by themselves, and not with an animation.
    pub moves_freely: bool,
    /// How long the game runs already, in seconds.
    pub time: f32,
    /// How long the frame takes, in seconds.
    pub seconds: f32,
}

/// How somebody can lose their path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    /// They walk, or float. How high they are does not count.
    #[default]
    Level,
    /// They swim, climb or fly.
    Free,
    /// They fall, and cannot help it.
    Falling,
}

/// Answers what somebody on a path asks about the world around them.
pub trait Around: Debug {
    /// Whether somebody is on the mesh, or beside all meshes, as a point of their path is.
    fn is_on(&self, footing: Footing) -> bool;

    /// Whether there is somebody whom they have to avoid.
    fn has_others(&self) -> bool;

    /// In how many seconds they would hit somebody if they went so fast. Nothing if they would not, or do not avoid
    /// others.
    fn seconds_to_others(&self, velocity: Vec3) -> Option<f32>;

    /// From how far away a door opens for somebody who comes close, or 0 if it does not.
    fn door_distance(&self, door: Link<Any>) -> f32;

    /// Which way a door leads out on this side, if it is there.
    fn door_heading(&self, door: Link<Any>) -> Option<f32>;

    /// Asks whether a ball could fly from one place to another without hitting anything.
    fn look_along(&mut self, from: Vec3, to: Vec3, radius: f32);

    /// The answer to that, which can come later.
    fn sight(&mut self) -> Sight;
}

/// What is known about a way that somebody asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    /// Nobody has asked, or the answer got lost.
    Unknown,
    /// The answer is not there yet.
    Pending,
    /// Something is in the way.
    Blocked,
    /// Nothing is in the way.
    Free,
}

/// The animations of somebody who follows a path.
pub trait PathAnimations: Animations {
    /// Finds the best animation for a request that leads along a path to a goal, for somebody who gets slower by so much
    /// per second, and looks ahead. It does not play yet.
    ///
    /// This is the first half of what [`Steering`](crate::walk::steering::Steering) does for other changes of speed.
    fn along_path(
        &mut self,
        request: &transitions::Request,
        body: &Body,
        path: &dyn Walked,
        goal: Ahead,
        deceleration: f32,
    ) -> Option<Candidate<Self::Animation>>;

    /// Plays one, and corrects where it leads, if that is wanted. Says whether it can play. If it can, the follower wants
    /// to know when it is over: [`Follower::animation_ended`](walker::Follower::animation_ended).
    fn begin(&mut self, animation: Self::Animation, correction: Option<&Correction>) -> bool;

    /// How fast somebody has to go so that the right foot is down when an animation begins after a distance, if they go
    /// this fast now. `steps` are those of the animation.
    fn speed_for_steps(&mut self, speed: f32, distance: f32, steps: &[Option<f32>; 4]) -> Option<f32>;

    /// What an animation from a save does to somebody, if it is still there.
    fn restore(
        &mut self,
        animation: Self::Animation,
        purpose: transitions::Purpose,
    ) -> Option<Candidate<Self::Animation>>;
}

/// What surrounds somebody on a path.
#[derive(Debug)]
pub struct Surroundings<'a, A> {
    /// The world.
    pub around: &'a mut dyn Around,
    /// Their animations. Some have none.
    pub animations: Option<&'a mut A>,
    /// The settings.
    pub settings: &'a Settings,
}

/// All settings that matter for who follows a path.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// How closely they follow.
    pub follow: FollowSettings,
    /// How curves are looked at.
    pub track: track::TrackSettings,
    /// How they look at things.
    pub facing: facing::FacingSettings,
    /// Which animations fit, and how much they may differ.
    pub walk: crate::walk::steering::Settings,
}

/// Points of a path, or none.
fn points(course: Option<&Course>) -> &[PathPoint] {
    course.map_or(&[], |course| &course.path.points)
}

/// The heading that the goal wants somebody to have at a position, if it wants any.
fn goal_heading(goal: &Destination, position: Vec3) -> Option<f32> {
    match goal.facing? {
        Facing::Heading(heading) => Some(heading),
        Facing::Toward(point) => f4_core::maths::heading(point - position).map(crate::walk::angles::wrapped),
    }
}

/// The door at a point, if somebody goes through one there.
fn door_at(point: &PathPoint) -> Option<Link<Any>> {
    match point.action? {
        crate::Action::Door(door) => Some(door),
        crate::Action::Jump => None,
    }
}
