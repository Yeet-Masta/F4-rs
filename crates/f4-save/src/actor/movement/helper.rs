//! What the helpers of somebody who moves remember. Each does a part of the work, such as to follow a path.
//!
//! Angles are in radians, distances in game units and times in seconds.

use f4_forms::FormId;

use super::{
    message::Correction,
    path::{AvoidedShape, Door, Locks, Path, PathRequest, Spot},
};
use crate::fields::{LongList, Shared, Text, fields, kinds};

fields! {
    /// What somebody has to look at.
    pub struct FaceTarget {
        /// What it is: 0 nothing, 1 a direction, 2 a place, 3 a place without looking up or down.
        pub kind: u32,
        /// The direction.
        pub heading: f32,
        /// The place.
        pub place: [f32; 3],
        /// How far one may be turned to the left of it.
        pub left: f32,
        /// How far to the right.
        pub right: f32,
    }

    /// Somebody who looks where they are told.
    pub struct Looking {
        /// What they look at.
        pub looks_at: FaceTarget,
        /// How fast they turn around each axis, as a part of the highest speed. The original keeps it from 0 to 1.
        pub turning: [f32; 3],
        /// How fast they turn faster.
        pub turning_acceleration: f32,
        /// How far they are: 0 they turn there, 1 they look there, 2 they have to look nowhere.
        pub state: u32,
        /// Whether what else turns them may do so meanwhile: 0 no, 1 yes.
        pub priority: u32,
    }

    /// Somebody who looks out for others on their path.
    pub struct Courteous {
        /// What they asked for.
        pub request: Shared<PathRequest>,
        /// Those whom they look out for.
        pub watched: LongList<Watched>,
        /// How important they are themselves.
        pub standing: Standing,
        /// What they do, by the numbers of the original.
        pub state: u32,
    }

    /// Who lets whom pass.
    pub struct Standing {
        /// How important somebody is.
        pub rank: u32,
        /// What decides between two who are as important.
        pub tie: u32,
    }

    /// Somebody whom somebody looks out for.
    pub struct Watched {
        /// Who.
        pub who: FormId,
        /// Where they are.
        pub place: [f32; 3],
        /// Where they were avoided last.
        pub avoided_at: [f32; 3],
        /// How far they reach around their middle.
        pub radius: f32,
        /// How long ago they were looked at.
        pub age: f32,
        /// In which direction they go.
        pub direction: [f32; 3],
        /// How fast.
        pub speed: f32,
        /// How important they are.
        pub standing: Standing,
        /// Whether a new path is needed because of them.
        pub needs_path: bool,
    }

    /// Somebody who flies along a path.
    pub struct Flyer {
        /// How far they are, by the numbers of the original.
        pub stage: u32,
        /// How long the path is, roughly.
        pub length: f32,
        /// How much of it is behind them.
        pub behind: f32,
        /// What they asked for.
        pub request: Shared<PathRequest>,
        /// The path.
        pub path: Shared<Path>,
        /// How far they are on the curve that they fly now.
        pub on_curve: f32,
        /// The next point of the path.
        pub next: u32,
        /// The point at which that curve began.
        pub curve_start: u32,
        /// The points of that curve.
        pub curve: LongList<[f32; 3]>,
        /// At how many places it is measured.
        pub samples: u32,
        /// What they look at.
        pub looks_at: FaceTarget,
    }

    /// Somebody who walks along a path.
    pub struct Follower {
        /// How far they are, by the numbers of the original.
        pub stage: u32,
        /// What they asked for.
        pub request: Shared<PathRequest>,
        /// The path.
        pub path: Shared<Path>,
        /// In which direction they went last, as angles around each axis.
        pub last_direction: [f32; 3],
        /// The place of the path at which they are.
        pub on_path: [f32; 3],
        /// Where that is on the path: the number of a point, and the part of the curve behind it.
        pub mark: f32,
        /// The number by which an animation tells them that it is over.
        pub listener: u32,
        /// Where on the path they are near enough to its end.
        pub edge: f32,
        /// Where on the path they do something next.
        pub next: f32,
        /// How fast they are there.
        pub next_speed: Pace,
        /// At which point they do that, or [`u32::MAX`].
        pub next_action: u32,
        /// How far they are with a turn in place, by the numbers of the original.
        pub turning: u32,
        /// How far an animation moved them beside the path.
        pub drift: [f32; 3],
        /// How far it turned them, which nothing ever sets.
        pub unused_turn: [f32; 3],
        /// The animation for the start or the end.
        pub chosen: Option<ChosenAnimation>,
        /// Where on the path they stop to walk.
        pub walk_end: f32,
        /// Where on the path they are at the goal.
        pub goal_end: f32,
        /// The animation that plays, by the number of its idle.
        pub animation: Option<FormId>,
        /// How far it is, by the numbers of the original.
        pub playing: u32,
        /// How they walk.
        pub walk: Walk,
        /// How they turn in place.
        pub turn: FaceTarget,
        /// How they go on without the path.
        pub glide: Glide,
        /// A way past a corner.
        pub shortcut: Shortcut,
    }

    /// How fast somebody goes.
    pub struct Pace {
        /// The speed.
        pub speed: f32,
        /// Whether that is a part of the highest speed.
        pub is_share: bool,
    }

    /// An animation that was chosen for a path.
    pub struct ChosenAnimation {
        /// How its movement is bent.
        pub correction: Correction,
        /// Its file, if it is loaded only for it.
        pub file: Text,
        /// The number of its idle. The original writes it as it is, so it is another one once the load order changed.
        pub idle: u32,
        /// How one is turned behind it.
        pub heading: f32,
        /// Whether that is as the goal asks for it.
        pub uses_goal_heading: bool,
        /// Whether one looks at something meanwhile.
        pub looks_at_something: bool,
    }

    /// How somebody walks along a path.
    pub struct Walk {
        /// How fast they are at the next mark.
        pub next_speed: Pace,
        /// That mark.
        pub next: f32,
        /// Until what: 0 a mark, 1 the goal, 2 they stand still, or [`u32::MAX`].
        pub until: u32,
        /// Whether they come back to the path.
        pub leads_back: bool,
        /// Whether they go to the goal itself.
        pub is_goal: bool,
        /// The goal.
        pub goal: [f32; 3],
    }

    /// How somebody goes on in the same direction.
    pub struct Glide {
        /// The direction, as angles around each axis.
        pub direction: [f32; 3],
        /// How fast.
        pub speed: f32,
        /// Until what, as for [`Walk::until`].
        pub until: u32,
    }

    /// A way past a corner of a path.
    pub struct Shortcut {
        /// The point at which it begins, or [`u32::MAX`].
        pub from: u32,
        /// The point at which it ends, or [`u32::MAX`].
        pub to: u32,
        /// Whether nothing is in the way.
        pub is_free: bool,
    }

    /// Somebody who goes along a path where nobody sees them.
    pub struct Traveler {
        /// How far they are, by the numbers of the original.
        pub stage: u32,
        /// What they asked for.
        pub request: Shared<PathRequest>,
        /// The path.
        pub path: Shared<Path>,
    }

    /// Somebody who stays on what one can walk on.
    pub struct Bounds {
        /// What is known of it: -1 nothing, 0 it was asked for, 1 all.
        pub knowledge: i32,
        /// How much slower they have to go.
        pub deceleration: f32,
        /// How old that is.
        pub age: f32,
        /// What they may not walk into.
        pub outlines: LongList<Outline>,
        /// The path.
        pub path: Shared<Path>,
        /// How fast they are to be on it, as a part of the highest speed.
        pub pace: f32,
    }

    /// The outline of something that one may not walk into.
    pub struct Outline {
        /// Its lowest corner.
        pub low: [f32; 3],
        /// Its highest corner.
        pub high: [f32; 3],
        /// Its points.
        pub points: LongList<[f32; 3]>,
        /// On which side one may not be: 0 inside, 1 to the right.
        pub side: u32,
    }

    /// Somebody who looks for things in front of them, such as doors.
    pub struct Clearance {
        /// What they do: 0 nothing, 1 look, 2 open. Loading makes 1 into 0, so that they look again.
        pub stage: u32,
        /// How much slower they have to go.
        pub deceleration: f32,
        /// Where they look.
        pub spot: Spot,
        /// How wide.
        pub radius: f32,
        /// How high.
        pub height: f32,
        /// In which direction.
        pub heading: f32,
        /// Whether they open doors. All but 0 means that they do: the original leaves there what was in the memory.
        pub opens_doors: u8,
        /// The last door.
        pub door: Door,
        /// Which doors they can open.
        pub locks: Locks,
    }

    /// Somebody who looks whether more of their path was loaded.
    pub struct Loaded {
        /// What they asked for.
        pub request: Shared<PathRequest>,
        /// The path.
        pub path: Shared<Path>,
    }

    /// Somebody who notices that they do not get on.
    pub struct Progress {
        /// For how long they remember how they moved.
        pub window: f32,
        /// How they moved, the oldest first.
        pub marks: LongList<Mark>,
        /// How long that was.
        pub seconds: f32,
        /// How far they were away from where they wanted to be.
        pub missed: f32,
        /// The same without height.
        pub missed_level: f32,
        /// How far they wanted to go.
        pub wanted: f32,
        /// How far they went.
        pub actual: f32,
        /// Where they did not get through.
        pub hazards: LongList<AvoidedShape>,
        /// What they asked for.
        pub request: Shared<PathRequest>,
        /// From which distance on it counts.
        pub least_distance: f32,
        /// From which time on.
        pub least_seconds: f32,
        /// What they do, by the numbers of the original.
        pub state: u32,
    }

    /// How somebody moved for a moment.
    pub struct Mark {
        /// Where they wanted to be.
        pub wanted: [f32; 3],
        /// Where they were.
        pub actual: [f32; 3],
        /// How far they wanted to go.
        pub wanted_way: [f32; 3],
        /// How far they went.
        pub actual_way: [f32; 3],
        /// How long it was.
        pub seconds: f32,
    }

    /// Somebody whose animation is bent by a certain way.
    pub struct BentBy {
        /// How far the animation moves, as a part of what is missing.
        pub movement: [f32; 3],
        /// Its velocity at the start.
        pub start_velocity: [f32; 3],
        /// Its velocity at the end.
        pub end_velocity: [f32; 3],
        /// How far the animation turns, as a part of what is missing.
        pub rotation: [f32; 3],
        /// How fast it turns at the start.
        pub start_turn: [f32; 3],
        /// How fast it turns at the end.
        pub end_turn: [f32; 3],
        /// When the change of the place begins.
        pub move_start: f32,
        /// When it ends.
        pub move_end: f32,
        /// Where in the animation they are.
        pub time: f32,
        /// How long the animation is.
        pub duration: f32,
        /// When the change of the direction begins.
        pub turn_start: f32,
        /// When it ends.
        pub turn_end: f32,
    }

    /// Somebody whose animation is bent to end in a place.
    pub struct BentTo {
        /// The place.
        pub goal: [f32; 3],
        /// The velocity there.
        pub end_velocity: [f32; 3],
        /// How they are turned there.
        pub goal_rotation: [f32; 3],
        /// How fast they turn there.
        pub end_turn: [f32; 3],
        /// When the change of the place begins.
        pub move_start: f32,
        /// When it ends.
        pub move_end: f32,
        /// How long the animation is.
        pub duration: f32,
        /// Where in the animation they are.
        pub time: f32,
        /// Where they were in the last frame.
        pub last_place: [f32; 3],
        /// How they were turned.
        pub last_rotation: [f32; 3],
        /// Whether they look at something meanwhile.
        pub looks_at_something: bool,
        /// When the change of the direction begins.
        pub turn_start: f32,
        /// When it ends.
        pub turn_end: f32,
    }

    /// How somebody was to move in the last frame.
    pub struct Planned {
        /// In which direction, as angles around each axis.
        pub direction: [f32; 3],
        /// How fast.
        pub speed: f32,
        /// How they were to turn.
        pub turn: [f32; 3],
    }

    /// Which animation somebody walks with.
    pub struct Steering {
        /// From which gait and direction to which the animation leads, by the numbers of the original.
        pub transition: [u32; 4],
        /// Two vectors that are always 0.
        pub unused: [[f32; 3]; 2],
        /// How far they are: 0 no animation, 2 they wait until it moves them, 3 it does, 4 they become faster or slower,
        /// 5 they stop, 6 they start, 8 they turn. Loading makes 1 into 0 and 7 into 6.
        pub state: u32,
        /// How they turn meanwhile.
        pub swing: [f32; 3],
        /// Whether they turned in place.
        pub turned_in_place: bool,
    }

    /// How the player controls the movement.
    pub struct Controls {
        /// What they control, by the numbers of the original.
        pub kind: u32,
        /// How much slower they become faster.
        pub dampening: f32,
    }

    /// Somebody whom an animation moves.
    pub struct Animated {
        /// How far it took over, by the numbers of the original.
        pub handover: u32,
        /// How far it moved them.
        pub movement: [f32; 3],
        /// How far it turned them.
        pub rotation: [f32; 3],
    }

    /// Somebody who begins and stops to sprint.
    pub struct Sprint {
        /// What they do, by the numbers of the original.
        pub state: u32,
        /// Whether they want to sprint.
        pub is_wanted: bool,
        /// Whether they did in the last frame.
        pub was_wanted: bool,
    }

    /// Somebody who is put elsewhere if they do not get on.
    pub struct Stuck {
        /// Where they failed last.
        pub failed_at: Spot,
        /// Where they are put.
        pub goal: Spot,
        /// How long until then.
        pub seconds: f32,
        /// Who it is.
        pub who: FormId,
        /// What they do, by the numbers of the original.
        pub state: u32,
        /// How often they failed.
        pub failures: u32,
    }

    /// Somebody who went beside somebody else in a layout that is not written any more.
    pub struct OldOffset {
        /// Who it was.
        pub who: FormId,
        /// How far away, and the like.
        pub numbers: [f32; 8],
    }

    /// What once moved somebody from place to place. It is not written any more.
    pub struct OldTranslation {
        /// A switch.
        pub switch: bool,
        /// A number.
        pub number: u32,
    }
}

kinds! {
    /// A helper of somebody who moves. Most have no name in the game that one would know.
    pub enum Helper: u8 {
        /// Moves them along a path.
        PathState = 0,
        /// Moves them with a bent animation.
        BentState = 1,
        /// What once turned them. It is not written any more.
        OldTurn = 2,
        /// Turns them faster the further they have to.
        TurnGain = 3,
        /// Turns them as planned.
        TurnAsPlanned = 4,
        /// Lets them go in the direction that was planned.
        DirectionAsPlanned = 5,
        /// What once chose animations. It is not written any more.
        OldSteering(u32) = 6,
        /// Lets them go as fast as planned.
        SpeedAsPlanned = 7,
        /// Lets them go sideways.
        Strafing = 8,
        /// What once moved them. It is not written any more.
        OldTranslation(OldTranslation) = 9,
        /// Lets them look where they are told.
        Looking(Looking) = 10,
        /// Looks out for others.
        Courteous(Courteous) = 11,
        /// Lets them fly along a path.
        Flyer(Box<Flyer>) = 12,
        /// Lets them walk along a path.
        Follower(Box<Follower>) = 13,
        /// Lets them go along a path where nobody sees them.
        Traveler(Traveler) = 14,
        /// Keeps them on what one can walk on.
        Bounds(Bounds) = 15,
        /// Looks for doors in front of them.
        Clearance(Clearance) = 16,
        /// Looks whether more of their path was loaded.
        Loaded(Loaded) = 17,
        /// Notices that they do not get on.
        Progress(Box<Progress>) = 18,
        /// Bends an animation by a certain way.
        BentBy(Box<BentBy>) = 19,
        /// Bends an animation to end in a place.
        BentTo(Box<BentTo>) = 20,
        /// Remembers how they were to move.
        Planned(Planned) = 21,
        /// Chooses the animation that they walk with.
        Steering(Steering) = 22,
        /// Lets the player control them.
        Controls(Controls) = 128,
        /// Lets an animation move them.
        Animated(Animated) = 130,
        /// Lets values of an animation move them. This is how far it took over, by the numbers of the original.
        AnimatedByValues(u32) = 131,
        /// Lets somebody else decide each step.
        Forced = 132,
        /// Begins the actions of the player.
        PlayerActions = 133,
        /// Lets them sprint.
        Sprint(Sprint) = 134,
        /// Keeps them from going slowly on stairs.
        Stairs = 135,
        /// Lets somebody else decide where they go.
        ForcedPlan = 136,
        /// What once let them ride. It is not written any more.
        OldRiding = 137,
        /// What once kept them beside somebody. It is not written any more.
        OldOffset(OldOffset) = 138,
        /// Puts them elsewhere if they do not get on.
        Stuck(Box<Stuck>) = 139,
        /// Lets them go along with a part of something else.
        Attached = 141,
    }
}

fields! {
    /// What bends the movement of animations.
    pub struct Bending {
        /// How the one is bent that plays.
        pub correction: Correction,
        /// How far it has moved them.
        pub movement: [f32; 3],
        /// How far it has turned them.
        pub rotation: [f32; 3],
        /// How fast they moved in the last frame, along each axis.
        pub velocity: [f32; 3],
        /// How fast they turned in the last frame.
        pub turning: f32,
    }

    /// Who looks after the path.
    pub struct PathKeeping {
        /// How far that is, by the numbers of the original. 1 says that the path is still being looked for. The
        /// original then asks for it again while it loads.
        pub state: u32,
        /// What was asked for.
        pub request: Shared<PathRequest>,
        /// The path.
        pub path: Shared<Path>,
    }

    /// Who decides where somebody goes.
    pub struct Planning {
        /// Whether they choose among what the helpers want in the next frame.
        pub chooses: bool,
        /// For how long something has been in their way.
        pub blocked_for: f32,
    }

    /// How somebody moved in the last frame.
    pub struct Aftermath {
        /// In which direction they were to go, as angles around each axis.
        pub direction: [f32; 3],
        /// How fast.
        pub speed: f32,
        /// How they were to turn.
        pub turn: [f32; 3],
        /// Where they were.
        pub place: [f32; 3],
        /// How they were turned.
        pub rotation: [f32; 3],
        /// How long the frame was.
        pub seconds: f32,
        /// How far they were to go, if that is known.
        pub wanted_way: Option<[f32; 3]>,
    }
}

kinds! {
    /// Somebody who brings the work of helpers together.
    pub enum Stage: u8 {
        /// What moves the body.
        Handling = 0,
        /// What looks after the path.
        PathKeeping(PathKeeping) = 1,
        /// What decides where to go.
        Planning(Planning) = 2,
        /// What looks back at the last frame.
        Aftermath(Aftermath) = 3,
        /// What bends animations.
        Bending(Box<Bending>) = 4,
    }
}
