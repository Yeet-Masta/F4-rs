//! Putting the player somewhere else: into another room or world, by a door, by the map, for a script or from a save.
//!
//! Nobody is put elsewhere at once. Whoever wants it leaves a [`Request`] in [`Travel`], and [`Travel::go_on`] carries it
//! out at the start of a frame. What the rest of the game has to do for that comes as [`Deed`]s, one after the other, to
//! a [`Carrier`], who also answers what depends on the deeds before.
//!
//! - [`Request`]: where to, and how.
//! - [`Travel`]: what waits to be done. The steps of a journey are in the parts `arriving`, `fast` and `placing`.
//! - [`Stage`]: how far a journey is, which the rest of the game is [told](Stage::orders).
//! - [`SafePlace`]: where the player was last when all was well, and the borders of the world.
//! - [`areas_behind`]: what is loaded ahead near doors.
//! - [`FastFlight`]: weather and cells while the player flies.
//! - [`LastRooms`]: which of several rooms a door led to last.
//! - [`markers`]: the places on the map, and the marker of the player.

mod arriving;
mod carrier;
mod doors;
mod fast;
mod flight;
pub mod markers;
mod placing;
mod safe_place;
mod saved;
mod stage;

use f4_core::settings::settings;
use f4_forms::{Link, cell::Cell, world::World};
use f4_world::{ReferenceKey, cells::Place};
use glam::Vec3;

pub use self::{
    carrier::{Carrier, Deed, LandingSpot, Stand, Zone},
    doors::{Ahead, AheadSettings, DoorStep, LastRooms, NearDoor, areas_behind, walk_out_of},
    flight::{FastFlight, FlightChange},
    safe_place::{BorderSettings, Edge, SafePlace, Space, StepBack},
    saved::Finder,
    stage::{Order, RestMoment, Stage},
};

settings! {
    /// How the player travels over the map.
    pub struct TravelSettings {
        /// How many times faster they are then than on foot.
        speed: f32 = Game("fFastTravelSpeedMult", 1.0),
        /// Whether who flies lands at the goal, and is not put there.
        lands: bool = Ini("bAllowFlyMountedLiveFastTravel:GamePlay", true),
        /// Whether the game saves before it.
        saves: bool = Preferences("bSaveOnTravel", true),
    }
}

/// Where the player wants to be, and how they get there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    /// The world or room. With a [`marker`](Self::marker), it only counts as long as the player has no body.
    pub space: Option<Space>,
    /// Where they stand there.
    pub position: Vec3,
    /// Which way they look then, in radians.
    pub angle: Vec3,
    /// The marker on the map that they travel to. Time passes on the way then, and others come along.
    pub marker: Option<ReferenceKey>,
    /// A door of the room that they get to. What is behind it is loaded ahead.
    pub next_door: Option<ReferenceKey>,
    /// A door that they walk out of.
    pub walks_out_of: Option<ReferenceKey>,
    /// Furniture that they are on then.
    pub furniture: Option<ReferenceKey>,
    /// A script that waits for it.
    pub waiting: Option<u64>,
    /// Whether there is new weather. Usually there is.
    pub resets_weather: bool,
    /// Whether the game may save before they travel to a [`marker`](Self::marker).
    pub may_save: bool,
    /// Whether there is no loading screen. That is only possible for rooms.
    pub is_seamless: bool,
    /// Whether the sky changes slowly to that of the new place, and not at once.
    pub blends_sky: bool,
}

impl Request {
    /// To stand somewhere.
    pub fn to(space: Space, position: Vec3, angle: Vec3) -> Self {
        Self { space: Some(space), position, angle, resets_weather: true, may_save: true, ..Self::default() }
    }

    /// To travel to a marker on the map.
    pub fn to_marker(marker: ReferenceKey, stand: &Stand, may_save: bool) -> Self {
        Self {
            space: stand.place.map(Space::from),
            position: stand.position,
            angle: stand.angle,
            marker: Some(marker),
            resets_weather: true,
            may_save,
            ..Self::default()
        }
    }

    fn room(&self) -> Option<Link<Cell>> {
        match self.space {
            Some(Space::Room(room)) => Some(room),
            Some(Space::World(_)) | None => None,
        }
    }
}

/// Why the player goes to jail or comes out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Jail {
    /// They have to serve time.
    Inside,
    /// They paid, and are let go in front of the door.
    Outside,
}

/// Where the player will be put, and what is known about them for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Travel {
    /// Where to.
    queued: Option<Request>,
    /// Where to as soon as what they fly with is in the air.
    after_start: Option<Request>,
    /// Whether guards bring them to jail or out of it.
    pub jail: Option<Jail>,
    /// Whether the game saves once they are through a door. [`Travel::save_at_door`] asks for it.
    saves_at_door: bool,
    /// What they rode last.
    pub last_mount: Option<ReferenceKey>,
    /// Where they were outside before they went into a room, as the map shows it.
    pub outside: Vec3,
    /// Whether they are being put somewhere else just now.
    is_moving: bool,
    /// Whether they are traveling over the map just now.
    is_traveling: bool,
}

impl Travel {
    /// Asks for the player to be put elsewhere. Only the last request counts.
    pub fn request(&mut self, request: Request) {
        self.queued = Some(request);
    }

    /// Where the player will be put.
    pub fn requested(&self) -> Option<&Request> {
        self.queued.as_ref()
    }

    /// Where the player will be put once what they fly with is in the air.
    pub fn requested_in_air(&self) -> Option<&Request> {
        self.after_start.as_ref()
    }

    /// Takes over what a save or a test has for that.
    pub fn set_requested_in_air(&mut self, request: Option<Request>) {
        self.after_start = request;
    }

    /// Whether the game saves once the player is through the door.
    pub fn will_save_at_door(&self) -> bool {
        self.saves_at_door
    }

    /// Whether the player is being put somewhere else just now.
    pub fn is_moving(&self) -> bool {
        self.is_moving
    }

    /// Whether the player is traveling over the map just now.
    pub fn is_traveling(&self) -> bool {
        self.is_traveling
    }

    /// Lets the game save once the player is through the door, if it saves by itself. In survival mode it does not.
    pub fn save_at_door(&mut self, settings: &TravelSettings, is_survival: bool) {
        self.saves_at_door |= settings.saves && !is_survival;
    }
}

/// The square of land that a place in a world is in.
fn square(world: Link<World>, position: Vec3) -> Place {
    Place::Square(world, f4_world::cells::square_at(position.truncate()))
}
