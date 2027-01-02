//! What somebody does about what happens to them on the way, as their
//! [controller](crate::movement::controller::messages) tells it.

use f4_core::{maths, settings::settings};
use f4_forms::FormId;
use f4_navigation::PathPoint;
use glam::Vec3;

use crate::movement::{body::angles::quarter, controller::messages::Legs};

/// What matters when somebody gets a new path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NewPath {
    /// Whether the game looks at them closely.
    pub is_near: bool,
    /// Whether they think at all.
    pub thinks: bool,
    /// Whether they have faded out, and were about to go through a door.
    pub vanished_at_door: bool,
    /// Whether their animation has to end before they can go, and they are not at a door.
    pub plays_idle: bool,
    /// Whether they are the last one to leave a room that is locked up.
    pub leaves_locked_room: bool,
    /// Whom they have to tell to leave before that. This only counts while the player sleeps or waits.
    pub must_warn: Option<FormId>,
    /// Whether they use furniture, and not only begin or end that.
    pub uses_furniture: bool,
    /// Whether the way begins with an animation.
    pub needs_start: bool,
    /// Whether a save is being loaded.
    pub is_loading: bool,
    /// Whether they fight.
    pub fights: bool,
}

/// What comes of a [`NewPath`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnNewPath {
    /// They can be seen again.
    ShowAgain,
    /// Their animation ends at once.
    StopIdle,
    /// The room warns who stays in there from now on.
    LockRoom,
    /// They forget the path, and tell this one to leave the room.
    Warn(FormId),
    /// Whoever puts them elsewhere if they fail [hears of the path](crate::movement::agents::warp::Warp::begin_path).
    BeginWatching,
    /// They get up at once.
    GetUp,
    /// Whoever decides in a fight hears of the path.
    TellFighter,
}

impl NewPath {
    /// What is done, in this order. The player then also looks whether it is [too far](is_too_far_to_sit).
    pub fn deeds(&self) -> Vec<OnNewPath> {
        let warning = self.must_warn.filter(|_| self.leaves_locked_room && self.thinks);
        let gets_up = self.thinks && !self.is_near && self.uses_furniture && self.needs_start && !self.is_loading;
        [
            (self.is_near && self.vanished_at_door).then_some(OnNewPath::ShowAgain),
            (self.plays_idle && self.thinks).then_some(OnNewPath::StopIdle),
            self.leaves_locked_room.then_some(OnNewPath::LockRoom),
            warning.map(OnNewPath::Warn),
            Some(OnNewPath::BeginWatching),
            gets_up.then_some(OnNewPath::GetUp),
            self.fights.then_some(OnNewPath::TellFighter),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

settings! {
    /// When somebody reacts to what happens on the way.
    pub struct NewsSettings {
        /// The longest way to furniture that the player goes without being steered, in game units.
        longest_way_to_sit: f32 = Ini("fMaxDistanceToPathToFurniture:Pathing", 500.0),
        /// Who is so fast stumbles when they run into the player.
        big_bump_speed: f32 = Game("fBigBumpSpeed", 600.0),
    }
}

/// Whether the player gives up getting to furniture, as the way there is too long.
pub fn is_too_far_to_sit(points: &[PathPoint], settings: &NewsSettings) -> bool {
    let steps = points.windows(2).map(|pair| pair[0].position.distance(pair[1].position));
    steps.sum::<f32>() > settings.longest_way_to_sit
}

/// Somebody who ran into another one, or the other way round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collision {
    /// The way from one to the other.
    pub way: Vec3,
    /// Which way they look.
    pub heading: f32,
    /// How fast they go, in game units per second.
    pub speed: f32,
    /// Whether they were bumped into before, and have not forgotten it.
    pub is_bumped: bool,
    /// Whether they get out of the way of the other one right now.
    pub gets_aside: bool,
    /// Whether the other one is the mount of the player, or the player, steered by hand and not led by them.
    pub is_player: bool,
    /// Whether the other one sprints.
    pub other_sprints: bool,
    /// Whether they follow the player.
    pub follows_player: bool,
}

/// How hard somebody was bumped into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    /// They hardly notice it.
    Small,
    /// They stumble.
    Large,
}

/// What comes of a [`Collision`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stumble {
    /// Where the other one is, seen from them, in radians. It can be more than half a turn.
    pub direction: f32,
    /// How hard it counts from now on, if that changes.
    pub push: Option<Push>,
    /// What they do about it.
    pub reaction: Option<Push>,
}

impl Collision {
    /// What they do. Nothing if both are at the same place.
    pub fn stumble(&self, settings: &NewsSettings) -> Option<Stumble> {
        let direction = maths::heading(self.way)? - self.heading;
        let is_hard = (self.speed >= settings.big_bump_speed || self.other_sprints) && !self.follows_player;
        let reaction = match (self.is_player, is_hard) {
            (true, true) => Some(Push::Large),
            (true, false) => (!self.gets_aside).then_some(Push::Small),
            (false, _) => None,
        };
        let push = if reaction == Some(Push::Large) { reaction } else { (!self.is_bumped).then_some(Push::Small) };
        Some(Stumble { direction, push, reaction })
    }
}

/// What animations hear when legs change the direction in which they walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegSignal {
    /// The action that plays, by its place among the default objects.
    pub action: u32,
    /// The event that it sends.
    pub event: Option<&'static str>,
    /// A variable of the animations, and the quarter of a turn that it gets before.
    pub variable: Option<(&'static str, u32)>,
    /// Whether events of walking are held back from now on, if that changes.
    pub holds_events: Option<bool>,
}

impl LegSignal {
    /// What to tell them.
    pub fn of(legs: Legs) -> Self {
        /// The places of `ActionSyncCyclic`, and of those for ending it and for turning.
        const SYNC: u32 = 53;
        const TURN: u32 = 94;
        const RELEASE: u32 = 95;
        match legs {
            Legs::Keep(heading) => Self {
                action: SYNC,
                event: Some("CyclicFreeze"),
                variable: Some(("iSyncFreezeDirection", quarter(heading))),
                holds_events: Some(true),
            },
            Legs::BlendInto(heading) => Self {
                action: SYNC,
                event: Some("CyclicCrossBlend"),
                variable: Some(("iSyncBlendDirection", quarter(heading))),
                holds_events: Some(false),
            },
            Legs::Release => Self { action: RELEASE, event: None, variable: None, holds_events: Some(false) },
            Legs::Turn => Self { action: TURN, event: None, variable: None, holds_events: None },
        }
    }
}
