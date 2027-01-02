//! People go to the place of their package for [`Travel`](super::steps::Step::Travel), as long as the player looks at them
//! or is near. Who is further away is put there, which [`f4_navigation`] does.
//!
//! The package can lead them to furniture, which they use then, or to a mount, on which they get.

pub mod in_sight;
pub mod nearby;
mod to_seat;

use f4_core::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::going::Goer;
use crate::{
    life::{Flight, Movement, Weapon},
    packages::{
        rules::{flags::Speed, kind::Kind},
        tree::walk::order::Where,
    },
};

settings! {
    /// How exactly people get to where they go.
    pub struct Exactness {
        /// How near somebody has to be to where they sit down or get on, in game units.
        entry: f32 = Game("fAIMarkerDestinationRadius", 25.0),
        /// How near they go to furniture of which no model is there, in game units.
        furniture: f32 = Game("fAIFurnitureDestinationRadius", 25.0),
        /// How exactly they turn for furniture, in degrees.
        furniture_angle: f32 = Game("fFurnitureMarkerAngleTolerance", 1.0),
        /// How exactly they turn as a marker with a direction says, in degrees.
        heading_angle: f32 = Game("fHeadingMarkerAngleTolerance", 5.0),
        /// The same for a marker with an animation, in degrees.
        idle_angle: f32 = Game("fIdleMarkerAngleTolerance", 1.0),
        /// How fast the player goes to furniture, as a pace.
        player_pace: f32 = Game("fNormalizedSpeedForPlayerToPathToFurniture", 1.5),
    }
}

/// How far somebody is with sitting, sleeping or riding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Seated {
    /// They do none of it.
    #[default]
    No,
    /// They are about to, or about to stop.
    Changing,
    /// They sit, or ride.
    Sits,
    /// They sleep.
    Sleeps,
}

impl Seated {
    /// Whether they are on it, and not only on the way.
    pub fn is_settled(self) -> bool {
        matches!(self, Self::Sits | Self::Sleeps)
    }
}

/// Somebody who travels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traveler {
    /// Who they are.
    pub key: ReferenceKey,
    /// Where they are.
    pub place: Where,
    /// Which way they look, as an angle around the vertical axis.
    pub heading: f32,
    /// Which way they looked where the editor put them.
    pub first_heading: f32,
    /// How they move.
    pub movement: Movement,
    /// Whether they are the player.
    pub is_player: bool,
    /// Whether the game leads them, if they are the player.
    pub is_led: bool,
    /// Whether they can fly.
    pub can_fly: bool,
    /// Whether and how they fly now.
    pub flight: Flight,
    /// Whether they sit or sleep.
    pub seated: Seated,
    /// Whether they sit, sleep, or are about to. Who rides does not.
    pub is_on_furniture: bool,
    /// Where their weapon is.
    pub weapon: Weapon,
    /// Whether the player has sent them, and whether that was to ride. Nothing if nobody has.
    pub command: Option<Errand>,
    /// Whether they have anything to eat.
    pub has_food: bool,
    /// Whether something else turns them.
    pub is_turned: bool,
    /// Whether what they do first keeps them from their own package.
    pub is_interrupted: bool,
    /// Whether an animation of the package is over, and nothing else is to be done.
    pub is_idle_done: bool,
}

/// What the player has somebody do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Errand {
    /// Ride.
    Ride,
    /// Anything else.
    Other,
}

/// Where a package leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Destination {
    /// The place. Without a space, nobody can go there.
    pub place: Where,
    /// Whether that is in a room.
    pub is_indoors: bool,
    /// How near is near enough, in game units.
    pub radius: f32,
    /// Whether they are there.
    pub is_there: bool,
    /// What they go to, if it is a thing or a person.
    pub goal: Option<Goal>,
}

/// A thing or a person that somebody goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// What it is.
    pub key: ReferenceKey,
    /// Where it is.
    pub place: Where,
    /// Which way it looks, as an angle around the vertical axis.
    pub heading: f32,
    /// What kind of thing it is.
    pub kind: GoalKind,
    /// Whether its model is there.
    pub has_model: bool,
}

/// What kind of thing somebody goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GoalKind {
    /// Anything without a meaning of its own.
    Thing,
    /// Furniture.
    Furniture,
    /// Somebody whom one cannot ride.
    Person,
    /// Somebody whom one can ride.
    Mount {
        /// Whether they died, or lie there and cannot die.
        is_down: bool,
    },
    /// The usual marker, which does not say where to look.
    Marker,
    /// A marker that says where to look.
    HeadingMarker,
    /// A marker for an animation.
    IdleMarker,
    /// A marker for a place in the sky.
    SkyMarker,
    /// A marker for a place where somebody crashes who flies.
    CrashMarker,
}

impl Goal {
    /// Whether it is furniture.
    pub fn is_furniture(&self) -> bool {
        self.kind == GoalKind::Furniture
    }

    /// Whether it is somebody, whether one can ride them or not.
    pub fn is_person(&self) -> bool {
        matches!(self.kind, GoalKind::Person | GoalKind::Mount { .. })
    }
}

/// What a package says for who travels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Itinerary {
    /// Its kind.
    pub kind: Kind,
    /// Whether it is about somebody or something besides its place.
    pub has_target: bool,
    /// Whether it says where at all.
    pub has_place: bool,
    /// Whether that is the person themselves.
    pub is_own_place: bool,
    /// Whether it is where the editor put them.
    pub is_first_place: bool,
    /// Whether it has to be done to the end.
    pub must_complete: bool,
    /// Whether its speed is to be kept.
    pub keeps_speed: bool,
    /// Whether it is done once a day.
    pub is_daily: bool,
    /// Whether it lasts for so many hours.
    pub has_hours: bool,
    /// Whether they follow somebody to a place. Then they go to the second place.
    pub follows_to_place: bool,
    /// How fast to go, if the package says so.
    pub speed: Option<Speed>,
    /// Whether an alarm is the reason.
    pub is_alarm: bool,
    /// Whether they put their weapons off once they are there.
    pub disarms: bool,
}

/// Furniture or a mount that somebody is on, or on the way to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seat {
    /// What it is.
    pub furniture: Option<ReferenceKey>,
    /// The number of the place on it that they take, if they have chosen one.
    pub marker: Option<u32>,
    /// Where they begin to sit down.
    pub entry: Vec3,
    /// Which way they look there, or beside the mount.
    pub heading: f32,
    /// Where they begin to get on a mount.
    pub beside_mount: Vec3,
}

/// What somebody remembers who travels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Memory {
    /// The furniture.
    pub seat: Seat,
    /// What they go to if the package does not say it.
    pub found: Option<ReferenceKey>,
    /// Where the one was to whom they go when they last set out.
    pub last_seen: Vec3,
    /// Whether they have put their weapons off already.
    pub has_disarmed: bool,
    /// Whether the last animation for furniture worked.
    pub seat_worked: bool,
}

/// How somebody travels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// Whether the package is new, or tried again.
    pub is_new: bool,
    /// Whether they go on with the next step once they are there.
    pub ends: bool,
    /// How they move, if that does not depend on the distance.
    pub movement: Option<Movement>,
    /// Whether they go to the second place of the package.
    pub to_second: bool,
}

/// Something that only who travels does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TravelDeed {
    /// Give up the furniture that they are on the way to.
    LeaveSeat,
    /// Have this furniture or mount from now on.
    TakeSeat(ReferenceKey),
    /// Move like this from now on.
    SetMovement(Movement),
    /// Look to this direction at once.
    LookTo(f32),
    /// Be at a position at once, and look there.
    Stand {
        /// The position.
        position: Vec3,
        /// Which way they look.
        heading: f32,
    },
    /// Nothing holds them up any more, as the furniture would.
    PassThrough,
    /// The game leads the player from now on, or not any more.
    Lead(bool),
    /// Look to this point, as exactly as so many radians, or wherever they like.
    Face(Option<(Vec3, f32)>),
    /// Turn to this direction, as exactly as so many radians.
    Turn {
        /// Which way.
        heading: f32,
        /// How exactly. Nothing if it has to be exact.
        tolerance: Option<f32>,
    },
    /// Begin to sit down or to get into bed.
    Sit,
    /// Look for another package soon.
    ChooseSoon,
    /// Have no way any more.
    DropWay,
    /// Be new to where they are: so long they do not play animations.
    RestartIdling,
    /// Put their weapons off.
    Disarm,
    /// Go on with the last step of the package.
    SkipToEnd,
    /// Be on the furniture at once, as time passes faster while the player rests.
    SettleAtOnce {
        /// Whether that is a bed.
        sleeps: bool,
    },
}

/// Somebody who travels, and what they see.
pub trait Voyager: Goer {
    /// Does something that only who travels does.
    fn travel(&mut self, deed: TravelDeed);
    /// Chooses a place on the furniture of `seat`, and notes it there. Says whether one was found.
    fn find_entry(&mut self, seat: &mut Seat) -> bool;
    /// What a piece of furniture is.
    fn furniture(&self, furniture: ReferenceKey) -> Goal;
    /// Whether somebody uses a place on furniture. Who only has it for themselves does not count, and a place that nobody
    /// chose is free.
    fn is_taken(&self, furniture: ReferenceKey, marker: Option<u32>) -> bool;
    /// Whether the player walks to furniture of this kind, and is not put there at once.
    fn walks_to(&self, furniture: ReferenceKey) -> bool;
    /// Everybody in the [list](super::lists::FollowerLists) of the player.
    fn followers_of_player(&self) -> Vec<ReferenceKey>;
    /// Whether the way that they go now ends with landing.
    fn is_landing(&self) -> bool;
}

/// Forgets the furniture that somebody is on the way to.
fn leave_seat(seat: &mut Seat, them: &mut impl Voyager) {
    them.travel(TravelDeed::LeaveSeat);
    (seat.furniture, seat.marker) = (None, None);
}
