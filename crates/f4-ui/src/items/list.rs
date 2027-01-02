//! Which entries a list of things has.

use std::{cmp::Ordering, collections::HashMap};

use f4_forms::{
    FormId, Forms,
    equipment::{Ammo, Weapon},
};

use super::{KnownForms, Object, Thing};

/// A line of a list: stacks of one kind that look the same to the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The form of the things.
    pub object: FormId,
    /// The places of the stacks among those of that form, with the one that stands for all in front.
    pub stacks: Vec<u16>,
}

impl Entry {
    /// The stack that stands for all of them, in `things`.
    pub fn first<'a, 'b>(&self, things: &'b [Thing<'a>]) -> Option<&'b Thing<'a>> {
        let stack = *self.stacks.first()?;
        things.iter().find(|thing| thing.object.id() == self.object && thing.stack == stack)
    }

    /// Its stacks in `things`, in their order there.
    pub fn things<'a, 'b>(&'b self, things: &'b [Thing<'a>]) -> impl Iterator<Item = &'b Thing<'a>> {
        things.iter().filter(|thing| thing.object.id() == self.object && self.stacks.contains(&thing.stack))
    }

    /// How many things there are in all its stacks.
    pub fn count(&self, things: &[Thing<'_>]) -> u32 {
        self.things(things).fold(0, |sum, thing| sum.wrapping_add(thing.count))
    }
}

/// What decides about the entries of a list.
pub struct Rules<'a, 'b> {
    /// Whether the list shows a thing at all.
    pub is_shown: &'b dyn Fn(&Thing<'a>) -> bool,
    /// Whether two stacks of one kind look the same to the player.
    pub looks_same: &'b dyn Fn(&Thing<'a>, &Thing<'a>) -> bool,
    /// Which of two comes first.
    pub compare: &'b dyn Fn(&Thing<'a>, &Thing<'a>) -> Ordering,
}

/// What changed in a list, for the movie, which keeps a list of its own. The places are those at that moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// There is a new entry at this place.
    Added(usize, Entry),
    /// The entry at this place is gone.
    Removed(usize),
}

/// The entries of a list of things, in the order in which the player sees them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    entries: Vec<Entry>,
    /// Whether it has to be made anew before it can be used.
    is_stale: bool,
}

impl List {
    /// The entries. There are none as long as the list is stale.
    pub fn entries(&self) -> &[Entry] {
        if self.is_stale { &[] } else { &self.entries }
    }

    /// How many entries it had when it was made, also if it is stale now.
    pub fn last_count(&self) -> usize {
        self.entries.len()
    }

    /// The entry at a place that a movie says. Movies say -1 if nothing is chosen.
    pub fn get(&self, place: i32) -> Option<&Entry> {
        self.entries().get(usize::try_from(place).ok()?)
    }

    /// Says that the things are others now. Until the list is filled or updated, it is empty for all who ask.
    pub fn expire(&mut self) {
        self.is_stale = true;
    }

    /// Makes the list anew. Stacks of one kind are beside each other in `things`.
    pub fn fill<'a>(&mut self, things: &[Thing<'a>], rules: &Rules<'a, '_>) -> Vec<Edit> {
        self.entries.clear();
        self.add(things, rules, |_| true)
    }

    /// Makes only the entries of these kinds anew, and removes those of which nothing is left.
    ///
    /// As in the original, all others stay as they are, also if something else that the player wears makes them better or
    /// worse now.
    pub fn update<'a>(&mut self, changed: &[FormId], things: &[Thing<'a>], rules: &Rules<'a, '_>) -> Vec<Edit> {
        let mut edits = self.remove(|entry| !things.iter().any(|thing| thing.object.id() == entry.object));
        edits.extend(self.remove(|entry| changed.contains(&entry.object)));
        edits.extend(self.add(things, rules, |object| changed.contains(&object)));
        edits
    }

    fn remove(&mut self, is_gone: impl Fn(&Entry) -> bool) -> Vec<Edit> {
        let mut edits = Vec::new();
        let mut place = 0;
        self.entries.retain(|entry| {
            let is_gone = is_gone(entry);
            if is_gone {
                edits.push(Edit::Removed(place));
            } else {
                place += 1;
            }
            !is_gone
        });
        edits
    }

    fn add<'a>(
        &mut self,
        things: &[Thing<'a>],
        rules: &Rules<'a, '_>,
        is_wanted: impl Fn(FormId) -> bool,
    ) -> Vec<Edit> {
        let places: HashMap<_, _> = things.iter().map(|thing| ((thing.object.id(), thing.stack), thing)).collect();
        let mut edits = Vec::new();
        for stacks in things.chunk_by(|one, next| one.object.id() == next.object.id()) {
            let object = stacks[0].object.id();
            if !is_wanted(object) {
                continue;
            }
            for group in group(stacks, rules) {
                let new = &stacks[group[0]];
                let compare = |entry: &Entry| {
                    let old = entry.stacks.first().and_then(|stack| places.get(&(entry.object, *stack)));
                    old.map_or(Ordering::Greater, |old| (rules.compare)(new, old))
                };
                let place = place_for(&self.entries, compare);
                let entry = Entry { object, stacks: group.iter().map(|&place| stacks[place].stack).collect() };
                self.entries.insert(place, entry.clone());
                edits.push(Edit::Added(place, entry));
            }
        }
        self.is_stale = false;
        edits
    }
}

/// The place of a new entry among others, where `compare` says how the new one compares with an old one.
///
/// Players see where it goes among those that compare the same. That is as in the original, and not as in the standard
/// library.
pub(crate) fn place_for(entries: &[Entry], compare: impl Fn(&Entry) -> Ordering) -> usize {
    let mut places = 0..entries.len();
    while !places.is_empty() {
        let middle = places.start + (places.len() - 1) / 2;
        match compare(&entries[middle]) {
            Ordering::Less => places.end = middle,
            Ordering::Equal => return middle,
            Ordering::Greater => places.start = middle + 1,
        }
    }
    places.start
}

/// Puts the stacks of one kind together that look the same, by their places.
///
/// The first one of each group decides whether the list shows it. So what looks like one that is shown is shown too.
fn group<'a>(stacks: &[Thing<'a>], rules: &Rules<'a, '_>) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (place, stack) in stacks.iter().enumerate() {
        let mut is_found = false;
        for group in groups.iter_mut().filter(|group| (rules.looks_same)(stack, &stacks[group[0]])) {
            group.push(place);
            is_found = true;
        }
        if !is_found && (rules.is_shown)(stack) {
            groups.push(vec![place]);
        }
    }
    groups
}

/// Whether menus show a thing at all.
///
/// Caps are no thing for them, and while the player is in jail, neither is what quests need.
pub fn is_listed(thing: &Thing<'_>, is_in_jail: bool, known: &KnownForms, forms: &Forms) -> bool {
    /// The flag of the record of what nobody can have.
    const IS_NOT_PLAYABLE: u32 = 1 << 2;

    let object = thing.object;
    if object.title().is_empty() || object.is_money() || thing.is_needed_by_quest && is_in_jail {
        return false;
    }
    match object {
        // Parts can change whether one can have it.
        Object::Weapon(_) => {
            thing.weapon(forms).is_some_and(|weapon| weapon.stats.flags & Weapon::IS_NOT_PLAYABLE == 0)
        }
        Object::Ammo(form) => {
            form.data.flags & Ammo::IS_NOT_PLAYABLE == 0
                && !known.bound_ammo.is_some_and(|label| object.labels().contains(&label))
        }
        Object::Armor(_)
        | Object::Book(_)
        | Object::Holotape(_)
        | Object::Ingestible(_)
        | Object::Ingredient(_)
        | Object::Key(_)
        | Object::Light(_)
        | Object::Misc(_) => object.flags() & IS_NOT_PLAYABLE == 0,
    }
}
