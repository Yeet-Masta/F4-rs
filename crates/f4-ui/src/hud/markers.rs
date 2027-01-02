//! Markers of the compass and the map.
//!
//! A [`Marker`] is made anew in each frame for everything that the player should find: where it is from the player, and
//! what the HUD's movie draws for it. The movie has a frame or a symbol with each name, so a movie of a mod needs the
//! same names.

use std::f32;

use f4_core::{maths::raw_heading, settings::settings};
use f4_world::ReferenceKey;
use glam::{Vec3, Vec4};

use crate::names::{Named, named};

named! {
    /// What a marker of the map stands for. Its name is that of the symbol in the movie.
    pub enum Kind {
        /// A cave.
        Cave = "CaveMarker",
        /// A city.
        City = "CityMarker",
        /// Diamond City.
        DiamondCity = "DiamondCityMarker",
        /// A camp.
        Encampment = "EncampmentMarker",
        /// A factory.
        Factory = "FactoryMarker",
        /// A monument.
        Monument = "MonumentMarker",
        /// A station of the metro.
        Metro = "MetroMarker",
        /// A military base.
        MilitaryBase = "MilitaryBaseMarker",
        /// A landmark.
        Landmark = "LandmarkMarker",
        /// An office building.
        Office = "OfficeMarker",
        /// A town in ruins.
        TownRuins = "TownRuinsMarker",
        /// A part of the city in ruins.
        UrbanRuins = "UrbanRuinsMarker",
        /// Sanctuary Hills.
        SanctuaryHills = "SancHillsMarker",
        /// A settlement.
        Settlement = "SettlementMarker",
        /// A sewer.
        Sewer = "SewerMarker",
        /// A vault.
        Vault = "VaultMarker",
        /// An airfield.
        Airfield = "AirfieldMarker",
        /// Bunker Hill.
        BunkerHill = "BunkerHillMarker",
        /// A camper.
        Camper = "CamperMarker",
        /// Cars.
        Car = "CarMarker",
        /// A church.
        Church = "ChurchMarker",
        /// A country club.
        CountryClub = "CountryClubMarker",
        /// The Custom House Tower.
        CustomHouse = "CustomHouseMarker",
        /// A drive-in.
        DriveIn = "DriveInMarker",
        /// A highway above the ground.
        ElevatedHighway = "ElevatedHighwayMarker",
        /// Faneuil Hall.
        FaneuilHall = "FaneuilHallMarker",
        /// A farm.
        Farm = "FarmMarker",
        /// A filling station.
        FillingStation = "FillingStationMarker",
        /// A forest.
        Forested = "ForestedMarker",
        /// Goodneighbor.
        Goodneighbor = "GoodneighborMarker",
        /// A graveyard.
        Graveyard = "GraveyardMarker",
        /// A hospital.
        Hospital = "HospitalMarker",
        /// An industrial building with a dome.
        IndustrialDome = "IndustrialDomeMarker",
        /// An industrial building with chimneys.
        IndustrialStacks = "IndustrialStacksMarker",
        /// The Institute.
        Institute = "InstituteMarker",
        /// The Irish Pride shipyard.
        IrishPride = "IrishPrideMarker",
        /// A junkyard.
        Junkyard = "JunkyardMarker",
        /// An observatory.
        Observatory = "ObservatoryMarker",
        /// A pier.
        Pier = "PierMarker",
        /// A pond or lake.
        PondLake = "PondLakeMarker",
        /// A quarry.
        Quarry = "QuarryMarker",
        /// A place with radiation.
        RadioactiveArea = "RadioactiveAreaMarker",
        /// A radio tower.
        RadioTower = "RadioTowerMarker",
        /// Salem.
        Salem = "SalemMarker",
        /// A school.
        School = "SchoolMarker",
        /// A wrecked ship.
        Shipwreck = "ShipwreckMarker",
        /// A submarine.
        Submarine = "SubmarineMarker",
        /// Swan's Pond.
        SwanPond = "SwanPondMarker",
        /// The head of a synth.
        SynthHead = "SynthHeadMarker",
        /// A town.
        Town = "TownMarker",
        /// A place of the Brotherhood of Steel.
        BrotherhoodOfSteel = "BoSMarker",
        /// A townhouse.
        Brownstone = "BrownstoneMarker",
        /// A bunker.
        Bunker = "BunkerMarker",
        /// The Castle.
        Castle = "CastleMarker",
        /// A skyscraper.
        Skyscraper = "SkyscraperMarker",
        /// Libertalia.
        Libertalia = "LibertaliaMarker",
        /// A low building.
        LowRise = "LowRiseMarker",
        /// A place of the Minutemen.
        Minutemen = "MinutemenMarker",
        /// A police station.
        PoliceStation = "PoliceStationMarker",
        /// The Prydwen.
        Prydwen = "PrydwenMarker",
        /// A place of the Railroad.
        RailroadFaction = "RailroadFactionMarker",
        /// A railway.
        Railroad = "RailroadMarker",
        /// A satellite dish.
        Satellite = "SatelliteMarker",
        /// The Sentinel site.
        Sentinel = "SentinelMarker",
        /// The USS Constitution.
        UssConstitution = "USSConstitutionMarker",
        /// The Mechanist's lair.
        Mechanist = "MechanistMarker",
        /// A settlement of raiders.
        RaiderSettlement = "RaiderSettlementMarker",
        /// A settlement that raiders rule.
        VassalSettlement = "VassalSettlementMarker",
        /// A settlement that raiders could rule.
        PotentialVassalSettlement = "PotentialVassalSettlementMarker",
        /// The bottling plant of Nuka-World.
        BottlingPlant = "BottlingPlantMarker",
        /// The Galactic Zone of Nuka-World.
        Galactic = "GalacticMarker",
        /// The middle of Nuka-World.
        Hub = "HubMarker",
        /// The Kiddie Kingdom of Nuka-World.
        KiddieKingdom = "KiddieKingdomeMarker",
        /// The monorail of Nuka-World.
        Monorail = "MonorailMarker",
        /// Rides.
        Rides = "RidesMarker",
        /// The Safari Adventure of Nuka-World.
        Safari = "SafariMarker",
        /// Dry Rock Gulch in Nuka-World.
        WildWest = "WildWestMarker",
        /// Any other place.
        PointOfInterest = "POIMarker",
        /// A place of the Disciples.
        Disciples = "DisciplesMarker",
        /// A place of the Operators.
        Operators = "OperatorsMarker",
        /// A place of the Pack.
        Pack = "PackMarker",
        /// A door on the local map.
        Door = "DoorMarker",
        /// Where a quest leads to.
        Quest = "QuestMarker",
        /// Like [`Self::Door`], with another number.
        OtherDoor = "DoorMarker",
        /// Like [`Self::Quest`], with another number.
        OtherQuest = "QuestMarker",
        /// Where the player put a marker.
        PlayerSet = "PlayerSetMarker",
        /// Where the player is.
        Player = "PlayerLocMarker",
        /// The player's power armor.
        PowerArmor = "PowerArmorLocMarker",
        /// Dogmeat.
        Dogmeat = "DogmeatMarker",
        /// A companion.
        Companion = "TeammateMarker",
    }
}

impl Kind {
    /// The kind with this number in a plugin.
    pub fn from_number(number: u16) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    /// The music for finding a place that has none of its own.
    pub const USUAL_SOUND: &str = "MUSDiscoveryGeneric";

    /// The editor ID of the music that plays when the player finds such a place.
    pub fn discovery_sound(self) -> &'static str {
        match self {
            Self::Cave | Self::Metro | Self::Sewer => "MUSDiscoveryDungeon",
            Self::City | Self::DiamondCity => "MUSDiscoveryCity",
            Self::TownRuins
            | Self::Settlement
            | Self::Goodneighbor
            | Self::Town
            | Self::RaiderSettlement
            | Self::VassalSettlement
            | Self::PotentialVassalSettlement
            | Self::BottlingPlant
            | Self::Galactic
            | Self::Hub
            | Self::KiddieKingdom
            | Self::Monorail
            | Self::Rides
            | Self::Safari
            | Self::WildWest
            | Self::PointOfInterest
            | Self::Disciples
            | Self::Operators
            | Self::Pack => "MUSDiscoveryTown",
            Self::SanctuaryHills => "MUSDiscoveryTownSanctuaryReturn",
            Self::Airfield | Self::BrotherhoodOfSteel | Self::Prydwen => "MUSDiscoveryBrotherhood",
            Self::Institute | Self::SynthHead => "MUSDiscoveryInstitute",
            Self::Castle | Self::Minutemen => "MUSDiscoveryMinutemen",
            Self::RailroadFaction => "MUSDiscoveryRailroad",
            _ => Self::USUAL_SOUND,
        }
    }
}

/// What a marker shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// Where a quest leads to.
    Quest,
    /// The door on the way to where a quest leads to.
    QuestDoor,
    /// Where the player put a marker on the map.
    PlayerSet,
    /// An enemy.
    Enemy,
    /// A place on the map, if its reference says which one.
    Place(Option<Place>),
    /// The enemy that the player aims at.
    EnemyTargeted,
    /// The player's power armor.
    PowerArmor,
    /// Dogmeat.
    Dogmeat,
    /// A companion.
    Companion,
    /// Somebody whom the player has seen through a scope for recon.
    Recon,
}

/// A place that the compass and the map show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    /// What kind it is, unless a mod has one that the game does not know.
    pub kind: Option<Kind>,
    /// Whether the player can travel there.
    pub is_discovered: bool,
}

/// Whether something is higher or lower than the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Height {
    /// Much lower.
    Below,
    /// Not much higher or lower.
    Level,
    /// Much higher.
    Above,
}

settings! {
    /// How markers of quests and places are shown.
    pub struct Settings {
        /// How high above a door its marker is.
        door_height: f32 = Game("fDoorMarkerDisplayHeight:Interface", 64.0),
        /// How high above all other things their marker is.
        height: f32 = Game("fFloatQuestMarkerFloatHeight", 20.0),
        /// How much higher or lower than the player something has to be for the compass to say so.
        height_difference: f32 = Game("fQuestMarkerZDiffThreshold:Interface", 250.0),
        /// How many units of the game are one for the distances below.
        unit: f32 = Game("fArbUnits", 100.0),
        /// Up to which distance a quest's marker on the compass has its full size.
        quest_full_distance: f32 = Game("fQuestMarkerFullSizeDistance", 100.0),
        /// From which distance on it has its smallest size.
        quest_small_distance: f32 = Game("fQuestMarkerMinSizeDistance", 150.0),
        /// Its full size, in percent.
        quest_full_size: f32 = Game("fMapQuestMarkerMaxPercentSize", 100.0),
        /// Its smallest size, in percent.
        quest_least_size: f32 = Game("fQuestMarkerMinPercentSize", 67.0),
        /// How high a place's marker on the compass is at 100 percent.
        place_height: f32 = Ini("fCompMarkerHeight:Interface", 18.0),
        /// Its size next to the player, in percent.
        place_full_size: f32 = Game("fMapMarkerMaxPercentSize", 130.0),
        /// Its size far away, in percent.
        place_least_size: f32 = Game("fMapMarkerMinPercentSize", 90.0),
        /// From which distance on it is as small and faint as it gets, in units of the game.
        place_far: i32 = Game("iMapMarkerFadeStartDistance", 7500),
        /// Up to which distance one sees all of it, in units of the game.
        place_near: i32 = Game("iMapMarkerFullAlphaDistance", 100),
        /// How much one sees of it far away, in percent.
        place_least_alpha: f32 = Game("fMapMarkerMinFadeAlpha", 40.0),
        /// Up to which distance one sees all of a marker that floats in the world, in units of the game.
        float_full_distance: f32 = Game("fFloatQuestMarkerMinDistance", 1000.0),
        /// From which distance on one does not see it.
        float_most_distance: f32 = Game("fFloatQuestMarkerMaxDistance", 2000.0),
    }
}

/// All of something, in percent.
const ALL: f32 = 100.0;

/// Something in the world that gets a marker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// Which one it is.
    pub reference: ReferenceKey,
    /// Where it is.
    pub position: Vec3,
    /// Where it is shown, which can be the middle or the head of it.
    pub shown_at: Vec3,
    /// Whether it is a door that leads to another place.
    pub is_passage: bool,
}

/// From where the player looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewer {
    /// Where the player is.
    pub position: Vec3,
    /// The direction of north in the player's cell, in radians. Only cells inside have another than 0.
    pub north: f32,
}

/// Something that the compass shows, or that floats in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// What it is for.
    pub target: ReferenceKey,
    /// What it shows.
    pub icon: Icon,
    /// Where it floats in the world.
    pub position: Vec3,
    /// In which direction it is from the player, in radians. 0 is north, and a quarter turn is east.
    pub heading: f32,
    /// The square of how far it is from the player. A marker that the player put on the map counts as being as high as
    /// the player.
    pub distance_squared: f32,
    /// How far it is, in the [unit](Settings::unit) of the settings.
    pub distance: f32,
    /// Whether it is higher or lower than the player.
    pub height: Height,
    /// Whether it also floats in the world.
    pub floats: bool,
    /// Whether it is for somebody who is hostile.
    pub is_hostile: bool,
}

impl Marker {
    /// Makes a marker that does not float and is not for an enemy.
    pub fn new(target: &Target, icon: Icon, viewer: &Viewer, settings: &Settings) -> Self {
        let lift = if target.is_passage { settings.door_height } else { settings.height };
        let way = target.position - viewer.position;
        let level_squared = way.x * way.x + way.y * way.y;
        // The map does not say how high the place is.
        let has_no_height = icon == Icon::PlayerSet;
        let distance_squared = if has_no_height { level_squared } else { level_squared + way.z * way.z };
        let height = if has_no_height {
            Height::Level
        } else if way.z > settings.height_difference {
            Height::Above
        } else if way.z < -settings.height_difference {
            Height::Below
        } else {
            Height::Level
        };
        Self {
            target: target.reference,
            icon,
            position: target.shown_at + Vec3::Z * lift,
            heading: raw_heading(way).map_or(0.0, |heading| heading + viewer.north),
            distance_squared,
            distance: distance_squared.sqrt() / settings.unit,
            height,
            floats: false,
            is_hostile: false,
        }
    }

    /// Whether another marker is for the same thing and shows the same, whatever kind of place it is.
    pub fn is_like(&self, other: &Self) -> bool {
        let same_icon = match (self.icon, other.icon) {
            (Icon::Place(_), Icon::Place(_)) => true,
            (one, other) => one == other,
        };
        self.target == other.target && same_icon
    }

    /// The frame of the movie for this kind of marker.
    pub fn frame(&self) -> &'static str {
        match self.icon {
            Icon::Quest => "Quest",
            Icon::QuestDoor => "QuestDoor",
            Icon::PlayerSet => "PlayerSet",
            Icon::Enemy => "Enemy",
            Icon::Place(_) | Icon::PowerArmor | Icon::Dogmeat | Icon::Companion => "Location",
            Icon::EnemyTargeted => "EnemyTargeted",
            Icon::Recon => "Recon",
        }
    }

    /// The frame inside of that one, which says what the player knows of a place, or how high anything else is. Empty
    /// for a place of which nothing is known.
    ///
    /// The cockpit of power armor does not tell heights.
    pub fn detail(&self, shows_cockpit: bool) -> &'static str {
        /// From this distance on, the height of what a quest wants does not matter.
        const FAR: f32 = 100.0;

        match self.icon {
            Icon::Place(None) => "",
            Icon::Place(Some(Place { is_discovered: false, .. })) => "Undiscovered",
            Icon::Place(Some(Place { is_discovered: true, .. })) => "Discovered",
            Icon::Quest | Icon::QuestDoor if self.distance >= FAR => "LevelWithPlayer",
            _ if shows_cockpit => "LevelWithPlayer",
            _ => match self.height {
                Height::Below => "BelowPlayer",
                Height::Level => "LevelWithPlayer",
                Height::Above => "AbovePlayer",
            },
        }
    }

    /// The symbol of the movie for a place, companions and power armor. Empty for everything else.
    pub fn symbol(&self) -> &'static str {
        let kind = match self.icon {
            Icon::Place(place) => place.and_then(|place| place.kind),
            Icon::PowerArmor => Some(Kind::PowerArmor),
            Icon::Dogmeat => Some(Kind::Dogmeat),
            Icon::Companion => Some(Kind::Companion),
            Icon::Quest | Icon::QuestDoor | Icon::PlayerSet | Icon::Enemy | Icon::EnemyTargeted | Icon::Recon => None,
        };
        kind.map_or("", Kind::text)
    }

    /// How large a quest's marker is on the compass, in percent.
    pub fn quest_size(&self, settings: &Settings) -> f32 {
        let Settings { quest_full_distance: near, quest_small_distance: far, .. } = *settings;
        let Settings { quest_full_size: full, quest_least_size: least, .. } = *settings;
        let size = (self.distance - near) / (far - near) * (least - full) + full;
        if size > full {
            full
        } else if size >= least {
            size
        } else {
            least
        }
    }

    /// How high the marker of a place is on the compass.
    pub fn place_size(&self, settings: &Settings) -> f32 {
        const PERCENT: f32 = 0.01;

        let far = square(settings.place_far);
        let nearness = (lower(self.distance_squared, far) - far) / (0.0 - far);
        let size = (settings.place_full_size - settings.place_least_size) * nearness + settings.place_least_size;
        PERCENT * settings.place_height * size
    }

    /// How much one sees of the marker of a place on the compass, in percent.
    pub fn place_alpha(&self, settings: &Settings) -> f32 {
        let [near, far] = [settings.place_near, settings.place_far].map(square);
        let least = settings.place_least_alpha;
        let nearness = (lower(self.distance_squared, far) - far) / (near - far);
        percent(nearness * (ALL - least) + least)
    }

    /// How much one sees of the marker that floats in the world, in percent. Those of quests fade with the distance.
    pub fn floating_alpha(&self, settings: &Settings) -> f32 {
        if !self.fades() {
            return ALL;
        }
        let Settings { float_full_distance: near, float_most_distance: far, .. } = *settings;
        percent((self.distance_squared.sqrt() - far) / (near - far) * ALL)
    }

    /// Where in the movie the marker floats, if one can see it.
    ///
    /// `on_screen` is where the camera sees [`Self::position`]: from 0 at the left to 1 at the right, from 0 at the
    /// bottom to 1 at the top, and how far it is in front of the camera. `area` is the part of the movie that one sees.
    pub fn place_in_movie(&self, on_screen: Vec3, area: &Area, settings: &Settings) -> Option<[f32; 2]> {
        if self.fades() && self.distance_squared.sqrt() > settings.float_most_distance {
            return None;
        }
        let Area { first: [left, top], last: [right, bottom] } = *area;
        let x = (right - left) * on_screen.x + left;
        let y = (bottom - top) * (1.0 - on_screen.y) + top;
        let is_seen = (left..=right).contains(&x) && (top..=bottom).contains(&y) && on_screen.z >= 0.0;
        is_seen.then_some([x, y])
    }

    /// Whether the marker in the world is only there from near.
    fn fades(&self) -> bool {
        matches!(self.icon, Icon::Quest | Icon::QuestDoor)
    }
}

/// The square of a distance. What does not fit wraps, as in the original.
fn square(distance: i32) -> f32 {
    distance.wrapping_mul(distance) as f32
}

/// The lower one.
fn lower(distance: f32, limit: f32) -> f32 {
    if distance > limit { limit } else { distance }
}

/// Keeps a value between nothing and all. What is no number, as with settings that are all the same, is nothing.
fn percent(value: f32) -> f32 {
    if value > ALL {
        ALL
    } else if value >= 0.0 {
        value
    } else {
        0.0
    }
}

/// What the camera of the last frame saw, as far as things on the screen have to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Turns a place in the world into one on the screen: its rows are for the right, for up, for the depth, and for how
    /// far in front of the camera it is, by which the others are divided.
    pub world_to_screen: [Vec4; 4],
    /// The part of the screen that the camera fills: left, right, top and bottom, from 0 to 1. Upwards is positive.
    pub port: [f32; 4],
}

impl View {
    /// Nothing that is nearer to the camera than this can be shown.
    const NEAREST: f32 = 1e-5;

    /// Where on the screen a place is, as [`Marker::place_in_movie`] wants it, unless it is right at the camera.
    ///
    /// Places behind the camera are where they would be if they were as far in front of it, with a negative depth.
    pub fn place(&self, place: Vec3) -> Option<Vec3> {
        let [right, up, depth, ahead] = self.world_to_screen;
        let distance = ahead.x * place.x + ahead.y * place.y + ahead.z * place.z + ahead.w;
        let distance = if distance < 0.0 { -distance } else { distance };
        if distance <= Self::NEAREST {
            return None;
        }
        let share = 1.0 / distance;
        let along = |row: Vec4| row.y * place.y + row.x * place.x + row.z * place.z + row.w;
        let [x, y] = self.in_port([share * along(right), share * along(up)]);
        Some(Vec3::new(x, y, along(depth) * share))
    }

    /// Whether a place is on the screen, be it behind something or not.
    pub fn is_on_screen(&self, place: Vec3) -> bool {
        let along = |row: Vec4| place.x * row.x + place.y * row.y + place.z * row.z + row.w;
        let [right, up, _, ahead] = self.world_to_screen;
        let distance = along(ahead);
        let share = 1.0 / distance;
        distance > Self::NEAREST && [right, up].iter().all(|row| (-1.0..=1.0).contains(&(share * along(*row))))
    }

    /// From -1 to 1, as the camera has it, to the part of the screen.
    fn in_port(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [left, right, top, bottom] = self.port;
        [
            (right + left) * 0.5 + (right - left) * 0.5 * x,
            (bottom + top) * 0.5 + (top - bottom) * 0.5 * y,
        ]
    }
}

/// A part of a movie, in its own units to the right and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// The corner at the top left.
    pub first: [f32; 2],
    /// The corner at the bottom right.
    pub last: [f32; 2],
}

#[cfg(test)]
mod tests {
    use f4_world::ReferenceKey;
    use glam::Vec3;

    use super::{Area, Height, Icon, Kind, Marker, Place, Settings, Target, Viewer};

    fn marker(icon: Icon, position: Vec3) -> Marker {
        let target = Target { reference: ReferenceKey::default(), position, shown_at: position, is_passage: false };
        Marker::new(&target, icon, &Viewer { position: Vec3::ZERO, north: 0.0 }, &Settings::default())
    }

    #[test]
    fn a_marker_knows_the_way() {
        let east = marker(Icon::Quest, Vec3::new(300.0, 0.0, 400.0));
        assert_eq!((east.distance_squared, east.distance, east.height), (250_000.0, 5.0, Height::Above));
        assert_eq!(east.heading, std::f32::consts::FRAC_PI_2);
        assert_eq!(east.position.z, 420.0);
        // The player puts a marker on a map, which is flat.
        let flat = marker(Icon::PlayerSet, Vec3::new(300.0, 0.0, 400.0));
        assert_eq!((flat.distance, flat.height), (3.0, Height::Level));
    }

    #[test]
    fn markers_get_smaller_and_fainter() {
        let settings = Settings::default();
        let place = |distance| marker(Icon::Place(None), Vec3::X * distance);
        assert_eq!((place(0.0).place_size(&settings), place(0.0).place_alpha(&settings)), (23.4, 100.0));
        assert!((place(9_000.0).place_size(&settings) - 16.2).abs() < 1e-5);
        assert_eq!(place(9_000.0).place_alpha(&settings), 40.0);
        let quest = |distance| marker(Icon::Quest, Vec3::X * distance);
        assert_eq!([10_000.0, 12_500.0, 15_000.0].map(|it| quest(it).quest_size(&settings)), [100.0, 83.5, 67.0]);
        assert_eq!([900.0, 1_500.0, 2_100.0].map(|it| quest(it).floating_alpha(&settings)), [100.0, 50.0, 0.0]);
    }

    #[test]
    fn players_can_set_how_far_places_are_seen() {
        let settings = Settings { place_near: 1_000, place_far: 3_000, ..Settings::default() };
        let place = |distance| marker(Icon::Place(None), Vec3::X * distance);
        assert_eq!([1_000.0, 3_000.0, 4_000.0].map(|it| place(it).place_alpha(&settings)), [100.0, 40.0, 40.0]);
        // In the middle between the squares: 5 of 1 to 9.
        assert!((place(5_000_000.0_f32.sqrt()).place_alpha(&settings) - 70.0).abs() < 1e-4);
        assert!((place(3_000.0).place_size(&settings) - 16.2).abs() < 1e-5);
    }

    #[test]
    fn names_are_those_of_the_movie() {
        let place = Place { kind: Some(Kind::Vault), is_discovered: false };
        let vault = marker(Icon::Place(Some(place)), Vec3::X);
        assert_eq!((vault.frame(), vault.detail(false), vault.symbol()), ("Location", "Undiscovered", "VaultMarker"));
        let enemy = marker(Icon::Enemy, -Vec3::Z * 300.0);
        assert_eq!((enemy.frame(), enemy.detail(false), enemy.symbol()), ("Enemy", "BelowPlayer", ""));
        assert_eq!(enemy.detail(true), "LevelWithPlayer");
        assert_eq!(Kind::from_number(15), Some(Kind::Vault));
        assert_eq!(Kind::from_number(90), None);
    }

    #[test]
    fn what_is_behind_the_camera_does_not_float() {
        let area = Area { first: [0.0, 0.0], last: [1280.0, 720.0] };
        let quest = marker(Icon::Quest, Vec3::X);
        let place = |on_screen| quest.place_in_movie(on_screen, &area, &Settings::default());
        assert_eq!(place(Vec3::new(0.25, 0.75, 1.0)), Some([320.0, 180.0]));
        assert_eq!(place(Vec3::new(0.25, 0.75, -1.0)), None);
        assert_eq!(place(Vec3::new(1.25, 0.75, 1.0)), None);
    }
}
