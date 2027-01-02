//! Locks.

use f4_forms::{FormId, Link, cell::Cell, territory::NO_ZONE};
use f4_save::ObjectChanges;
use f4_script::console::Call;
use f4_world::{ReferenceKey, cell::CellState, lock::Lock};

use super::{DONE, Given, Running, places::place_of, subject};
use crate::{
    Engine,
    furnishings::opening,
    scripts::reference::usage::{cells_at_door, set_cell_public},
};

/// The bit of [`actions`](f4_world::Reference::actions) of what is open.
const IS_OPEN: u8 = 1 << 2;

/// `Lock level as_owner`. What has no lock gets one, and what is open closes. Without a level, or with 0, the lock keeps
/// its own.
pub fn lock(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let (key, given) = (subject(game, call)?, Given::to(call));
    let level = given.whole(0, 0);
    let thing = game.engine.references.get_mut(key)?;
    if thing.actions & IS_OPEN != 0 {
        opening::set_open(thing, false);
    }
    change_lock(game.engine, key, |lock| {
        if level != 0 {
            // Levels are bytes, and of higher numbers only the lowest one counts.
            lock.level = level as u8;
        }
        lock.flags |= Lock::IS_LOCKED;
    });
    if given.whole(1, 0) > 0 {
        open_cells(game.engine, key, false);
    }
    let name = name_of_kind(game.engine, key);
    game.lines.push(format!("Locked {name} with lock level {level}"));
    DONE
}

/// `UnLock with_cells`. With a number above 0, everybody may enter the cells on both sides of the door.
pub fn unlock(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let key = subject(game, call)?;
    if game.engine.references.lock(key).is_some() {
        change_lock(game.engine, key, |lock| {
            lock.flags &= !Lock::IS_LOCKED;
            // One can try again to force it once it is locked.
            lock.failed_tries = 0;
        });
        if Given::to(call).whole(0, 0) > 0 {
            open_cells(game.engine, key, true);
        }
    }
    let name = name_of_kind(game.engine, key);
    game.lines.push(format!("Unlocked {name} "));
    DONE
}

/// Changes the lock of something, or that of the door that it leads to. What has none gets one.
fn change_lock(engine: &mut Engine, key: ReferenceKey, change: impl FnOnce(&mut Lock)) {
    let references = &mut engine.references;
    let holder = references.lock_holder(key).unwrap_or(key);
    let Some(entry) = references.extra.locks.entry(holder) else { return };
    change(entry.or_default());
    if let Some(holder) = references.get_mut(holder) {
        holder.note_change(ObjectChanges::LOCK);
    }
}

/// Lets everybody into the cells on both sides of a door for now, or only those whom their owner lets in.
fn open_cells(engine: &mut Engine, door: ReferenceKey, is_public: bool) {
    for cell in cells_at_door(&engine.references, door).into_iter().flatten() {
        if has_owner(engine, cell) {
            set_cell_public(&mut engine.cells, cell, is_public, &engine.forms);
        }
    }
}

/// Whether a cell belongs to somebody, as it says itself or as the area with enemies says that it is in.
fn has_owner(engine: &Engine, cell: Link<Cell>) -> bool {
    let Engine { cells, forms, .. } = engine;
    let Some(record) = forms.get(cell) else { return false };
    let has_own = |state: &CellState| state.ownership.owner.is_some();
    let zone = || {
        let zone = cells.zones.around(place_of(record), forms).0.filter(|zone| zone.id != NO_ZONE)?;
        forms.get(zone)?.data.owner
    };
    cells.states.get(cell).map_or_else(|| has_own(&CellState::new(&record.data)), has_own) || zone().is_some()
}

/// What players see as the name of things of this kind.
fn name_of_kind(engine: &Engine, key: ReferenceKey) -> String {
    let base: Option<FormId> = engine.references.get(key).and_then(|thing| thing.base).map(|base| base.id);
    base.and_then(|base| engine.forms.title(base)).unwrap_or_default().to_owned()
}
