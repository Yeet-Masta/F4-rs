//! Cells come and go around the player, with what is in them.
//!
//! [`Cells`] is the whole of it. It decides which cells are there ([`nearby`]), reads what the plugins put into them
//! ([`contents`]), and puts that into the world as [references](References). What changed about a reference is
//! [remembered](kept) when its cell goes, and is the same when the cell comes back, until the cell is
//! [reset](reset).
//!
//! - **Some things are always there**, also if their cell is not loaded, as scripts and doors need them. They come
//!   into the world when the game starts.
//! - **Everything else** is only in the world while its cell is loaded.
//!
//! Each step gives a list of [`Change`]s. Drawing, sound, physics, scripts and people follow that list in its order.
//! Cells are read by other threads, but nothing of that shows: whoever needs a cell waits for it.

pub mod contents;
mod extra;
pub mod grid;
pub mod kept;
pub mod nearby;
mod reading;
pub mod reset;
#[cfg(test)]
pub(crate) mod tests;

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use f4_formats::{Error, plugin::Record};
use f4_forms::{Form, FormId, Forms, Link, cell::Cell, world::World};
use f4_save::ReferenceChanges;
use glam::Vec2;
use slotmap::SecondaryMap;

use self::{
    contents::Home,
    reading::Reading,
    reset::{Kind, Rule, is_created, reset_in_world},
};
pub use self::{
    contents::{CellRecords, PlacedThing, PluginData},
    grid::{LoadedCells, Place, square_at},
    kept::{Kept, Origin},
    nearby::{CellSettings, Nearby, Step},
    reset::{Clock, Reset, ResetHours, Zones},
};
use crate::{Reference, ReferenceKey, References, cell::CellStates, references::NumberTaken};

/// Something that happened to a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A cell is there from now on.
    Loaded {
        /// Which one.
        place: Place,
        /// The references that came with it. [`Cells::contents`] has also those that were there before.
        came: Vec<ReferenceKey>,
        /// What of it is as it was at first, if it is time for that.
        reset: Option<Reset>,
    },
    /// One can see a cell and touch what is in it.
    Attached(Place),
    /// A cell is too far away to see or touch.
    Detached(Place),
    /// A cell is not there any more.
    Unloaded {
        /// Which one.
        place: Place,
        /// The references that went with it. They are gone already, so these keys find nothing. They are here to forget
        /// what was kept under them.
        gone: Vec<ReferenceKey>,
    },
}

/// What became of a reference that moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "what is gone has to be forgotten by drawing and physics"]
pub enum Moved {
    /// It is where it was, or in another cell, and still in the world.
    Stays,
    /// It is in a cell that is not loaded. It is out of the world now, and comes back with that cell.
    Gone,
}

/// What the cells need from the rest of the game for a step.
pub struct Game<'a> {
    /// What is in the world.
    pub references: &'a mut References,
    /// What the plugins say.
    pub forms: &'a Forms,
    /// The time.
    pub clock: Clock<'a>,
}

/// The cells of the running game, and what is remembered about those that are not loaded.
#[derive(Debug, Default)]
pub struct Cells {
    /// What is different about cells than their records say.
    pub states: CellStates,
    /// When the player was in which area with enemies.
    pub zones: Zones,
    /// After how many hours cells are reset.
    pub reset_hours: ResetHours,
    /// Cells that could not be read, and why. They are there without what the plugins put into them.
    pub problems: Vec<(Place, Error)>,
    nearby: Nearby,
    records: Arc<CellRecords>,
    reading: Reading,
    /// The cells whose contents are in the world.
    loaded: HashSet<Place>,
    /// What is in which cell. Of cells that are not loaded, only what is always there, and people.
    contents: HashMap<Place, Vec<ReferenceKey>>,
    places: SecondaryMap<ReferenceKey, Place>,
    origins: SecondaryMap<ReferenceKey, Origin>,
    kept: HashMap<FormId, Kept>,
    /// The numbers in `kept` by their cell. They are sorted, so that they always come back in the same order.
    kept_in: HashMap<Place, BTreeSet<FormId>>,
}

impl Cells {
    /// No cells yet.
    pub fn new(settings: CellSettings, reset_hours: ResetHours) -> Self {
        Self { nearby: Nearby::new(settings), reset_hours, ..Self::default() }
    }

    /// Begins a game: puts everything into the world that is always there.
    pub fn start(&mut self, records: Arc<CellRecords>, references: &mut References, forms: &Forms) {
        self.zones = Zones::new(forms);
        for (home, thing) in records.always() {
            let (place, cell) = match home {
                Home::Room(room) => (Place::Room(room), Some(room)),
                Home::World(world) => {
                    let cell = forms.get(world).and_then(|world| world.data.persistent_cell);
                    (Place::Square(world, thing.square()), cell)
                }
            };
            let Ok(key) = place_as_read(thing, references, cell, forms) else { continue };
            if let Some(reference) = references.get_mut(key) {
                reference.flags |= CellRecords::IS_ALWAYS_THERE;
            }
            self.origins.insert(key, Origin { thing: Arc::clone(thing), place });
            self.add_to(place, key);
        }
        self.records = records;
    }

    /// Which cells are there.
    pub fn nearby(&self) -> &Nearby {
        &self.nearby
    }

    /// What is in a cell. What was taken out of the world in another way than by [`delete`](Self::delete) is still in
    /// the list, but its key finds nothing.
    pub fn contents(&self, place: Place) -> &[ReferenceKey] {
        self.contents.get(&place).map_or(&[], Vec::as_slice)
    }

    /// The cell that a reference is in.
    pub fn place(&self, key: ReferenceKey) -> Option<Place> {
        self.places.get(key).copied()
    }

    /// The record of a reference. What the game made has none.
    pub fn record(&self, key: ReferenceKey) -> Option<&Arc<PlacedThing>> {
        self.origins.get(key).map(|origin| &origin.thing)
    }

    /// The cell that has the record of a reference in the plugins.
    pub(crate) fn home(&self, key: ReferenceKey) -> Option<Place> {
        self.origins.get(key).map(|origin| origin.place)
    }

    /// The references that are remembered while their cell is not loaded, or for as long as they are taken away.
    pub fn kept(&self) -> impl Iterator<Item = &Kept> {
        self.kept.values()
    }

    /// Goes on by a frame, in which the player is at this place of their world or room.
    pub fn update(&mut self, position: Vec2, game: &mut Game<'_>) -> Vec<Change> {
        let steps = self.nearby.update(position);
        let changes = self.follow_steps(steps, game);
        let here = self.nearby.room().map(Place::Room).or_else(|| {
            let world = self.nearby.world()?;
            Some(Place::Square(world, square_at(position)))
        });
        self.enter_zone(here, game);
        changes
    }

    /// Goes into a room.
    pub fn enter_room(&mut self, room: Link<Cell>, game: &mut Game<'_>) -> Vec<Change> {
        self.enter_zone(Some(Place::Room(room)), game);
        let steps = self.nearby.enter_room(room);
        self.follow_steps(steps, game)
    }

    /// Goes to a place in a world.
    pub fn enter_world(&mut self, world: &Form<World>, position: Vec2, game: &mut Game<'_>) -> Vec<Change> {
        self.enter_zone(Some(Place::Square(Link::new(world.id), square_at(position))), game);
        let steps = self.nearby.enter_world(world, position);
        self.follow_steps(steps, game)
    }

    /// Goes through a door to where it leads. Gives nothing if it leads nowhere.
    pub fn go_through(&mut self, door: ReferenceKey, game: &mut Game<'_>) -> Option<Vec<Change>> {
        let (position, _) = game.references.exit(door)?;
        let behind = self.place(game.references.other_door(door)?)?;
        match behind {
            Place::Room(room) => Some(self.enter_room(room, game)),
            Place::Square(world, _) => Some(self.enter_world(game.forms.get(world)?, position.truncate(), game)),
        }
    }

    /// Looks whether something that moved is over another square of land now. It has to be called for everything that
    /// moves. In a room, nothing leaves by moving.
    pub fn follow(&mut self, key: ReferenceKey, game: &mut Game<'_>) -> Moved {
        let Some(Place::Square(world, old)) = self.place(key) else { return Moved::Stays };
        let Some(reference) = game.references.get(key) else { return Moved::Stays };
        let new = square_at(reference.position.truncate());
        if new == old { Moved::Stays } else { self.move_to(key, Place::Square(world, new), game) }
    }

    /// Puts a reference into another cell, or into its first one if the game has just made it.
    ///
    /// If that is not loaded, only what is always there stays in the world, and people who go into a room: others can
    /// still have to do with them.
    pub fn move_to(&mut self, key: ReferenceKey, place: Place, game: &mut Game<'_>) -> Moved {
        let Some(reference) = game.references.get_mut(key) else { return Moved::Stays };
        if self.place(key) == Some(place) {
            return Moved::Stays;
        }
        reference.changes |= ReferenceChanges::CELL;
        self.put_into(key, place, game)
    }

    /// Does what [`move_to`](Self::move_to) does, but notes no change: a save says itself what changed.
    pub(crate) fn put_into(&mut self, key: ReferenceKey, place: Place, game: &mut Game<'_>) -> Moved {
        let Some(reference) = game.references.get(key) else { return Moved::Stays };
        let is_always_there = is_always_there(reference);
        let is_person = game.references.actor(key).is_some();
        self.take_out(key);
        let stays = is_always_there || self.loaded.contains(&place) || is_person && matches!(place, Place::Room(_));
        if stays {
            self.add_to(place, key);
            self.set_cell(key, place, game.references, game.forms);
            Moved::Stays
        } else {
            self.keep(key, place, game.references);
            Moved::Gone
        }
    }

    /// Puts some things of a cell into the world that is not loaded, as their records say. A save needs that for what it
    /// has in another cell than the plugins, and for what has to be there always from now on.
    pub(crate) fn bring(&mut self, place: Place, ids: &[FormId], game: &mut Game<'_>) {
        let things = self.records.read(place).unwrap_or_else(|problem| {
            self.problems.push((place, problem));
            Vec::new()
        });
        let cell = self.cell_of(place, game.forms);
        for thing in things.into_iter().filter(|thing| ids.contains(&thing.id())) {
            if let Ok(key) = place_as_read(&thing, game.references, cell, game.forms) {
                self.origins.insert(key, Origin { thing: Arc::new(thing), place });
                self.add_to(place, key);
            }
        }
    }

    /// Takes a reference out of the world for good, such as an item that somebody took. Only a reset brings it back.
    pub fn delete(&mut self, key: ReferenceKey, references: &mut References) {
        let Some(reference) = references.get_mut(key) else { return };
        reference.flags |= IS_DELETED;
        reference.changes |= ReferenceChanges::FORM_FLAGS;
        let is_created = is_created(reference.id());
        let place = self.take_out(key);
        if let Some(place) = place.filter(|_| !is_created) {
            self.keep(key, place, references);
        } else {
            self.origins.remove(key);
            references.remove(key);
        }
    }

    /// Notes in which area with enemies the player is.
    fn enter_zone(&mut self, place: Option<Place>, game: &Game<'_>) {
        let zone = place.and_then(|place| self.zones.around(place, game.forms).0);
        self.zones.enter(zone, &self.reset_hours, game.forms, game.clock);
    }

    fn follow_steps(&mut self, steps: Vec<Step>, game: &mut Game<'_>) -> Vec<Change> {
        let (mut asked, mut needed) = (Vec::new(), Vec::new());
        for step in &steps {
            match step {
                Step::Asked(place) => asked.push(*place),
                Step::Loaded(place) => needed.push(*place),
                Step::Attached(_) | Step::Detached(_) | Step::Unloaded(_) => {}
            }
        }
        self.reading.ask(asked, &self.records);
        self.reading.prepare(needed, &self.records);
        let mut changes = Vec::new();
        for step in steps {
            match step {
                Step::Asked(_) => {}
                Step::Loaded(place) => {
                    self.loaded.insert(place);
                    changes.push(self.load(place, game));
                }
                Step::Attached(place) => changes.push(Change::Attached(place)),
                Step::Detached(place) => {
                    self.note_left(place, game);
                    changes.push(Change::Detached(place));
                }
                Step::Unloaded(place) if self.loaded.remove(&place) => changes.push(self.unload(place, game)),
                // It was only asked for.
                Step::Unloaded(place) => self.reading.forget(place),
            }
        }
        changes
    }

    /// Notes that the player was in a cell until now.
    fn note_left(&mut self, place: Place, game: &Game<'_>) {
        if let Some(record) = cell_at(place, game.forms).and_then(|cell| game.forms.get(cell)) {
            self.states.get_or_add(record).left_at = game.clock.hours;
        }
    }

    /// Puts what is in a cell into the world.
    fn load(&mut self, place: Place, game: &mut Game<'_>) -> Change {
        let left = cell_at(place, game.forms).and_then(|cell| self.states.get(cell)).map_or(0, |state| state.left_at);
        let zone = self.zones.around(place, game.forms);
        if let Some(zone) = zone.0.filter(|_| left != 0) {
            self.zones.note_entered(zone, &self.reset_hours, game.forms, game.clock);
        }
        let zones = std::mem::take(&mut self.zones);
        let hours = self.reset_hours;
        let rule = (left != 0).then(|| Rule::new(&zones, &hours, game.forms, game.clock, zone, left));
        let mut came = rule.as_ref().map(|rule| self.forget_changes(place, rule, game)).unwrap_or_default();

        let things = self.reading.take(place, &self.records).unwrap_or_else(|problem| {
            self.problems.push((place, problem));
            Vec::new()
        });
        let cell = self.cell_of(place, game.forms);
        for thing in things {
            let id = thing.id();
            // What moved is in another cell, and what was taken is nowhere.
            if self.kept.contains_key(&id) {
                continue;
            }
            // Something with this number is in the world if it moved to a cell that is loaded.
            let Ok(key) = place_as_read(&thing, game.references, cell, game.forms) else { continue };
            self.origins.insert(key, Origin { thing: Arc::new(thing), place });
            self.add_to(place, key);
            came.push(key);
        }
        for id in self.kept_in.get(&place).cloned().unwrap_or_default() {
            came.extend(self.put_back(id, game.references));
        }
        for key in self.contents(place).to_vec() {
            self.set_cell(key, place, game.references, game.forms);
        }
        let reset = rule.map(|rule| self.reset(place, &rule, game)).filter(|reset| *reset != Reset::default());
        if left != 0 {
            self.note_left(place, game);
        }
        self.zones = zones;
        Change::Loaded { place, came, reset }
    }

    /// Takes what is in a cell out of the world, and remembers what is different than the plugins say.
    fn unload(&mut self, place: Place, game: &mut Game<'_>) -> Change {
        self.note_left(place, game);
        let mut gone = Vec::new();
        for key in self.contents.remove(&place).unwrap_or_default() {
            let Some(reference) = game.references.get(key) else { continue };
            if is_always_there(reference) {
                self.contents.entry(place).or_default().push(key);
                self.set_cell(key, place, game.references, game.forms);
                continue;
            }
            gone.push(key);
            let is_as_read =
                reference.changes.is_empty() && self.origins.get(key).is_some_and(|origin| origin.place == place);
            self.places.remove(key);
            if is_as_read {
                self.origins.remove(key);
                game.references.remove(key);
            } else {
                self.keep(key, place, game.references);
            }
        }
        Change::Unloaded { place, gone }
    }

    /// Forgets what is remembered about things of a cell that is reset. Gives those of other cells that are in the world
    /// now.
    fn forget_changes(&mut self, place: Place, rule: &Rule<'_>, game: &mut Game<'_>) -> Vec<ReferenceKey> {
        let mut came = Vec::new();
        for id in self.kept_in.get(&place).cloned().unwrap_or_default() {
            let Some(kept) = self.kept.get_mut(&id) else { continue };
            if rule.is_at_once && kept.origin.is_none() {
                self.forget(id);
                continue;
            }
            if !rule.applies(&kept.reference, kept.own_zone()) {
                continue;
            }
            let kind = Kind::of(&kept.reference, game.forms);
            // What is always there does not come back once it is taken away, as in the original.
            if kind == Kind::Person || kept.is_deleted() && is_always_there(&kept.reference) {
                continue;
            }
            if kind != Kind::Other && !kept.is_deleted() {
                kept.reset(kind);
                continue;
            }
            let Some(origin) = self.forget(id).and_then(|kept| kept.origin) else { continue };
            // What the plugins have in this cell comes with it in a moment. Something that was carried here from
            // another one gets its first place again, but the original leaves it in this cell.
            if origin.place != place
                && let Ok(key) = place_as_read(&origin.thing, game.references, None, game.forms)
                && let Some(reference) = game.references.get_mut(key)
            {
                reference.changes |= ReferenceChanges::CELL;
                self.origins.insert(key, origin);
                self.add_to(place, key);
                came.push(key);
            }
        }
        came
    }

    /// Finds what is reset in a cell that is loaded now, and resets what stayed in the world while it was not.
    fn reset(&self, place: Place, rule: &Rule<'_>, game: &mut Game<'_>) -> Reset {
        let mut reset = Reset::default();
        for &key in self.contents(place) {
            let Some(reference) = game.references.get(key) else { continue };
            let kind = Kind::of(reference, game.forms);
            if game.references.actor(key).is_some() {
                reset.people.push(key);
            }
            let own_zone = game.references.extra.roles.get(key).and_then(|role| role.encounter_zone);
            if !rule.applies(reference, own_zone) {
                continue;
            }
            if is_always_there(reference) {
                reset_in_world(key, kind, self.record(key).map(|thing| &**thing), game.references);
            }
            reset.references.push(key);
            if kind == Kind::Container {
                reset.containers.push(key);
            }
        }
        reset
    }

    /// Notes that a reference is in a cell.
    fn add_to(&mut self, place: Place, key: ReferenceKey) {
        self.contents.entry(place).or_default().push(key);
        self.places.insert(key, place);
    }

    /// Notes that a reference is in no cell, and gives the one that it was in.
    fn take_out(&mut self, key: ReferenceKey) -> Option<Place> {
        let place = self.places.remove(key)?;
        if let Some(contents) = self.contents.get_mut(&place) {
            contents.retain(|&other| other != key);
        }
        Some(place)
    }

    /// Takes a reference out of the world, and remembers it for when that cell comes.
    fn keep(&mut self, key: ReferenceKey, place: Place, references: &mut References) {
        let origin = self.origins.remove(key);
        if let Some(kept) = Kept::take(references, key, place, origin) {
            let id = kept.reference.id();
            self.kept_in.entry(place).or_default().insert(id);
            self.kept.insert(id, kept);
        }
    }

    /// Puts a reference into the world that was remembered, unless it was taken away.
    fn put_back(&mut self, id: FormId, references: &mut References) -> Option<ReferenceKey> {
        if self.kept.get(&id)?.is_deleted() {
            return None;
        }
        let kept = self.forget(id)?;
        let place = kept.place;
        let (key, origin) = noting_nothing(references, id, |references| kept.put_back(references)).ok()?;
        if let Some(origin) = origin {
            self.origins.insert(key, origin);
        }
        self.add_to(place, key);
        Some(key)
    }

    fn forget(&mut self, id: FormId) -> Option<Kept> {
        let kept = self.kept.remove(&id)?;
        if let Some(others) = self.kept_in.get_mut(&kept.place) {
            others.remove(&id);
            if others.is_empty() {
                self.kept_in.remove(&kept.place);
            }
        }
        Some(kept)
    }

    /// The form of the cell that references there are in. Squares that have none, or are not loaded, count as the cell
    /// of their world for what is always there.
    fn cell_of(&self, place: Place, forms: &Forms) -> Option<Link<Cell>> {
        let cell = cell_at(place, forms).filter(|_| matches!(place, Place::Room(_)) || self.loaded.contains(&place));
        cell.or_else(|| match place {
            Place::Room(_) => None,
            Place::Square(world, _) => forms.get(world)?.data.persistent_cell,
        })
    }

    fn set_cell(&self, key: ReferenceKey, place: Place, references: &mut References, forms: &Forms) {
        if let Some(reference) = references.get_mut(key) {
            reference.cell = self.cell_of(place, forms);
        }
    }
}

/// Puts something into the world that is as its record says, so that nothing has to be remembered about it.
fn place_as_read(
    thing: &PlacedThing,
    references: &mut References,
    cell: Option<Link<Cell>>,
    forms: &Forms,
) -> Result<ReferenceKey, NumberTaken> {
    let key = noting_nothing(references, thing.id(), |references| thing.place(references, cell, forms))?;
    if let Some(reference) = references.get_mut(key) {
        reference.changes = ReferenceChanges::empty();
    }
    Ok(key)
}

/// Does something with a reference that is not there yet. What is only there with it comes or goes, too, but that
/// follows from the plugins and is not noted as a change.
pub(crate) fn noting_nothing<R>(
    references: &mut References,
    id: FormId,
    action: impl FnOnce(&mut References) -> R,
) -> R {
    let mut dependent = references.extra.enabling.children(id).to_vec();
    let mut next = 0;
    while let Some(&child) = dependent.get(next) {
        let others = references.extra.enabling.children(child).iter();
        let others: Vec<_> = others.filter(|other| !dependent.contains(other)).copied().collect();
        dependent.extend(others);
        next += 1;
    }
    let is_unchanged = |&key: &ReferenceKey| {
        references.get(key).is_some_and(|reference| !reference.changes.contains(ReferenceChanges::FORM_FLAGS))
    };
    let unchanged: Vec<_> = dependent.iter().filter_map(|&child| references.key(child)).filter(is_unchanged).collect();
    let result = action(references);
    for key in unchanged {
        if let Some(reference) = references.get_mut(key) {
            reference.changes.remove(ReferenceChanges::FORM_FLAGS);
        }
    }
    result
}

const IS_DELETED: u32 = Record::DELETED;

fn is_always_there(reference: &Reference) -> bool {
    reference.flags & CellRecords::IS_ALWAYS_THERE != 0
}

/// The form of a cell, if a plugin has one for it.
fn cell_at(place: Place, forms: &Forms) -> Option<Link<Cell>> {
    match place {
        Place::Room(room) => Some(room),
        Place::Square(world, at) => forms.get(world)?.data.cells.get(&at).copied(),
    }
}
