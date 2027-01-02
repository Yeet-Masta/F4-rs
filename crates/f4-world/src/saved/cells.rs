//! What a save says about cells.

use std::collections::{BTreeMap, HashMap};

use f4_formats::reader::text;
use f4_forms::{Form, FormId, Forms, Link, cell::Cell, world::World};
use f4_save::{
    cell::{CellChanges, CellFlags, ChangedCell, Deaths, Left, LoadedCells, Outdoors, Seen},
    reference::FormFlags,
};

use super::extra::as_text;
use crate::{
    cell::{CellState, CellStates},
    cells::{self, Cells, Place},
    ownership::{Owner, Who},
};

/// A changed cell of a save.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedCell {
    /// Its number.
    pub id: FormId,
    /// What changed.
    pub changes: CellChanges,
    /// What the save has about that.
    pub contents: ChangedCell,
}

/// What a save says about cells and is not in [`CellStates`].
#[derive(Clone, Debug, Default)]
pub struct SavedCells {
    /// How many actors with each base died.
    pub deaths: Vec<Deaths>,
    /// References whose models were still being loaded when the game was saved.
    pub waiting_references: Vec<FormId>,
    /// The numbers that the original gives to squares without a record. Here they have none.
    numbers: HashMap<Place, FormId>,
    rests: HashMap<FormId, Rest>,
    /// Cells without a record: those that the game made, or whose plugin is gone.
    unknown: BTreeMap<FormId, SavedCell>,
}

/// What a save says about one cell and the world does not know.
#[derive(Clone, Debug, PartialEq)]
struct Rest {
    changes: CellChanges,
    form_flags: Option<FormFlags>,
    /// The flags that only the running game has.
    game_flags: u16,
    /// What the player saw of it, for the map.
    seen: Option<Seen>,
}

impl Default for Rest {
    fn default() -> Self {
        Self { changes: CellChanges::empty(), form_flags: None, game_flags: 0, seen: None }
    }
}

/// The flags of a cell's record that can change. The others in a save are those of the running game.
const RECORD_FLAGS: u16 = 0x2264;

impl SavedCells {
    /// Takes over how many actors died, and which squares around the middle of the loaded ones had which numbers.
    pub fn load_around(&mut self, saved: &LoadedCells, world: Option<Link<World>>, middle: [i32; 2]) {
        self.deaths.clone_from(&saved.deaths);
        self.waiting_references.clone_from(&saved.waiting);
        let Some(world) = world else { return };
        let places = places_around(world, middle, saved.side);
        let numbers = places.zip(&saved.created).filter(|(_, number)| **number != FormId(0));
        self.numbers.extend(numbers.map(|(place, number)| (place, *number)));
    }

    /// Which cells are around the player, for a save.
    pub fn saved_around(&self, world: Option<Link<World>>, middle: [i32; 2], side: u32) -> LoadedCells {
        let number = |place| self.numbers.get(&place).copied().unwrap_or_default();
        let created = match world {
            Some(world) => places_around(world, middle, side).map(number).collect(),
            None => vec![FormId(0); side as usize * side as usize],
        };
        LoadedCells { deaths: self.deaths.clone(), side, created, waiting: self.waiting_references.clone() }
    }

    /// Takes over the changed cells of a save. Those without a record are kept as they are.
    pub fn load(&mut self, saved: impl IntoIterator<Item = SavedCell>, states: &mut CellStates, forms: &Forms) {
        for cell in saved {
            match forms.cells.get(cell.id) {
                Some(record) => {
                    let rest = take_over(states.get_or_add(record), &cell);
                    self.rests.insert(cell.id, rest);
                }
                None => {
                    self.unknown.insert(cell.id, cell);
                }
            }
        }
    }

    /// All changed cells for a save, by their numbers. `worlds` is the save's
    /// [list of worlds](f4_formats::save::Save::world_numbers), to which those are added that are missing.
    pub fn saved(&self, cells: &Cells, forms: &Forms, worlds: &mut Vec<FormId>) -> Vec<SavedCell> {
        let mut saved = self.unknown.clone();
        let mut states: Vec<_> =
            cells.states.iter().filter_map(|(cell, state)| Some((forms.get(cell)?, state))).collect();
        states.sort_unstable_by_key(|(record, _)| record.id);
        for (record, state) in states {
            let rest = self.rests.get(&record.id).cloned().unwrap_or_default();
            let cell = rest.saved(record, state, worlds);
            if !cell.changes.is_empty() {
                saved.insert(cell.id, cell);
            }
        }
        saved.into_values().collect()
    }
}

/// The squares around a middle, in the order of a save: column by column.
fn places_around(world: Link<World>, middle: [i32; 2], side: u32) -> impl Iterator<Item = Place> {
    let [x, y] = cells::LoadedCells::around(middle, side.cast_signed()).first;
    let side = side.cast_signed();
    // Worlds end long before the numbers do. In a world whose grid never moves, a save can have the highest number.
    let at = |first: i32, place: i32| first.wrapping_add(place) as i16;
    (0..side).flat_map(move |column| (0..side).map(move |row| Place::Square(world, [at(x, column), at(y, row)])))
}

fn take_over(state: &mut CellState, saved: &SavedCell) -> Rest {
    let ChangedCell { left, form_flags, flags, seen, name, owner } = &saved.contents;
    match left {
        Some(Left::Outdoors(Outdoors { time, .. }) | Left::Indoors { time }) => state.left_at = *time,
        Some(Left::OutdoorsFar(Outdoors { time, .. })) => state.left_at = *time,
        None => {}
    }
    let flags = flags.map(|flags| flags.bits());
    if let Some(flags) = flags {
        state.flags = state.flags & !RECORD_FLAGS | flags & RECORD_FLAGS;
    }
    if let Some(name) = name {
        state.title = Some(text(&name.0).into_owned());
    }
    if let Some(owner) = owner {
        state.ownership.owner = owner.link().map(|owner| Owner { who: Who::Base(owner), is_no_crime: false });
    }
    Rest {
        changes: saved.changes,
        form_flags: form_flags.clone(),
        game_flags: flags.unwrap_or(0) & !RECORD_FLAGS,
        seen: seen.clone(),
    }
}

impl Rest {
    fn saved(&self, record: &Form<Cell>, state: &CellState, worlds: &mut Vec<FormId>) -> SavedCell {
        let as_read = CellState::new(&record.data);
        let owner = match state.ownership.owner.map(|owner| owner.who) {
            None => Some(FormId(0)),
            Some(Who::Base(owner)) => Some(owner.id),
            // A cell of a save has room for a person or a faction, and not for one of their actors.
            Some(Who::Actor(_)) => None,
        };
        let mut changes = self.changes - (CellChanges::LEFT | CellChanges::OUTDOORS | CellChanges::OUTDOORS_FAR);
        changes.set(CellChanges::FLAGS, changes.contains(CellChanges::FLAGS) || state.flags != as_read.flags);
        changes.set(CellChanges::NAME, changes.contains(CellChanges::NAME) || state.title != as_read.title);
        let has_new_owner = changes.contains(CellChanges::OWNER) || state.ownership != as_read.ownership;
        changes.set(CellChanges::OWNER, has_new_owner && owner.is_some());

        let left = (state.left_at != 0).then(|| left(record, state.left_at, worlds)).flatten();
        changes |= match left {
            None => CellChanges::empty(),
            Some(Left::Outdoors(_)) => CellChanges::LEFT | CellChanges::OUTDOORS,
            Some(Left::OutdoorsFar(_)) => CellChanges::LEFT | CellChanges::OUTDOORS_FAR,
            Some(Left::Indoors { .. }) => CellChanges::LEFT,
        };
        let has = |change| changes.contains(change);
        let flags = state.flags & RECORD_FLAGS | self.game_flags;
        let contents = ChangedCell {
            left,
            form_flags: self.form_flags.clone(),
            flags: has(CellChanges::FLAGS).then(|| CellFlags::from_bits_retain(flags)),
            seen: self.seen.clone(),
            name: has(CellChanges::NAME).then(|| as_text(state.title.as_deref().unwrap_or_default())),
            owner: owner.filter(|_| has(CellChanges::OWNER)),
        };
        SavedCell { id: record.id, changes, contents }
    }
}

/// When the player left a cell, with where it is. Nothing if it is outdoors, but its record does not say where.
fn left(record: &Form<Cell>, time: u32, worlds: &mut Vec<FormId>) -> Option<Left> {
    if record.data.is_room() {
        return Some(Left::Indoors { time });
    }
    let (world, position) = (record.data.world?.id, record.data.position()?);
    let place = worlds.iter().position(|&known| known == world).unwrap_or_else(|| {
        worlds.push(world);
        worlds.len() - 1
    });
    // The first one is 1. There are not as many worlds as numbers.
    let world = u16::try_from(place + 1).ok()?;
    let near = position.map(|at| i8::try_from(at).ok());
    Some(match near {
        [Some(x), Some(y)] => Left::Outdoors(Outdoors { world, cell: [x, y], time }),
        _ => Left::OutdoorsFar(Outdoors { world, cell: position.map(|at| at as i16), time }),
    })
}
