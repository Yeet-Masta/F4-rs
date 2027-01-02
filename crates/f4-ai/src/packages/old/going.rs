//! What people do who go somewhere in sight, and what they ask while they do it.

use f4_forms::FormId;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{deeds::Deed, trail::Footing};
use crate::{
    life::Movement,
    packages::{
        places::Space,
        tree::walk::order::{OnWay, Order, Where},
    },
};

/// A way that somebody wants to go in sight.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Where it leads, and what they do there.
    pub order: Order,
    /// Whether it has to lead all the way. Otherwise they also go as far as they can.
    pub is_whole: bool,
    /// Whether they run, whatever is usual for them.
    pub runs: bool,
    /// Whom they avoid on the way.
    pub avoids: Avoids,
    /// How fast the player goes, as a pace, if the game leads them. Such a way has two marks besides, of which nobody knows what
    /// they mean.
    pub player_pace: Option<f32>,
    /// How those land at its end who fly. Nothing if they do not land.
    pub landing: Option<Landing>,
}

impl Way {
    /// A way for who walks as usual.
    pub fn new(order: Order) -> Self {
        Self { order, is_whole: false, runs: false, avoids: Avoids::Everybody, player_pace: None, landing: None }
    }
}

/// Whom somebody avoids on a way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Avoids {
    /// Everybody, as is usual.
    Everybody,
    /// Nobody.
    Nobody,
    /// All but these.
    AllBut(Vec<ReferenceKey>),
}

/// How somebody lands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Landing {
    /// What they land at, if it is not just a place.
    pub at: Option<ReferenceKey>,
    /// Whether they crash there.
    pub crashes: bool,
    /// How they look for room around the goal. Nothing if they land right there.
    pub search: Option<Search>,
    /// How much higher or lower they can fly. Nothing if it is as usual.
    pub height: Option<HeightOffset>,
}

/// How somebody looks for room to land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Search {
    /// How large the circle is at first, in game units.
    pub radius: f32,
    /// How often they try.
    pub attempts: u16,
}

/// How much higher or lower somebody can fly on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeightOffset {
    /// At least and at most, in game units.
    pub range: [f32; 2],
    /// Whether that counts at all.
    pub is_used: bool,
}

impl HeightOffset {
    /// That of everybody who lands.
    pub const USUAL: Self = Self { range: [200.0, 400.0], is_used: false };
}

/// How fast somebody moves from now on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// Like this.
    As(Movement),
    /// As [`Trip`](crate::movement::speed::pace::Trip) says.
    ByDistance {
        /// The square of how far it is.
        distance: f32,
        /// The square of the distance at which who runs begins to walk.
        near: f32,
        /// The square of the distance at which who walks begins to run.
        far: f32,
        /// Whether an alarm is the reason.
        is_alarmed: bool,
        /// Whether they only travel, and do not follow.
        only_travels: bool,
    },
}

/// How somebody is as fast as the one whom they follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempo {
    /// Whom they follow, if it is a person.
    pub leader: Option<ReferenceKey>,
    /// How far from them they want to be, in game units.
    pub radius: f32,
    /// The square of how far they are.
    pub distance_squared: f32,
}

/// Somewhere to be at once, with everybody who follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    /// Where.
    pub place: Where,
    /// Which way they look, as an angle around the vertical axis.
    pub heading: f32,
}

/// Something that only people do who are in sight and go somewhere.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    /// Enter the list of somebody whom they follow.
    Join {
        /// The one.
        leader: ReferenceKey,
        /// How far behind they want to be, in game units.
        distance: f32,
    },
    /// Never do the package again that is about this.
    NeverAgain(ReferenceKey),
    /// Forget what the package is about, and begin again with its first step.
    Restart,
    /// Be somewhere else at once, and have their followers come along.
    Appear(Arrival),
    /// Get into the water, or out of it, where they stand.
    Change(Footing),
    /// Go this way from now on.
    Go(Way),
    /// Go there, as near as the package says, where nobody sees it.
    GoNear(Where),
    /// Land somewhere around this place, and go on with the way that they have already in all other things.
    LandAround {
        /// The place.
        goal: Where,
        /// How they look for room there.
        search: Search,
    },
    /// Do not hover any more.
    StopHovering,
    /// Die now, if that was only put off.
    Die,
    /// Move like this, and play the animation for it.
    Move {
        /// How.
        pace: Pace,
        /// Whether it counts for how they move that they are one who always runs.
        may_always_run: bool,
    },
    /// Be as fast as somebody else.
    KeepPace(Tempo),
    /// Turn to the player for a conversation.
    AddressPlayer,
    /// Remind the player that it is time to go.
    Remind,
}

/// Where a navigation mesh is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshPlace {
    /// The room or world.
    pub space: Space,
    /// Whether it is in the cell in which the one is who asks.
    pub is_in_own_cell: bool,
}

/// Somebody in sight who goes somewhere, and what they see. Others carry it out at once, so that the answers are those of
/// the moment.
pub trait Goer {
    /// Does something that people also do who are not in sight.
    fn act(&mut self, deed: Deed);
    /// Does something that only people in sight do.
    fn go(&mut self, deed: Move);
    /// How far they are with the way that they have now.
    fn on_way(&self) -> OnWay;
    /// Whether they move at all.
    fn is_moving(&self) -> bool;
    /// Whether they see somebody. Who did not look yet begins to, and does not see them until then.
    fn sees(&mut self, person: ReferenceKey) -> bool;
    /// Where a navigation mesh is, if it is loaded.
    fn place_of_mesh(&self, mesh: FormId) -> Option<MeshPlace>;
    /// Whether they are within a radius of a place, as [`Visitor::is_at`](crate::movement::body::place::Visitor::is_at)
    /// says without their own radius.
    fn is_at(&self, place: Vec3, radius: f32) -> bool;
}
