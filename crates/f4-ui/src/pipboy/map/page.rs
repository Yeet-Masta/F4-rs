//! Shows both maps in the movie, and does what the player wants there.

use std::collections::HashMap;

use f4_core::{name::Name, settings};
use f4_forms::{FormId, Link, cell::Cell, world::World, world_location::WorldLocation};
use f4_platform::input::gamepad::Side;
use f4_world::{Message, MessageKind, Payload, ReferenceKey, world::Worldspace};
use glam::{Vec2, Vec3};

use super::{
    Change, Scope, names,
    travel::{Obstacle, Traveler, obstacle, survival_allows},
    way::are_related,
};
use crate::{
    hud::markers::Kind,
    menu::Reach,
    movie::{Object, Value},
    objects,
    pipboy::{
        data::{self, Entry, Group, Tree},
        menu::{Event, Host, Part, Request},
        names::PIPBOY,
    },
};

settings! {
    /// How the map moves.
    pub struct Settings {
        /// How fast a stick moves it, in pixels for each second.
        speed: f32 = Ini("fMapMoveSpeedMult_G:MapMenu", 65.0),
    }
}

/// The names for the marker that the player put on the map, and for their power armor. The movie translates them.
const OWN_MARKER: &str = "$PlayerSetMarkerName";
const POWER_ARMOR: &str = "$PowerArmorMarkerName";
/// The picture of the world for worlds that have none.
const USUAL_IMAGE: &str = r"Textures\Interface\Pip-Boy\WorldMap_d.dds";

/// Where the player puts a marker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Area {
    /// In a world.
    World(Link<World>),
    /// In a room.
    Room(Link<Cell>),
}

/// What the page wants of the game.
pub trait Mapmaker: Host + Traveler {
    /// Notes something that the map has to show, for the next [`changes`](super::Guide::changes).
    fn note(&mut self, change: Change);

    /// Says at the corner of the screen why the player cannot travel.
    fn explain(&mut self, obstacle: Obstacle);

    /// Puts the marker of the player somewhere, and finds the way there. A map does not say how high the place is.
    fn put_marker(&mut self, place: Vec2, area: Area);

    /// Takes the marker of the player away.
    fn remove_marker(&mut self);

    /// Makes sure that the movie finds the pictures `WorldMap`, which is this file, and `LocalMap`.
    fn prepare_pictures(&mut self, world: &str);

    /// How long the last frame took, in seconds. It does not matter whether the game is paused.
    fn real_seconds(&self) -> f32;
}

/// Shows [`Group::Map`].
#[derive(Debug, Default)]
pub struct MapPage {
    settings: Settings,
    /// What the map is in the movie, which registers it.
    map: Option<Object>,
    /// What the movie fills with markers and corners.
    info: Option<Object>,
    /// The quest that another page wants to be shown. It comes before `center_place`.
    center_quest: Option<u32>,
    /// The marker that another page wants to be shown, by the number of its form.
    center_place: Option<u32>,
    /// Whether the player has to be told at their first look at the map why they cannot travel.
    checks_travel: bool,
}

impl MapPage {
    /// A page that moves the map by these settings.
    pub fn new(settings: Settings) -> Self {
        Self { settings, ..Self::default() }
    }

    /// Calls a function of the map in the movie.
    fn invoke<E: Mapmaker>(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        // What the movie asks meanwhile reaches nobody, as for all that a page tells it.
        if let Some(map) = &self.map {
            reach.movie.invoke(map, function, arguments, &mut crate::movie::Nobody);
        }
    }

    /// Which map the movie shows.
    fn scope<E>(&self, info: &Object, reach: &mut Reach<'_, E>) -> Scope {
        const LOCAL: u32 = 1;
        if reach.movie.member(info, "CurrentTab").unsigned() == LOCAL { Scope::Local } else { Scope::World }
    }

    // What the player wants

    /// Says whether the player can travel, or tells them why not.
    fn can_travel<E: Mapmaker>(&self, to: Option<ReferenceKey>, reach: &mut Reach<'_, E>) -> bool {
        let found = obstacle(to, &*reach.engine);
        if let Some(obstacle) = found {
            reach.engine.explain(obstacle);
        }
        found.is_none()
    }

    fn travel<E: Mapmaker>(&self, marker: u32, reach: &mut Reach<'_, E>) {
        let Some(place) = place(marker, reach.engine) else { return };
        let to = key_of(place, reach.engine);
        if self.can_travel(to, reach) {
            reach.engine.pipboy().arm.destination = to;
            let message = Message { menu: *PIPBOY, kind: MessageKind::Hide, payload: Payload::None };
            reach.engine.messages().push(message);
        }
    }

    fn put_marker<E: Mapmaker>(&self, place: Vec2, reach: &mut Reach<'_, E>) {
        let Some(info) = self.info.clone() else { return };
        let scope = self.scope(&info, reach);
        let known = reach.engine.known();
        let player = reach.engine.player().key;
        let (area, place) = match scope {
            Scope::World => {
                let world =
                    reach.engine.map_world().and_then(|world| Some((world, Worldspace::new(world, known.forms)?)));
                let Some((link, world)) = world else { return };
                let place = place.extend(0.0);
                let is_moved = !super::place::has_fixed_size(&world.form().data);
                let place = if is_moved { world.from_map(place) } else { place };
                (Area::World(link), place)
            }
            // The place on the map is that in the world, also if its map is moved. The original does not think of that.
            Scope::Local => {
                let cell = known.references.get(player).and_then(|player| player.cell);
                let area = known.world_of(player).map(Area::World).or(cell.map(Area::Room));
                let Some(area) = area else { return };
                (area, place.extend(0.0))
            }
        };
        reach.engine.put_marker(Vec3::truncate(place), area);
    }

    /// Shows what another page asked for, or else the player, in the middle of the map.
    fn center<E: Mapmaker>(&mut self, scope: Scope, reach: &mut Reach<'_, E>) {
        let tree = &reach.engine.pipboy().tree;
        let (quest, place) = (self.center_quest.take(), self.center_place.take());
        let found = match (quest, place) {
            (Some(quest), _) => items(tree, scope, *names::QUESTS).find(|marker| {
                let quests = tree.member(*marker, *names::QUEST_IDS);
                let quests = quests.map_or(&[][..], |quests| tree.items(quests));
                quests.iter().any(|other| tree.value(*other) == Some(&data::Value::Unsigned(quest)))
            }),
            (None, Some(form)) => items(tree, Scope::World, *names::PLACES)
                .find(|marker| value(tree, *marker, *names::MARKER_ID) == Some(&data::Value::Unsigned(form))),
            (None, None) => None,
        };
        let center = found.or_else(|| member(tree, scope, *names::PLAYER));
        if (quest.is_some() || place.is_some()) && found.is_none() {
            reach.engine.request(Request::MenuSound("UIMenuCancel"));
        }
        if let Some(center) = center {
            self.invoke("SetCenterMarker", &[center.number().into()], reach);
        }
    }

    // What the movie shows

    fn show_markers<E: Mapmaker>(&self, scope: Scope, list: &Object, reach: &mut Reach<'_, E>) {
        objects::clear(reach.movie, list);
        match scope {
            Scope::World => show_places(list, reach),
            Scope::Local => show_doors(list, reach),
        }
        show_quests(scope, list, reach);
        let tree = &reach.engine.pipboy().tree;
        if let Some(player) = member(tree, scope, *names::PLAYER) {
            let turned = movie_value(tree, player, *names::ROTATION);
            let marker = Shown::new(player, "", Kind::Player, tree).with("rotation", turned);
            add(marker, list, reach);
        }
        for (name, title, kind) in
            [(*names::OWN_MARKER, OWN_MARKER, Kind::PlayerSet), (*names::POWER_ARMOR, POWER_ARMOR, Kind::PowerArmor)]
        {
            let tree = &reach.engine.pipboy().tree;
            let marker = member(tree, scope, name).filter(|marker| is_true(tree, *marker, *names::IS_VISIBLE));
            if let Some(marker) = marker.map(|marker| Shown::new(marker, title, kind, tree)) {
                add(marker, list, reach);
            }
        }
    }
}

impl<E: Mapmaker> Part<E> for MapPage {
    fn group(&self) -> Group {
        Group::Map
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        self.info = Some(info.clone());
        let scope = self.scope(info, reach);
        let [list, corners @ ..] = match scope {
            Scope::World => ["WorldMapMarkers", "WorldMapNWCorner", "WorldMapNECorner", "WorldMapSWCorner"],
            Scope::Local => ["LocalMapMarkers", "LocalMapNWCorner", "LocalMapNECorner", "LocalMapSWCorner"],
        };
        if let Value::Object(list) = reach.movie.member(info, list) {
            self.show_markers(scope, &list, reach);
        }
        let places = [
            [*names::NORTH_WEST_X, *names::NORTH_WEST_Y],
            [*names::NORTH_EAST_X, *names::NORTH_EAST_Y],
            [*names::SOUTH_WEST_X, *names::SOUTH_WEST_Y],
        ];
        for (corner, place) in corners.into_iter().zip(places) {
            let Value::Object(corner) = reach.movie.member(info, corner) else { continue };
            for (axis, name) in ["x", "y"].into_iter().zip(place) {
                let tree = &reach.engine.pipboy().tree;
                let extents = member(tree, scope, *names::CORNERS);
                let value = extents.map_or(Value::Undefined, |extents| movie_value(tree, extents, name));
                reach.movie.set_member(&corner, axis, value);
            }
        }
        let tree = &reach.engine.pipboy().tree;
        let map = tree.group(Group::Map);
        let place = match scope {
            Scope::World => *names::WORLD_NAME,
            Scope::Local => *names::CELL_NAME,
        };
        let texts = [("CurrLocationName", place), ("WorldMapTextureName", *names::WORLD_IMAGE)];
        let texts = texts.map(|(name, value)| (name, movie_value(tree, map, value)));
        for (name, text) in texts {
            reach.movie.set_member(info, name, text);
        }
    }

    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        let argument = arguments.first().unwrap_or(&Value::Undefined);
        let number = argument.unsigned();
        match function {
            "ShowQuestOnMap" => self.center_quest = (number != 0).then_some(number),
            "ShowWorkshopOnMap" => self.center_place = (number != 0).then_some(number),
            "RegisterMap" => {
                self.map = argument.object().cloned();
                self.invoke("onMapTexturesLoaded", &[], reach);
            }
            "UnregisterMap" => self.map = None,
            "FastTravel" => self.travel(number, reach),
            "HasSetPlayerMarkerRequest" => {
                let has_marker = reach.engine.own_marker().is_some();
                self.invoke("HasSetPlayerMarker", &[has_marker.into()], reach);
            }
            "SetPlayerMarker" => {
                let place = [0, 1].map(|axis| arguments.get(axis).map_or(0.0, Value::number));
                self.put_marker(place.into(), reach);
            }
            "ClearPlayerMarker" => reach.engine.remove_marker(),
            "CenterMarkerRequest" => {
                self.center(if argument.is_true() { Scope::World } else { Scope::Local }, reach);
            }
            "CheckHardcoreModeFastTravel" => {
                let place = place(number, reach.engine).and_then(|place| key_of(place, reach.engine));
                return (number == ANYWHERE || survival_allows(place, &*reach.engine)).into();
            }
            "RefreshMapMarkers" => {
                let chosen = place(number, reach.engine).and_then(|place| key_of(place, reach.engine));
                for marker in reach.engine.travel_markers().to_vec() {
                    reach.engine.note(Change::Marker { marker, chosen });
                }
            }
            _ => {}
        }
        Value::Undefined
    }

    fn hear(&mut self, event: Event, reach: &mut Reach<'_, E>) {
        match event {
            Event::Opened => {
                let known = reach.engine.known();
                let is_outside = !known.is_in_room(reach.engine.player().key);
                let world = reach.engine.map_world().and_then(|world| Worldspace::new(world, known.forms));
                let image = world.and_then(|world| world.map_image()).filter(|image| !image.is_empty());
                let image = image.map_or_else(|| USUAL_IMAGE.to_owned(), |image| format!(r"Textures\{image}"));
                self.checks_travel = is_outside && reach.engine.survival().is_none();
                reach.engine.prepare_pictures(&image);
            }
            Event::Entered => {
                let mut has_places =
                    || items(&reach.engine.pipboy().tree, Scope::World, *names::PLACES).next().is_some();
                if std::mem::take(&mut self.checks_travel) && has_places() {
                    self.can_travel(None, reach);
                }
            }
            Event::Stick(side, [right, up]) => {
                let (function, speed) = match side {
                    Side::Left => ("OnLeftStickInput", self.settings.speed * reach.engine.real_seconds()),
                    Side::Right => ("OnRightStickInput", 1.0),
                };
                self.invoke(function, &[right, up].map(|way| (way * speed).into()), reach);
            }
            Event::Left | Event::Tab(_) | Event::ItemsChanged | Event::Closed => {}
        }
    }
}

/// The number of a marker for the question whether the player can travel at all.
const ANYWHERE: u32 = u32::MAX;

/// The marker of a place on the map of the world that has a number.
fn place(number: u32, engine: &mut impl Host) -> Option<Entry> {
    let marker = Entry::from_number(number);
    items(&engine.pipboy().tree, Scope::World, *names::PLACES).find(|place| *place == marker)
}

/// What is in the world for the marker of a place.
fn key_of<E: Mapmaker>(place: Entry, engine: &mut E) -> Option<ReferenceKey> {
    let id = number(&engine.pipboy().tree, place, *names::MARKER_ID)?;
    engine.known().references.key(FormId(id))
}

// The tree

fn member(tree: &Tree, scope: Scope, name: Name) -> Option<Entry> {
    let side = match scope {
        Scope::World => *names::WORLD,
        Scope::Local => *names::LOCAL,
    };
    tree.member(tree.member(tree.group(Group::Map), side)?, name)
}

fn items(tree: &Tree, scope: Scope, name: Name) -> impl Iterator<Item = Entry> {
    member(tree, scope, name).map_or(&[][..], |list| tree.items(list)).iter().copied()
}

fn value(tree: &Tree, object: Entry, name: Name) -> Option<&data::Value> {
    tree.value(tree.member(object, name)?)
}

fn movie_value(tree: &Tree, object: Entry, name: Name) -> Value {
    value(tree, object, name).map_or(Value::Undefined, Value::from)
}

fn is_true(tree: &Tree, object: Entry, name: Name) -> bool {
    value(tree, object, name) == Some(&data::Value::Bool(true))
}

fn number(tree: &Tree, object: Entry, name: Name) -> Option<u32> {
    match value(tree, object, name)? {
        data::Value::Unsigned(number) => Some(*number),
        _ => None,
    }
}

// Markers of the movie

/// What the movie gets to know of a marker.
struct Shown(Vec<(&'static str, Value)>);

impl Shown {
    /// What all markers have.
    fn new(marker: Entry, title: impl Into<Value>, kind: impl Into<u32>, tree: &Tree) -> Self {
        let values = vec![
            ("arrayIndex", marker.number().into()),
            ("name", title.into()),
            ("type", kind.into().into()),
            ("x", movie_value(tree, marker, *names::X)),
            ("y", movie_value(tree, marker, *names::Y)),
        ];
        Self(values).with_member("heightState", marker, *names::HEIGHT, tree)
    }

    fn with(mut self, name: &'static str, value: Value) -> Self {
        self.0.push((name, value));
        self
    }

    /// Adds a value of the tree, if the marker has it.
    fn with_member(self, name: &'static str, marker: Entry, member: Name, tree: &Tree) -> Self {
        match value(tree, marker, member) {
            Some(value) => self.with(name, value.into()),
            None => self,
        }
    }
}

impl From<Kind> for u32 {
    /// The number of a kind in plugins and in movies.
    fn from(kind: Kind) -> Self {
        kind as Self
    }
}

/// Adds a marker to a list of the movie.
fn add<E>(marker: Shown, list: &Object, reach: &mut Reach<'_, E>) {
    let object = reach.movie.create_object(None);
    if let Some(object) = object.object() {
        for (name, value) in marker.0 {
            reach.movie.set_member(object, name, value);
        }
    }
    objects::push(reach.movie, list, object);
}

fn show_doors<E: Mapmaker>(list: &Object, reach: &mut Reach<'_, E>) {
    let tree = &reach.engine.pipboy().tree;
    let doors = items(tree, Scope::Local, *names::DOORS).filter(|door| is_true(tree, *door, *names::IS_VISIBLE));
    let doors = doors.map(|door| Shown::new(door, movie_value(tree, door, *names::NAME), Kind::Door, tree));
    for door in doors.collect::<Vec<_>>() {
        add(door, list, reach);
    }
}

fn show_quests<E: Mapmaker>(scope: Scope, list: &Object, reach: &mut Reach<'_, E>) {
    let tree = &reach.engine.pipboy().tree;
    let markers = items(tree, scope, *names::QUESTS).map(|marker| {
        let kind = if is_true(tree, marker, *names::IS_ON_DOOR) {
            Kind::OtherDoor
        } else if is_true(tree, marker, *names::IS_SHARED) {
            Kind::OtherQuest
        } else {
            Kind::Quest
        };
        Shown::new(marker, movie_value(tree, marker, *names::NAME), kind, tree)
    });
    for marker in markers.collect::<Vec<_>>() {
        add(marker, list, reach);
    }
}

fn show_places<E: Mapmaker>(list: &Object, reach: &mut Reach<'_, E>) {
    let tree = &reach.engine.pipboy().tree;
    let places: Vec<_> =
        items(tree, Scope::World, *names::PLACES).filter(|place| is_true(tree, *place, *names::IS_VISIBLE)).collect();
    let mut shown: Vec<_> = places.iter().map(|&place| shown_place(place, tree)).collect();
    let mut by_location = HashMap::new();
    let mut by_marker = HashMap::new();
    for (index, place) in (0_u32..).zip(&places) {
        for (name, found) in [(*names::LOCATION_ID, &mut by_location), (*names::MARKER_ID, &mut by_marker)] {
            if let Some(id) = number(tree, *place, name) {
                found.entry(id).or_insert(index);
            }
        }
    }
    let links = supply_lines(&by_location, &by_marker, &*reach.engine);
    for (index, place) in (0_u32..).zip(&mut shown) {
        let to: Vec<Value> = links.iter().filter(|link| link[0] == index).map(|link| link[1].into()).collect();
        if !to.is_empty() {
            let to = reach.movie.create_array(&to);
            place.0.push(("workshopLinkedLocs", to));
        }
    }
    for place in shown {
        add(place, list, reach);
    }
}

fn shown_place(place: Entry, tree: &Tree) -> Shown {
    let kind = number(tree, place, *names::KIND).unwrap_or_default();
    Shown::new(place, movie_value(tree, place, *names::NAME), kind, tree)
        .with("undiscovered", (!is_true(tree, place, *names::IS_DISCOVERED)).into())
        .with_member("dungeonCleared", place, *names::IS_CLEARED, tree)
        .with_member("workshopOwned", place, *names::IS_OWNED, tree)
        .with_member("workshopPopulation", place, *names::POPULATION, tree)
        .with_member("workshopHappyPct", place, *names::HAPPINESS, tree)
}

/// Between which markers there are lines because settlements share what they have. Each is by its place in the list.
///
/// A settlement that is not on this map counts as being where the door to it is.
fn supply_lines<E: Mapmaker>(
    by_location: &HashMap<u32, u32>,
    by_marker: &HashMap<u32, u32>,
    engine: &E,
) -> Vec<[u32; 2]> {
    let known = engine.known();
    let keyword = known.forms.named(Name::new("WorkshopLocationShareResourcesKeyword"));
    let keyword = keyword.and_then(|object| known.forms.default_objects.get(object)?.data.form);
    let Some(keyword) = keyword.map(|keyword| Link::new(keyword.id)) else { return Vec::new() };
    let on_map = |location: Link<WorldLocation>| by_location.get(&location.id.0).copied();
    let at_door = |from, to| {
        let door = door_to(from, to, engine)?;
        let location = known.atlas.location_of(door, known.references, known.forms)?;
        by_marker.get(&known.forms.get(location)?.data.marker?.id.0).copied()
    };
    let pairs = known.links.pairs(keyword).iter().filter_map(|&[one, other]| match (on_map(one), on_map(other)) {
        (Some(one), Some(other)) => Some([one, other]),
        (Some(index), None) => Some([index, at_door(one, other)?]),
        (None, Some(index)) => Some([at_door(other, one)?, index]),
        (None, None) => None,
    });
    pairs.collect()
}

/// The last door on the way from a location to another one that is still in a world that has to do with the first.
fn door_to<E: Mapmaker>(from: Link<WorldLocation>, to: Link<WorldLocation>, engine: &E) -> Option<ReferenceKey> {
    let known = engine.known();
    let marker = |location: Link<WorldLocation>| known.references.key(known.forms.get(location)?.data.marker?.id);
    let (from, to) = (marker(from)?, marker(to)?);
    let way = engine.way_between(from, to)?;
    let world = known.world_of(from);
    way.doors_outside().find(|door| are_related(known.world_of(*door), world, known.forms))
}
