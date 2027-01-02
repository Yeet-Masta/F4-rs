//! Keeps the markers of both maps in the tree as they are in the game.

use std::{
    collections::{HashMap, HashSet},
    f32::consts::PI,
};

use f4_core::name::Name;
use f4_forms::{FormId, Forms, Link, keyword::Keyword, world_location::WorldLocation};
use f4_world::{Reference, ReferenceKey, cells::Place, extra::MapMarker, places::square_at};
use glam::Vec3;

use super::{
    Change, Corners, Guide, Objective, Scope, Settings, SettlementValue, doors, names,
    place::{of_player, of_stand, on_map, world_corners},
    way::Stand,
};
use crate::{
    hud::markers::Kind,
    pipboy::data::{Entry, Group, New, Source, Tree, Value},
};

/// How high something is, in the tree and in the movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Height {
    /// As high as the player.
    Level = 1,
    /// Higher.
    Above = 2,
    /// Lower.
    Below = 3,
}

impl Height {
    fn of(height: f32, player: f32, settings: &Settings) -> Self {
        let difference = height - player;
        if difference > settings.height_difference {
            Self::Above
        } else if difference < -settings.height_difference {
            Self::Below
        } else {
            Self::Level
        }
    }
}

/// Fills [`Group::Map`].
#[derive(Debug, Default)]
pub struct MapSource {
    settings: Settings,
    labels: Option<Labels>,
    /// The markers of places that the map of the world has.
    places: HashMap<ReferenceKey, Entry>,
    /// The doors of the local map, in the order of their markers.
    doors: Vec<(ReferenceKey, Entry)>,
    world: Side,
    local: Side,
}

/// What both maps have.
#[derive(Debug, Default)]
struct Side {
    /// Its object in the tree. There is none before a game begins.
    entry: Option<Entry>,
    /// The markers of what quests lead to. None is there twice.
    quests: Vec<(Stand, Entry)>,
    /// Where the player is on this map.
    player: Vec3,
}

/// Labels that say what a settlement is. A game without them has no such settlements.
#[derive(Clone, Copy, Debug)]
struct Labels {
    /// What a workbench is for its location.
    workbench: Option<FormId>,
    /// A location that can be cleared.
    clearable: Option<Link<Keyword>>,
    raiders: Option<Link<Keyword>>,
    vassals: Option<Link<Keyword>>,
    /// The marker never shows whose the settlement is.
    excluded: Option<Link<Keyword>>,
}

impl Labels {
    fn new(forms: &Forms) -> Self {
        /// The key of "Keyword - ClearableLocation" in the list of default objects.
        const CLEARABLE: [u8; 4] = *b"KWDO";
        let named = |name| Some(forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?.id);
        let listed = forms.default_object_lists.iter().last().and_then(|list| *list.data.forms.get(&CLEARABLE)?);
        Self {
            workbench: named("WorkshopLocRefType_DO"),
            clearable: listed.map(|form| Link::new(form.id)),
            raiders: named("MapMarkerRaider_DO").map(Link::new),
            vassals: named("MapMarkerVassal_DO").map(Link::new),
            excluded: named("MapMarkerAlwaysExclude_DO").map(Link::new),
        }
    }
}

/// The settlement of a location.
#[derive(Clone, Copy, Debug)]
struct Settlement {
    /// Nothing if it is not in the world now.
    workbench: Option<ReferenceKey>,
}

impl MapSource {
    /// A source that shows markers by these settings.
    pub fn new(settings: Settings) -> Self {
        Self { settings, ..Self::default() }
    }

    fn side(&mut self, scope: Scope) -> &mut Side {
        match scope {
            Scope::World => &mut self.world,
            Scope::Local => &mut self.local,
        }
    }

    fn take(&mut self, change: Change, tree: &mut Tree, guide: &impl Guide) {
        match change {
            Change::Marker { marker, chosen } => self.update_place(marker, chosen, tree, guide),
            Change::Markers { are_others } => {
                if are_others {
                    self.places.clear();
                }
                if self.places.is_empty() {
                    self.fill_places(tree, guide);
                }
                self.show_world_corners(tree, guide);
            }
            Change::Cell => self.fill_doors(tree, guide),
            Change::Quests => self.show_quests_and_doors(tree, guide),
            Change::Goals => self.show_goals(tree, guide),
            Change::Camera => self.show_local_corners(tree, guide),
            Change::Cleared(location) => self.show_cleared(location, tree, guide),
            Change::Settlement { marker, workbench, value } => {
                let Some(&entry) = self.places.get(&marker) else { return };
                let number = guide.settlement_value(workbench, value);
                match value {
                    SettlementValue::Owned => set(tree, entry, *names::IS_OWNED, is_set(number)),
                    SettlementValue::Population => set(tree, entry, *names::POPULATION, whole(number)),
                    SettlementValue::Happiness => set(tree, entry, *names::HAPPINESS, number),
                }
            }
        }
    }

    // Places

    fn fill_places(&mut self, tree: &mut Tree, guide: &impl Guide) {
        let Some(list) = self.world.entry.and_then(|world| tree.member(world, *names::PLACES)) else { return };
        tree.clear(list);
        self.places.clear();
        for &marker in guide.travel_markers() {
            if let Some(entry) = self.add_place(marker, list, tree, guide) {
                self.places.insert(marker, entry);
            }
        }
    }

    fn add_place(&self, marker: ReferenceKey, list: Entry, tree: &mut Tree, guide: &impl Guide) -> Option<Entry> {
        let known = guide.known();
        let reference = known.references.get(marker)?;
        let flags = known.references.extra.map_markers.get(marker)?.flags;
        let record = guide.record(marker)?.marker.as_ref()?;
        let entry = tree.push(list, New::Object);
        tree.insert(entry, *names::NAME, record.name.as_deref().unwrap_or_default());
        tree.insert(entry, *names::KIND, u32::from(record.kind));
        tree.insert(entry, *names::X, 0.0);
        tree.insert(entry, *names::Y, 0.0);
        tree.insert(entry, *names::IS_VISIBLE, is_visible(reference, flags));
        tree.insert(entry, *names::IS_DISCOVERED, flags & MapMarker::CAN_TRAVEL != 0);
        tree.insert(entry, *names::MARKER_ID, reference.id().0);
        show_at(Stand::At(marker), entry, Scope::World, Vec3::ZERO, tree, guide);
        let Some(location) = first_location(marker, guide) else { return Some(entry) };

        tree.insert(entry, *names::LOCATION_ID, location.id.0);
        let labels = self.labels?;
        if can_be_cleared(location, &labels, known.forms) {
            tree.insert(entry, *names::IS_CLEARED, known.locations.is_cleared(Some(location)));
        }
        if let Some(workbench) = settlement(location, &labels, guide).and_then(|settlement| settlement.workbench) {
            if let Some(kind) = occupied_by(workbench, &labels, guide) {
                set(tree, entry, *names::KIND, u32::from(kind));
            }
            let value = |value| guide.settlement_value(workbench, value);
            tree.insert(entry, *names::IS_OWNED, is_set(value(SettlementValue::Owned)));
            tree.insert(entry, *names::POPULATION, whole(guide.base_population(workbench)));
            tree.insert(entry, *names::HAPPINESS, value(SettlementValue::Happiness));
        }
        Some(entry)
    }

    fn update_place(&self, marker: ReferenceKey, chosen: Option<ReferenceKey>, tree: &mut Tree, guide: &impl Guide) {
        let known = guide.known();
        let Some(&entry) = self.places.get(&marker) else { return };
        let (Some(reference), Some(extra)) =
            (known.references.get(marker), known.references.extra.map_markers.get(marker))
        else {
            return;
        };
        set(tree, entry, *names::IS_DISCOVERED, extra.flags & MapMarker::CAN_TRAVEL != 0);
        set(tree, entry, *names::IS_VISIBLE, is_visible(reference, extra.flags));
        if let Some(kind) = self.changed_kind(marker, chosen, entry, tree, guide) {
            set(tree, entry, *names::KIND, kind);
        }
        show_at(Stand::At(marker), entry, Scope::World, Vec3::ZERO, tree, guide);
    }

    /// The kind of place that a marker shows from now on, or nothing if that stays as it is.
    fn changed_kind(
        &self,
        marker: ReferenceKey,
        chosen: Option<ReferenceKey>,
        entry: Entry,
        tree: &Tree,
        guide: &impl Guide,
    ) -> Option<u32> {
        let (location, labels) = (first_location(marker, guide)?, self.labels?);
        let usual = u32::from(guide.record(marker)?.marker.as_ref()?.kind);
        let occupied = [Kind::RaiderSettlement, Kind::VassalSettlement].map(u32::from);
        let settlement = settlement(location, &labels, guide);
        if let Some(workbench) = settlement.and_then(|settlement| settlement.workbench) {
            if has(workbench, labels.excluded, guide) {
                return None;
            }
            let kind = occupied_by(workbench, &labels, guide).map_or(usual, u32::from);
            if occupied.contains(&kind) {
                return Some(kind);
            }
        } else {
            // Nobody can say who has a settlement while its workbench is not there.
            let now = tree.member(entry, *names::KIND).and_then(|kind| tree.value(kind));
            if occupied.iter().any(|kind| now == Some(&Value::Unsigned(*kind))) {
                return None;
            }
        }
        let is_threatened =
            settlement.is_some() && chosen.is_some_and(|chosen| self.can_raid(chosen, marker, &labels, guide));
        Some(if is_threatened { Kind::PotentialVassalSettlement.into() } else { usual })
    }

    /// Whether the chosen marker is that of raiders who are near enough to take the settlement of another one.
    fn can_raid(&self, chosen: ReferenceKey, other: ReferenceKey, labels: &Labels, guide: &impl Guide) -> bool {
        let position = |key| guide.known().references.get(key).map(|reference| reference.position);
        let (Some(from), Some(to)) = (position(chosen), position(other)) else { return false };
        let raiders = first_location(chosen, guide).and_then(|location| settlement(location, labels, guide));
        let has_raiders =
            raiders.and_then(|raiders| raiders.workbench).is_some_and(|bench| has(bench, labels.raiders, guide));
        has_raiders && chosen != other && to.distance(from) < self.settings.raid_distance
    }

    fn show_cleared(&self, location: Link<WorldLocation>, tree: &mut Tree, guide: &impl Guide) {
        let known = guide.known();
        if !self.labels.is_some_and(|labels| can_be_cleared(location, &labels, known.forms)) {
            return;
        }
        let is_cleared = known.locations.is_cleared(Some(location));
        for (&marker, &entry) in &self.places {
            if first_location(marker, guide) == Some(location) {
                set(tree, entry, *names::IS_CLEARED, is_cleared);
            }
        }
    }

    // The player

    fn move_player(&mut self, tree: &mut Tree, guide: &impl Guide) {
        let (known, player) = (guide.known(), guide.player());
        let world = known.world_of(player.key);
        if let Some(reference) = known.references.get(player.key) {
            self.local.player = on_map(reference.position, world, Scope::Local, known.forms);
        }
        self.world.player = of_player(world, None, guide).place;
        for side in [&self.local, &self.world] {
            if let Some(marker) = side.marker(*names::PLAYER, tree) {
                move_to(marker, side.player, tree);
            }
        }
    }

    fn turn_player(&self, tree: &mut Tree, guide: &impl Guide) {
        const FULL_CIRCLE: f32 = 360.0;
        /// `to_degrees` rounds its last digit the other way.
        const DEGREES: f32 = 180.0 / PI;
        let (known, player) = (guide.known(), guide.player());
        if known.references.get(player.key).is_none_or(|player| player.cell.is_none()) {
            return;
        }
        let turned = (player.heading + player.north) * DEGREES;
        let turned = if turned > FULL_CIRCLE {
            turned % FULL_CIRCLE
        } else if turned >= 0.0 {
            turned
        } else {
            turned % FULL_CIRCLE + FULL_CIRCLE
        };
        for side in [&self.local, &self.world] {
            if let Some(marker) = side.marker(*names::PLAYER, tree) {
                set(tree, marker, *names::ROTATION, turned);
            }
        }
    }

    // What the player looks for

    fn show_goals(&self, tree: &mut Tree, guide: &impl Guide) {
        let goals = [(*names::OWN_MARKER, guide.own_marker()), (*names::POWER_ARMOR, guide.power_armor())];
        for (name, goal) in goals {
            for (scope, side) in [(Scope::Local, &self.local), (Scope::World, &self.world)] {
                let Some(marker) = side.marker(name, tree) else { continue };
                let stand = goal.as_ref().and_then(|goal| goal.stand(scope, false, guide));
                set(tree, marker, *names::IS_VISIBLE, stand.is_some());
                let Some(stand) = stand else { continue };
                if let Some(place) = show_at(stand, marker, scope, self.world.player, tree, guide)
                    // A map does not say how high a place is that somebody marked there.
                    && name == *names::POWER_ARMOR
                {
                    self.show_height(marker, place, side.player, tree);
                }
            }
        }
    }

    fn show_height(&self, marker: Entry, place: Vec3, player: Vec3, tree: &mut Tree) {
        set(tree, marker, *names::HEIGHT, Height::of(place.z, player.z, &self.settings) as u32);
    }

    fn show_quests_and_doors(&mut self, tree: &mut Tree, guide: &impl Guide) {
        let objectives = guide.objectives();
        self.show_quests(Scope::Local, &objectives, tree, guide);
        self.show_quests(Scope::World, &objectives, tree, guide);
        self.show_doors(tree, guide);
    }

    fn show_quests(&mut self, scope: Scope, objectives: &[Objective], tree: &mut Tree, guide: &impl Guide) {
        let on_world_map = self.world.player;
        let player = self.side(scope).player;
        let Some(list) = self.side(scope).entry.and_then(|side| tree.member(side, *names::QUESTS)) else { return };
        let mut shown = HashSet::new();
        for objective in objectives {
            for target in &objective.targets {
                let Some(stand) = target.stand(scope, true, guide) else { continue };
                let Some(place) = of_stand(stand, scope, on_world_map, guide) else { continue };
                let is_shared = shown.contains(&stand);
                let marker = self.quest_marker(scope, stand, objective.quest, is_shared, list, tree, guide);
                set(tree, marker, *names::IS_SHARED, is_shared);
                if !is_shared {
                    set(tree, marker, *names::NAME, &*objective.text);
                    move_to(marker, place, tree);
                    self.show_height(marker, place, player, tree);
                }
                shown.insert(stand);
            }
        }
        self.side(scope).quests.retain(|(stand, marker)| {
            let is_shown = shown.contains(stand);
            if !is_shown && let Some(index) = tree.items(list).iter().position(|item| item == marker) {
                tree.remove_at(list, index);
            }
            is_shown
        });
    }

    /// The marker for what quests lead to at one place, which notes that this quest does.
    #[expect(clippy::too_many_arguments, reason = "the tree, the game and one marker")]
    fn quest_marker(
        &mut self,
        scope: Scope,
        stand: Stand,
        quest: FormId,
        is_shared: bool,
        list: Entry,
        tree: &mut Tree,
        guide: &impl Guide,
    ) -> Entry {
        let side = self.side(scope);
        if let Some(&(_, marker)) = side.quests.iter().find(|(other, _)| *other == stand) {
            if let Some(quests) = tree.member(marker, *names::QUEST_IDS) {
                let id = Value::Unsigned(quest.0);
                if !tree.items(quests).iter().any(|other| tree.value(*other) == Some(&id)) {
                    tree.push(quests, quest.0);
                }
            }
            return marker;
        }
        let marker = tree.push(list, New::Object);
        tree.insert(marker, *names::NAME, "");
        tree.insert(marker, *names::X, 0.0);
        tree.insert(marker, *names::Y, 0.0);
        tree.insert(marker, *names::HEIGHT, 0_u32);
        tree.insert(marker, *names::IS_SHARED, is_shared);
        tree.insert(marker, *names::IS_ON_DOOR, doors::is_door(stand, guide));
        let quests = tree.insert(marker, *names::QUEST_IDS, New::List);
        tree.push(quests, quest.0);
        side.quests.push((stand, marker));
        marker
    }

    // Doors

    fn fill_doors(&mut self, tree: &mut Tree, guide: &impl Guide) {
        let Some(list) = self.local.entry.and_then(|local| tree.member(local, *names::DOORS)) else { return };
        tree.clear(list);
        self.doors.clear();
        for door in doors::around(guide) {
            let marker = tree.push(list, New::Object);
            tree.insert(marker, *names::NAME, doors::name(door, guide));
            tree.insert(marker, *names::X, 0.0);
            tree.insert(marker, *names::Y, 0.0);
            tree.insert(marker, *names::IS_VISIBLE, false);
            show_at(Stand::At(door), marker, Scope::Local, Vec3::ZERO, tree, guide);
            self.doors.push((door, marker));
        }
    }

    /// Shows the doors that the player has seen and that are about as high as they are, unless a quest leads there.
    fn show_doors(&self, tree: &mut Tree, guide: &impl Guide) {
        let (known, player) = (guide.known(), guide.player());
        let Some(player) = known.references.get(player.key) else { return };
        let world = known.world_of(guide.player().key);
        for &(door, marker) in &self.doors {
            let Some(reference) = known.references.get(door) else { continue };
            let place = on_map(reference.position, known.world_of(door), Scope::Local, known.forms);
            let point = place.truncate();
            let cell = match (world, player.cell) {
                (Some(world), _) => Some(Place::Square(world, square_at(point).map(|number| number as i16))),
                (None, cell) => cell.map(Place::Room),
            };
            let is_seen = cell.is_some_and(|cell| known.seen.brightness(cell, point) > 0);
            let has_quest = self.local.quests.iter().any(|(stand, _)| *stand == Stand::At(door));
            let difference = (reference.position.z - player.position.z).abs();
            let is_near = difference <= self.settings.door_height_difference;
            set(tree, marker, *names::IS_VISIBLE, !has_quest && is_seen && is_near);
        }
    }

    // What the maps show

    fn show_world_corners(&self, tree: &mut Tree, guide: &impl Guide) {
        let corners = guide.map_world().and_then(|world| world_corners(world, guide.known().forms));
        self.world.show_corners(corners, tree);
    }

    fn show_local_corners(&self, tree: &mut Tree, guide: &impl Guide) {
        self.local.show_corners(guide.local_corners(), tree);
    }

    fn show_names(tree: &mut Tree, guide: &impl Guide) {
        let (known, map) = (guide.known(), tree.group(Group::Map));
        if let Some(world) = guide.map_world().and_then(|world| f4_world::world::Worldspace::new(world, known.forms)) {
            set(tree, map, *names::WORLD_NAME, world.form().data.title.as_deref().unwrap_or_default());
            set(tree, map, *names::WORLD_IMAGE, world.map_image().unwrap_or_default());
        }
        let cell = known.references.get(guide.player().key).and_then(|player| known.forms.get(player.cell?));
        if let Some(cell) = cell {
            set(tree, map, *names::CELL_NAME, cell.data.title.as_deref().unwrap_or_default());
        }
    }
}

impl<E: Guide> Source<E> for MapSource {
    fn group(&self) -> Group {
        Group::Map
    }

    fn fill(&mut self, tree: &mut Tree, guide: &E, _is_new_game: bool) {
        self.labels = Some(Labels::new(guide.known().forms));
        let map = tree.group(Group::Map);
        for name in [*names::WORLD_NAME, *names::CELL_NAME, *names::WORLD_IMAGE] {
            tree.insert(map, name, "");
        }
        let local = tree.insert(map, *names::LOCAL, New::Object);
        let world = tree.insert(map, *names::WORLD, New::Object);
        (self.local.entry, self.world.entry) = (Some(local), Some(world));
        for side in [local, world] {
            add_numbers(tree, side, *names::PLAYER, &[*names::X, *names::Y, *names::ROTATION]);
        }
        for name in [*names::OWN_MARKER, *names::POWER_ARMOR] {
            for side in [local, world] {
                let marker = add_numbers(tree, side, name, &[*names::X, *names::Y]);
                tree.insert(marker, *names::HEIGHT, 0_u32);
                tree.insert(marker, *names::IS_VISIBLE, false);
            }
        }
        for side in [world, local] {
            add_numbers(tree, side, *names::CORNERS, &corner_names());
        }
        tree.insert(world, *names::PLACES, New::List);
        self.fill_places(tree, guide);
        for side in [local, world] {
            tree.insert(side, *names::QUESTS, New::List);
        }
        tree.insert(local, *names::DOORS, New::List);
        self.fill_doors(tree, guide);
        self.move_player(tree, guide);
        self.turn_player(tree, guide);
        self.show_goals(tree, guide);
        self.show_world_corners(tree, guide);
        self.show_local_corners(tree, guide);
        self.show_quests_and_doors(tree, guide);
    }

    fn update(&mut self, tree: &mut Tree, guide: &E) {
        for &change in guide.changes() {
            self.take(change, tree, guide);
        }
        if guide.goes_on() {
            self.move_player(tree, guide);
            self.turn_player(tree, guide);
            self.show_quests_and_doors(tree, guide);
            Self::show_names(tree, guide);
        }
    }

    fn clear(&mut self) {
        *self = Self::new(self.settings);
    }
}

impl Side {
    fn marker(&self, name: Name, tree: &Tree) -> Option<Entry> {
        tree.member(self.entry?, name)
    }

    fn show_corners(&self, corners: Option<Corners>, tree: &mut Tree) {
        let (Some(corners), Some(entry)) = (corners, self.marker(*names::CORNERS, tree)) else { return };
        let Corners { north_west, north_east, south_west } = corners;
        let places = [north_west, north_east, south_west].into_iter().flat_map(|corner| corner.to_array());
        for (name, place) in corner_names().into_iter().zip(places) {
            set(tree, entry, name, place);
        }
    }
}

fn corner_names() -> [Name; 6] {
    [
        *names::NORTH_WEST_X,
        *names::NORTH_WEST_Y,
        *names::NORTH_EAST_X,
        *names::NORTH_EAST_Y,
        *names::SOUTH_WEST_X,
        *names::SOUTH_WEST_Y,
    ]
}

/// Adds an object with numbers that are 0.
fn add_numbers(tree: &mut Tree, to: Entry, name: Name, numbers: &[Name]) -> Entry {
    let object = tree.insert(to, name, New::Object);
    for &number in numbers {
        tree.insert(object, number, 0.0);
    }
    object
}

/// Changes a member of an object, if it has that.
fn set(tree: &mut Tree, object: Entry, name: Name, value: impl Into<Value>) {
    if let Some(member) = tree.member(object, name) {
        tree.set(member, value);
    }
}

fn move_to(marker: Entry, place: Vec3, tree: &mut Tree) {
    set(tree, marker, *names::X, place.x);
    set(tree, marker, *names::Y, place.y);
}

/// Moves a marker to what it stands at, and gives the place.
fn show_at(
    stand: Stand,
    marker: Entry,
    scope: Scope,
    player: Vec3,
    tree: &mut Tree,
    guide: &impl Guide,
) -> Option<Vec3> {
    let place = of_stand(stand, scope, player, guide)?;
    move_to(marker, place, tree);
    Some(place)
}

fn is_visible(marker: &Reference, flags: u8) -> bool {
    flags & MapMarker::IS_VISIBLE != 0 && flags & MapMarker::IS_HIDDEN == 0 && !marker.is_disabled()
}

/// The location that the editor put a marker into. Markers never move.
fn first_location(marker: ReferenceKey, guide: &impl Guide) -> Option<Link<WorldLocation>> {
    let known = guide.known();
    let start = known.references.get(marker)?.position.truncate();
    known.atlas.first_location_of(marker, start, known.references, known.forms)
}

fn can_be_cleared(location: Link<WorldLocation>, labels: &Labels, forms: &Forms) -> bool {
    let location = forms.get(location);
    labels.clearable.zip(location).is_some_and(|(keyword, location)| location.data.keywords.0.contains(&keyword))
}

/// The settlement that a location is, by the first workbench in it.
fn settlement(location: Link<WorldLocation>, labels: &Labels, guide: &impl Guide) -> Option<Settlement> {
    let known = guide.known();
    let role = labels.workbench?;
    let record = &known.forms.get(location)?.data;
    let usual = Default::default();
    let state = known.locations.get(location).unwrap_or(&usual);
    let (_, workbench) = state.special_objects(record).find(|(other, _)| other.id == role)?;
    Some(Settlement { workbench: known.references.key(workbench) })
}

fn has(reference: ReferenceKey, keyword: Option<Link<Keyword>>, guide: &impl Guide) -> bool {
    keyword.is_some_and(|keyword| guide.has_keyword(reference, keyword))
}

/// What the marker of a settlement shows if it is not the player's or nobody's.
fn occupied_by(workbench: ReferenceKey, labels: &Labels, guide: &impl Guide) -> Option<Kind> {
    if has(workbench, labels.raiders, guide) {
        Some(Kind::RaiderSettlement)
    } else {
        has(workbench, labels.vassals, guide).then_some(Kind::VassalSettlement)
    }
}

/// Whether an actor value counts as more than nothing.
fn is_set(value: f32) -> bool {
    const LEAST: f32 = 0.0001;
    value.abs() > LEAST
}

/// A number without its part behind the point. What an `i32` cannot hold becomes the lowest one, as in the original,
/// and what is below 0 is a high number.
fn whole(value: f32) -> u32 {
    const TOO_HIGH: f32 = 2_147_483_648.0;
    let whole = if (-TOO_HIGH..TOO_HIGH).contains(&value) { value as i32 } else { i32::MIN };
    whole.cast_unsigned()
}
