//! Both maps of the Pip-Boy: that of the world, and that of what is around the player.
//!
//! - [`source`]: the markers as they are in the game now, as a part of the [tree](super::data).
//! - [`page`]: hands them to the movie, and does what the player wants on the map.
//! - [`way`]: what a marker stands at, if what it is for is behind doors.
//! - [`place`]: where something is on a map.
//! - [`doors`]: the doors of the local map.
//! - [`travel`]: why one cannot travel now.
//!
//! The picture of the local map comes from `f4_scene::local_map`.

pub mod doors;
pub mod page;
pub mod place;
pub mod source;
pub mod travel;
pub mod way;

use std::sync::Arc;

use f4_core::settings;
use f4_forms::{
    FormId, Forms, Link, keyword::Keyword, placed::PlacedObject, world::World, world_location::WorldLocation,
};
use f4_world::{
    ReferenceKey, References,
    places::{Atlas, linked::LocationLinks, locations::Locations},
    seen::SeenCells,
};
use glam::{Vec2, Vec3};

use self::way::{Goal, Way};

settings! {
    /// How markers are shown.
    pub struct Settings {
        /// How much higher or lower than the player something has to be for the map to say so.
        height_difference: f32 = Game("fQuestMarkerZDiffThreshold:Interface", 250.0),
        /// Doors that are farther above or below the player are not on the local map.
        door_height_difference: f32 = Game("fDoorMarkerHeightDiffLimit:Interface", 1024.0),
        /// How near a settlement of the player has to be for raiders to take it from the chosen one.
        raid_distance: f32 = Game("fPotentialVassalDistance", 50_000.0),
    }
}

/// One of the two maps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    /// The map of the world.
    World,
    /// The map of what is around the player.
    Local,
}

/// The parts of the game that the map reads by itself.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    /// All records.
    pub forms: &'a Forms,
    /// What is in the world now.
    pub references: &'a References,
    /// Which location is where.
    pub atlas: &'a Atlas,
    /// What became of locations.
    pub locations: &'a Locations,
    /// Which locations are linked, such as by supply lines.
    pub links: &'a LocationLinks,
    /// What the player saw.
    pub seen: &'a SeenCells,
}

/// The player, as the map shows them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    /// Which reference they are.
    pub key: ReferenceKey,
    /// The world that they were in last, while they are in a room.
    pub last_world: Option<Link<World>>,
    /// Where they were when they left that world, as on the map.
    pub last_outside: Option<Vec3>,
    /// Which way the camera looks, in radians.
    pub heading: f32,
    /// The direction of north in their cell, in radians. Only rooms have another than 0.
    pub north: f32,
}

/// An objective that the player follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Objective {
    /// Its quest.
    pub quest: FormId,
    /// Its text, with names filled in.
    pub text: Arc<str>,
    /// Where it leads to.
    pub targets: Vec<Goal>,
}

/// What the map shows of a settlement. Each is an actor value of its workbench.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettlementValue {
    /// `WorkshopPlayerOwnership`: not 0 if it is the player's.
    Owned,
    /// `WorkshopPopulation_DO`: how many people live there.
    Population,
    /// `WorkshopHappiness_DO`: how happy they are, in percent.
    Happiness,
}

/// Something that happened in the game and that the map has to show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// A marker of a place is different, such as when the player found it.
    Marker {
        /// Which one.
        marker: ReferenceKey,
        /// The marker that the player chose, when they look for settlements that raiders could take from there.
        chosen: Option<ReferenceKey>,
    },
    /// The player came to another world, so that the map may have other markers.
    Markers {
        /// Whether those that it has are no good any more.
        are_others: bool,
    },
    /// The player entered a cell.
    Cell,
    /// Another objective is shown, or followed, or has other targets.
    Quests,
    /// The marker that the player put on the map, or their power armor, is somewhere else.
    Goals,
    /// The camera of the local map shows another part.
    Camera,
    /// A location was cleared, or is not any more.
    Cleared(Link<WorldLocation>),
    /// A settlement is different.
    Settlement {
        /// Its marker on the map.
        marker: ReferenceKey,
        /// Its workbench.
        workbench: ReferenceKey,
        /// What is different.
        value: SettlementValue,
    },
}

/// Three corners of the part of the world that a map shows. Maps can be turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    /// At the top left.
    pub north_west: Vec2,
    /// At the top right.
    pub north_east: Vec2,
    /// At the bottom left.
    pub south_west: Vec2,
}

/// What the map has to know of the game, beyond what it reads by itself.
pub trait Guide {
    /// What it reads by itself.
    fn known(&self) -> Known<'_>;

    /// The player.
    fn player(&self) -> Player;

    /// Whether the markers of the player, of quests and of doors follow what happens. They do not while a menu pauses
    /// the game, and while V.A.T.S. has the camera.
    fn goes_on(&self) -> bool;

    /// What happened since the last frame, in its order.
    fn changes(&self) -> &[Change];

    /// The world whose map is shown: the outermost one around the player, or the one in `sWorldDefaultWorldSpace`.
    fn map_world(&self) -> Option<Link<World>>;

    /// The markers of places on that map, whether the player knows them or not.
    fn travel_markers(&self) -> &[ReferenceKey];

    /// What is in the room with the player, or in each square of land around them that is loaded.
    fn contents_around(&self) -> Vec<&[ReferenceKey]>;

    /// The record of something in the world.
    fn record(&self, reference: ReferenceKey) -> Option<&PlacedObject>;

    /// Whether something in the world has a keyword now.
    fn has_keyword(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool;

    /// The actor value of a workbench for something that the map shows.
    fn settlement_value(&self, workbench: ReferenceKey, value: SettlementValue) -> f32;

    /// How many people a settlement has before anything changes that for a while.
    fn base_population(&self, workbench: ReferenceKey) -> f32;

    /// The shown objectives of all quests that the player follows, with the texts that the quests have now. Those
    /// without a target whose marker leads somewhere are left out.
    fn objectives(&self) -> Vec<Objective>;

    /// The marker that the player put on the map.
    fn own_marker(&self) -> Option<Goal>;

    /// The power armor that the player used last.
    fn power_armor(&self) -> Option<Goal>;

    /// The way from the player to a world, as far as they may go.
    fn way_out(&self, to: Link<World>) -> Option<Way>;

    /// The way from one thing to another, as far as the player may go.
    fn way_between(&self, from: ReferenceKey, to: ReferenceKey) -> Option<Way>;

    /// The corners of the local map, if its camera is there.
    fn local_corners(&self) -> Option<Corners>;
}

/// The names of all values in the tree. The app for the phone knew them as well.
mod names {
    use std::sync::LazyLock;

    use f4_core::name::Name;

    macro_rules! names {
        ($($constant:ident = $name:literal;)*) => {
            $(pub static $constant: LazyLock<Name> = LazyLock::new(|| Name::new($name));)*
        };
    }
    names! {
        WORLD_NAME = "CurrWorldspace";
        CELL_NAME = "CurrCell";
        WORLD_IMAGE = "WorldMapTexture";
        LOCAL = "Local";
        WORLD = "World";

        PLAYER = "Player";
        OWN_MARKER = "Custom";
        POWER_ARMOR = "PowerArmor";
        CORNERS = "Extents";
        PLACES = "Locations";
        QUESTS = "Quests";
        DOORS = "Doors";

        NAME = "Name";
        KIND = "Type";
        X = "X";
        Y = "Y";
        HEIGHT = "Height";
        ROTATION = "Rotation";
        IS_VISIBLE = "Visible";
        IS_DISCOVERED = "Discovered";
        MARKER_ID = "LocationMarkerFormId";
        LOCATION_ID = "LocationFormId";
        IS_CLEARED = "ClearedStatus";
        IS_OWNED = "WorkshopOwned";
        POPULATION = "WorkshopPopulation";
        HAPPINESS = "WorkshopHappinessPct";
        IS_SHARED = "Shared";
        IS_ON_DOOR = "OnDoor";
        QUEST_IDS = "QuestId";

        NORTH_WEST_X = "NWX";
        NORTH_WEST_Y = "NWY";
        NORTH_EAST_X = "NEX";
        NORTH_EAST_Y = "NEY";
        SOUTH_WEST_X = "SWX";
        SOUTH_WEST_Y = "SWY";
    }
}
