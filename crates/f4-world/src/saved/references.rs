//! All references of a save.

use std::collections::{BTreeMap, HashMap};

use f4_formats::plugin::Record;
use f4_forms::FormId;
use f4_save::{
    ChangedForm, LongList, ReferenceChanges, SavedPlugins, actor::OnlyActor, cell::SkyCell, extra::LeveledActor,
    inventory,
};

use super::{
    player::location_of,
    reference::{Rest, cell_now, created, home, is_astray, parts},
};
use crate::{
    Reference, ReferenceKey, References,
    cells::{
        Cells, Change, Game, Moved, Place, noting_nothing,
        reset::{Kind, Reset, is_created, reset_in_world},
    },
};

/// A changed object or actor of a save.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedReference {
    /// Its number.
    pub id: FormId,
    /// What changed. What the bits mean differs between objects and actors.
    pub changes: ReferenceChanges,
    /// What the save has about that: [`ChangedForm::Object`] or [`ChangedForm::Actor`].
    pub contents: ChangedForm,
}

/// What references of a save go into.
pub struct Loading<'a, 'b> {
    /// The cells, in which the player is already.
    pub cells: &'a mut Cells,
    /// The rest of the world.
    pub game: &'a mut Game<'b>,
    /// The cells of the save for what is in the sky of each world ([`Part::SkyCells`](f4_save::Part::SkyCells)).
    pub sky: &'a [SkyCell],
    /// The plugins of the save.
    pub plugins: &'a SavedPlugins,
}

/// What a save says about references, as far as it is not in the world.
///
/// Everything that is in the world when a save is loaded changes at once. So does what is in another cell than its
/// record says, what has to be there always, and what the game made. All else waits until its cell is loaded, and only
/// then it is known what its record says: [`follow`](Self::follow) has to hear of each cell.
#[derive(Clone, Debug, Default)]
pub struct SavedReferences {
    /// Those that were not in the world since. They are as the save had them.
    waiting: BTreeMap<FormId, SavedReference>,
    /// What the world does not know about the others.
    rests: HashMap<FormId, Rest>,
}

/// The references for a save.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedForms {
    /// All that changed, by their numbers.
    pub references: Vec<SavedReference>,
    /// Those that changed too, but cannot be saved yet: people of whom no save has said anything so far. How they are
    /// and what they think is missing here.
    pub left_out: Vec<FormId>,
}

impl SavedReferences {
    /// Puts the references of a save into the world. Gives those that came into it or changed.
    pub fn load(
        saved: impl IntoIterator<Item = SavedReference>,
        loading: &mut Loading<'_, '_>,
    ) -> (Self, Vec<ReferenceKey>) {
        let mut this = Self { waiting: saved.into_iter().map(|saved| (saved.id, saved)).collect(), ..Self::default() };
        this.bring_from_other_cells(loading);
        let mut changed = Vec::new();
        for id in this.waiting.keys().copied().collect::<Vec<_>>() {
            let key = loading.game.references.key(id).or_else(|| this.make(id, loading));
            changed.extend(key.and_then(|key| this.change(key, None, loading)));
        }
        let references = &mut *loading.game.references;
        follow_enable_parents(&changed, references);
        // Some were taken out of the world again meanwhile.
        changed.retain(|&key| references.get(key).is_some());
        (this, changed)
    }

    /// Changes what came into the world with a cell to how the save has it. Gives those that changed and are still
    /// there. To call with all that happened to cells, before anybody else looks at it.
    pub fn follow(&mut self, steps: &[Change], loading: &mut Loading<'_, '_>) -> Vec<ReferenceKey> {
        let mut changed = Vec::new();
        for step in steps {
            let Change::Loaded { came, reset, .. } = step else { continue };
            for &key in came {
                changed.extend(self.change(key, reset.as_ref(), loading));
            }
        }
        follow_enable_parents(&changed, loading.game.references);
        changed
    }

    /// Whether the save says something about a reference that was not in the world since.
    pub fn is_waiting(&self, id: FormId) -> bool {
        self.waiting.contains_key(&id)
    }

    /// What the save says that a reference carries, for whoever has the inventories. It is given only once.
    ///
    /// A reference that leaves the world with its cell needs [`keep_inventory`](Self::keep_inventory).
    pub fn take_inventory(&mut self, id: FormId) -> Option<LongList<inventory::Item>> {
        self.rests.get_mut(&id)?.inventory.take()
    }

    /// Keeps what a reference carries until its cell is loaded again.
    pub fn keep_inventory(&mut self, id: FormId, inventory: LongList<inventory::Item>) {
        self.rests.entry(id).or_default().inventory = Some(inventory);
    }

    /// What the save says about how somebody is who is in the world or was there since. Whoever has people takes it from
    /// here, and gives it back with [`keep_person`](Self::keep_person) before the next save.
    pub fn person(&self, id: FormId) -> Option<&OnlyActor> {
        self.rests.get(&id)?.person()
    }

    /// Who the save says was chosen for somebody from leveled lists.
    pub fn leveled(&self, id: FormId) -> Option<&LeveledActor> {
        self.rests.get(&id)?.leveled()
    }

    /// Notes how somebody is now, for the next save. Nothing happens if no save has said anything about them so far.
    pub fn keep_person(&mut self, id: FormId, now: OnlyActor) {
        if let Some(person) = self.rests.get_mut(&id).and_then(Rest::person_mut) {
            *person = now;
        }
    }

    /// All changed references for a save, those of cells that are not loaded too. `inventory` gives what somebody in
    /// the world carries now.
    pub fn saved(
        &self,
        cells: &Cells,
        references: &References,
        inventory: impl Fn(ReferenceKey) -> Option<LongList<inventory::Item>>,
    ) -> SavedForms {
        let mut saved: BTreeMap<FormId, SavedReference> = self.waiting.clone();
        let mut left_out = Vec::new();
        let nothing = Rest::default();
        let mut add = |id, forms: Option<(ReferenceChanges, ChangedForm)>| match forms {
            Some((changes, _)) if changes.is_empty() && !is_created(id) => {}
            Some((changes, contents)) => {
                saved.insert(id, SavedReference { id, changes, contents });
            }
            None => left_out.push(id),
        };
        let has_to_be_saved = |reference: &Reference| !reference.changes.is_empty() || is_created(reference.id());

        for (key, reference) in references.iter().filter(|(_, reference)| has_to_be_saved(reference)) {
            let id = reference.id();
            let home = cells.home(key).zip(cells.record(key));
            let home = home.map(|(home, thing)| (location_of(home), thing.square()));
            let rest = self.rests.get(&id).unwrap_or(&nothing);
            add(id, references.saved(key, (cells.place(key), home), rest, inventory(key)));
        }
        for kept in cells.kept().filter(|kept| has_to_be_saved(&kept.reference)) {
            let id = kept.reference.id();
            let home = kept.origin.as_ref().map(|origin| (location_of(origin.place), origin.thing.square()));
            let rest = self.rests.get(&id).unwrap_or(&nothing);
            // In a world of its own, as it is asked about like all others.
            let (mut alone, place) = (References::default(), kept.place);
            let Ok((key, _)) = kept.clone().put_back(&mut alone) else { continue };
            add(id, alone.saved(key, (Some(place), home), rest, None));
        }
        left_out.sort_unstable();
        SavedForms { references: saved.into_values().collect(), left_out }
    }

    /// Reads the records of references that are not in the cell where the plugins have them, or that are always there
    /// from now on.
    fn bring_from_other_cells(&self, loading: &mut Loading<'_, '_>) {
        let mut wanted: BTreeMap<Place, Vec<FormId>> = BTreeMap::new();
        for saved in self.waiting.values().filter(|saved| loading.game.references.key(saved.id).is_none()) {
            if let Some(home) = home(&saved.contents, loading.game.forms) {
                wanted.entry(home).or_default().push(saved.id);
            }
        }
        for (place, ids) in wanted {
            loading.cells.bring(place, &ids, loading.game);
        }
    }

    /// Makes what only the save has. Nothing if its place is gone with a plugin, or if it is deleted: nothing else brings
    /// that back.
    fn make(&self, id: FormId, loading: &mut Loading<'_, '_>) -> Option<ReferenceKey> {
        let saved = self.waiting.get(&id)?;
        cell_now(&saved.contents, loading.sky, loading.game.forms)?;
        if !is_created(id) || is_deleted(&saved.contents) {
            return None;
        }
        loading.game.references.add(created(id, &saved.contents)?).ok()
    }

    /// Changes one reference, and gives it if it is in the world after that.
    fn change(
        &mut self,
        key: ReferenceKey,
        reset: Option<&Reset>,
        loading: &mut Loading<'_, '_>,
    ) -> Option<ReferenceKey> {
        let Loading { cells, game, sky, plugins } = loading;
        let id = game.references.get(key)?.id();
        let SavedReference { id: _, changes, contents } = self.waiting.remove(&id)?;
        let is_reset = reset.is_some_and(|reset| reset.references.contains(&key));
        let kind = Kind::of(game.references.get(key)?, game.forms);
        if is_reset && kind == Kind::Other {
            // It is as its record says again, so what the save says does not count any more.
            return None;
        }
        let (place, is_deleted) = (cell_now(&contents, sky, game.forms), is_deleted(&contents));
        let here = cells.place(key);
        let is_astray = is_astray(&contents, game.references.get(key)?, here, place);
        let place = place.filter(|_| !is_astray);
        let rest = game.references.change(key, changes, contents, is_astray, (sky, plugins));
        self.rests.insert(id, rest);
        if is_reset && kind != Kind::Person {
            reset_in_world(key, kind, cells.record(key).map(AsRef::as_ref), game.references);
        }
        if is_deleted {
            cells.delete(key, game.references);
            return None;
        }
        if let Some(place) = place
            && here != Some(place)
            && cells.put_into(key, place, game) == Moved::Gone
        {
            return None;
        }
        Some(key)
    }
}

/// Lets references that a save changed be there or not as what they are only there with, whatever the save says. As in the
/// original, nothing of that is noted as a change.
fn follow_enable_parents(changed: &[ReferenceKey], references: &mut References) {
    for &key in changed {
        let parent = references.extra.enabling.parent(key).and_then(|parent| references.key(parent.parent.id));
        let first = parent.unwrap_or(key);
        let Some(id) = references.get(first).map(Reference::id) else { continue };
        noting_nothing(references, id, |references| references.update_enabled_with(first));
    }
}

fn is_deleted(contents: &ChangedForm) -> bool {
    let flags = parts(contents).and_then(|(_, reference)| reference.form_flags.as_ref());
    flags.is_some_and(|flags| flags.record & Record::DELETED != 0)
}
