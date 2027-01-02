//! Using something, opening and closing it, and its lock.

use f4_forms::{Forms, Link, cell::Cell};
use f4_save::ObjectChanges;
use f4_script::{Call, Natives, native::Severity};
use f4_world::{
    ReferenceKey, References,
    cells::Cells,
    events::Event,
    lock::{Lock, LockLevels},
};

use super::{ObjectReference, Parts, Reference, Things, find, note_change};
use crate::furnishings::opening::Opening;

/// What the functions need to know and to do about using things.
pub trait Usage: Things {
    /// Lets somebody use something because a script wants it. With `only_usual`, scripts do not hear of it, and what they
    /// forbid does not count. With nobody, it is used as if the game did it, and not a script. Says whether something came
    /// of it.
    fn activate(&mut self, thing: ReferenceKey, by: Option<ReferenceKey>, only_usual: bool) -> bool;

    /// Forbids to use something, or allows it again. Scripts still hear of whoever tries. If it `is_hidden`, the
    /// crosshair does not say what one could do with it. The crosshair has to look again.
    fn forbid_use(&mut self, thing: ReferenceKey, is_forbidden: bool, is_hidden: bool);

    /// Whether scripts, or the keyword for it, forbid to use something.
    fn is_use_forbidden(&self, thing: ReferenceKey) -> bool;

    /// How far something is open, if it is something that opens.
    fn open_state(&self, thing: ReferenceKey) -> Option<Opening>;

    /// Closes something without an animation.
    fn close_at_once(&mut self, thing: ReferenceKey);

    /// Notes that the last animation of something was that of opening, or else of closing, and forgets what a save says
    /// about its animations.
    fn set_last_animation(&mut self, thing: ReferenceKey, is_opening: bool);

    /// The level of the place that something is in, or that of the player where places have none.
    fn level(&self, thing: ReferenceKey) -> u16;

    /// How hard locks are.
    fn lock_levels(&self) -> LockLevels;

    /// Whether the player has a perk with which one can try a second time if a lock is broken.
    fn forgives_broken_locks(&self) -> bool;

    /// Whether somebody owns a cell, or the area with enemies that it belongs to.
    fn has_owner(&self, cell: Link<Cell>) -> bool;

    /// Notes that something happened of which others want to hear.
    fn tell(&mut self, event: Event);
}

/// Adds the functions of this file.
pub(super) fn add_to<W: Usage>(natives: &mut Natives<W>) {
    natives
        .class::<ObjectReference>()
        .method("Activate", activate)
        .method("BlockActivation", block_activation)
        .method("GetLockLevel", lock_level)
        .method("GetOpenState", open_state)
        .method("IsActivationBlocked", is_activation_blocked)
        .method("IsLockBroken", is_lock_broken)
        .method("IsLocked", is_locked)
        .method("Lock", lock)
        .method("SetLockLevel", set_lock_level)
        .method("SetOpen", set_open);
}

/// `bool Function Activate(ObjectReference akActivator, bool abDefaultProcessingOnly = false) native`
fn activate(
    call: &mut Call<'_>,
    world: &mut impl Usage,
    thing: Reference,
    by: Option<Reference>,
    only_usual: bool,
) -> bool {
    let Some(by) = by else {
        call.complain(Severity::Error, "Action ref cannot be None");
        return false;
    };
    let (thing, by) = (find(world, thing), find(world, by));
    thing.zip(by).is_some_and(|(thing, by)| world.activate(thing, Some(by), only_usual))
}

/// `Function BlockActivation(bool abBlocked = true, bool abHideActivateText = false) native`
fn block_activation(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference, is_forbidden: bool, is_hidden: bool) {
    if let Some(key) = find(world, thing) {
        note_change(world, key);
        world.forbid_use(key, is_forbidden, is_hidden);
    }
}

/// `bool Function IsActivationBlocked() native`
fn is_activation_blocked(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference) -> bool {
    find(world, thing).is_some_and(|key| world.is_use_forbidden(key))
}

/// `int Function GetOpenState() native`, which is 0 for what does not open.
fn open_state(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference) -> i32 {
    match find(world, thing).and_then(|key| world.open_state(key)) {
        None => 0,
        Some(Opening::Open) => 1,
        Some(Opening::Opening) => 2,
        Some(Opening::Closed) => 3,
        Some(Opening::Closing) => 4,
    }
}

/// `Function SetOpen(bool abOpen = true) native`
///
/// Uses it, unless it already is or gets as it should be.
fn set_open(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference, is_open: bool) {
    let Some(key) = find(world, thing) else { return };
    let others = if is_open { [Opening::Closed, Opening::Closing] } else { [Opening::Open, Opening::Opening] };
    if world.open_state(key).is_some_and(|state| others.contains(&state)) {
        world.activate(key, None, false);
    }
    world.set_last_animation(key, is_open);
}

/// `bool Function IsLocked() native`
fn is_locked(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference) -> bool {
    find(world, thing).and_then(|key| world.references().lock(key)).is_some_and(Lock::is_locked)
}

/// `bool Function IsLockBroken() native`
fn is_lock_broken(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference) -> bool {
    let lock = find(world, thing).and_then(|key| world.references().lock(key));
    lock.is_some_and(|lock| lock.is_broken(world.forgives_broken_locks()))
}

/// `int Function GetLockLevel() native`. What has no lock has 0.
fn lock_level(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference) -> i32 {
    let Some(key) = find(world, thing) else { return 0 };
    world.references().lock(key).map_or(0, |lock| lock.level_at(world.level(key), &world.lock_levels()))
}

/// `Function SetLockLevel(int aiLockLevel) native`. What has no lock gets one that is open. Levels are bytes, and of
/// higher numbers only the lowest one counts.
fn set_lock_level(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference, level: u32) {
    let Some(key) = find(world, thing) else { return };
    change_lock(world, key, |lock| lock.level = level as u8);
}

/// `Function Lock(bool abLock = true, bool abAsOwner = false) native`
///
/// What is locked is closed first. Who does it as the owner also closes the cells on both sides of a door to others, or
/// lets everybody in.
fn lock(_: &mut Call<'_>, world: &mut impl Usage, thing: Reference, is_locked: bool, as_owner: bool) {
    let Some(key) = find(world, thing) else { return };
    if is_locked && matches!(world.references().get(key), Some(thing) if thing.actions & IS_OPEN != 0) {
        world.close_at_once(key);
    }
    if !is_locked && world.references().lock(key).is_none() {
        return;
    }
    change_lock(world, key, |lock| {
        if is_locked {
            lock.flags |= Lock::IS_LOCKED;
        } else {
            lock.flags &= !Lock::IS_LOCKED;
            // One can try again to force it once it is locked.
            lock.failed_tries = 0;
        }
    });
    if as_owner {
        set_cells_public(world, key, !is_locked);
    }
}

/// The bit of [`actions`](f4_world::Reference::actions) of what is open.
const IS_OPEN: u8 = 1 << 2;

/// Changes the lock of something, or that of the door that it leads to. What has none gets one.
fn change_lock(world: &mut impl Usage, key: ReferenceKey, change: impl FnOnce(&mut Lock)) {
    let references = world.parts().references;
    let holder = references.lock_holder(key).unwrap_or(key);
    let Some(entry) = references.extra.locks.entry(holder) else { return };
    change(entry.or_default());
    let Some(thing) = references.get_mut(holder) else { return };
    thing.note_change(ObjectChanges::LOCK);
    let thing = thing.id();
    world.tell(Event::LockChanged { thing });
}

/// Lets everybody into the cells on both sides of a door for now, or only those whom their owner lets in. Cells that
/// belong to nobody stay as they are.
fn set_cells_public(world: &mut impl Usage, door: ReferenceKey, is_public: bool) {
    for cell in cells_at_door(world.references(), door).into_iter().flatten() {
        if world.has_owner(cell) {
            let Parts { cells, forms, .. } = world.parts();
            set_cell_public(cells, cell, is_public, forms);
        }
    }
}

/// The cells on both sides of a door, first the one behind it. What is no door that leads somewhere has none.
pub(crate) fn cells_at_door(references: &References, door: ReferenceKey) -> [Option<Link<Cell>>; 2] {
    if !references.extra.doors.contains_key(door) {
        return [None; 2];
    }
    [references.cell_behind(door), references.get(door).and_then(|door| door.cell)]
}

/// Lets everybody into a cell for now, or only those whom its owner lets in.
pub(crate) fn set_cell_public(cells: &mut Cells, cell: Link<Cell>, is_public: bool, forms: &Forms) {
    /// The flag of a cell that everybody may enter for now.
    const IS_PUBLIC: u16 = 1 << 6;
    /// The flag of a cell whose owner tells others to leave.
    const TELLS_TO_LEAVE: u16 = 1 << 9;

    let Some(record) = forms.get(cell) else { return };
    let state = cells.states.get_or_add(record);
    state.flags &= !(IS_PUBLIC | TELLS_TO_LEAVE);
    if is_public {
        state.flags |= IS_PUBLIC;
    }
}
