//! Things that are used together with others, such as the lamps of a switch.

use std::collections::{HashMap, HashSet};

use f4_forms::{FormId, placed::ActivateParents};
use f4_world::{Reference, ReferenceKey, References};
use slotmap::SecondaryMap;

use super::{Activation, Labels, Surroundings, Use};

/// What is used when something else is, its _parent_.
///
/// Both sides are kept by number, as the other one can be in a cell that is not loaded.
#[derive(Clone, Debug, Default)]
pub struct Parents {
    of: SecondaryMap<ReferenceKey, Child>,
    /// What belongs to a parent, in the order in which it is used: the last one that came first.
    children: HashMap<FormId, Vec<FormId>>,
    /// Since when parents have been used whose children wait, in seconds.
    waiting: SecondaryMap<ReferenceKey, f32>,
}

/// Something that has parents.
#[derive(Clone, Debug, Default)]
struct Child {
    /// Whether it cannot be used in another way.
    is_only_for_parents: bool,
    /// The parents, with the seconds that pass until it is used too.
    parents: Vec<(FormId, f32)>,
}

impl Parents {
    /// Takes over what a record says about something that comes into the world.
    pub fn add(&mut self, key: ReferenceKey, id: FormId, record: &ActivateParents) {
        /// The flag of something that cannot be used by itself.
        const ONLY_FOR_PARENTS: u8 = 1;
        let parents: Vec<_> = record.parents.iter().filter_map(|&(parent, delay)| Some((parent?.id, delay))).collect();
        for &(parent, _) in &parents {
            let children = self.children.entry(parent).or_default();
            if !children.contains(&id) {
                children.insert(0, id);
            }
        }
        self.of.insert(key, Child { is_only_for_parents: record.flags & ONLY_FOR_PARENTS != 0, parents });
    }

    /// Forgets something that is not in the world any more. Its own children stay, as it can come back.
    pub(super) fn remove(&mut self, key: ReferenceKey, id: FormId) {
        self.waiting.remove(key);
        for (parent, _) in self.of.remove(key).into_iter().flat_map(|child| child.parents) {
            if let Some(children) = self.children.get_mut(&parent) {
                children.retain(|&child| child != id);
            }
        }
    }

    /// Whether something cannot be used in another way than through its parents.
    pub fn is_only_for_parents(&self, key: ReferenceKey) -> bool {
        self.of.get(key).is_some_and(|child| child.is_only_for_parents)
    }

    /// Whether something is used when another thing is.
    pub fn has_parent(&self, key: ReferenceKey, parent: FormId) -> bool {
        self.delay(key, parent).is_some()
    }

    fn delay(&self, key: ReferenceKey, parent: FormId) -> Option<f32> {
        self.of.get(key)?.parents.iter().find(|(id, _)| *id == parent).map(|&(_, delay)| delay)
    }

    /// What is used when something is.
    pub fn children(&self, parent: FormId) -> &[FormId] {
        self.children.get(&parent).map_or(&[], Vec::as_slice)
    }

    /// Whether something could get a parent without being used by itself in the end. Disabled and deleted things cannot be
    /// one, nor can what does nothing.
    pub fn can_be_parent(&self, child: ReferenceKey, parent: ReferenceKey, references: &References) -> bool {
        const DELETED: u32 = 1 << 5;
        /// Something that the game does not show, and for which nobody knows another reason.
        const IGNORED: u32 = 1 << 14;
        let (Some(child_id), Some(other)) = (references.get(child).map(Reference::id), references.get(parent)) else {
            return false;
        };
        if other.flags & (DELETED | IGNORED) != 0 || other.id() == child_id {
            return false;
        }
        self.has_parent(child, other.id()) || !self.leads_to(other.id(), child_id, references)
    }

    /// Whether `from` is `to`, or is used when `to` is, maybe through others.
    fn leads_to(&self, from: FormId, to: FormId, references: &References) -> bool {
        let mut seen = HashSet::new();
        let mut open = vec![from];
        while let Some(id) = open.pop() {
            if id == to {
                return true;
            }
            if seen.insert(id)
                && let Some(child) = references.key(id).and_then(|key| self.of.get(key))
            {
                open.extend(child.parents.iter().map(|&(parent, _)| parent));
            }
        }
        false
    }

    /// Whether something was used whose children still wait.
    pub fn is_waiting(&self, parent: ReferenceKey) -> bool {
        self.waiting.contains_key(parent)
    }
}

impl<S: Surroundings> Activation<'_, S> {
    /// Uses what belongs to something. What has to wait comes with [`update`](Self::update).
    pub(super) fn use_children(&mut self, parent: ReferenceKey, by: Option<ReferenceKey>, link: u32) {
        let Some(id) = self.references.get(parent).map(Reference::id) else { return };
        let Labels { ash_pile, .. } = self.labels;
        let is_ash_pile = ash_pile.is_some_and(|label| {
            self.base(parent).is_some_and(|base| self.surroundings.base_has_keyword(base.id, label))
        });
        // Ashes do nothing by themselves, so whoever used them uses what belongs to them.
        let by = if is_ash_pile { by } else { Some(parent) };
        for child in self.uses.parents.children(id).to_vec() {
            let Some(child) = self.references.key(child) else { continue };
            if self.uses.parents.delay(child, id).unwrap_or(0.0) > 0.0 {
                self.uses.parents.waiting.entry(parent).map(|entry| entry.or_insert(0.0));
            } else {
                self.activate_in_chain(child, &Use { by, ..Use::by(parent) }, link + 1);
            }
        }
    }

    /// Lets time go by for what waits to be used. Menus that stop the game hold it up.
    pub fn update(&mut self, seconds: f32) {
        let waiting: Vec<_> = self.uses.parents.waiting.iter().map(|(parent, &time)| (parent, time)).collect();
        for (parent, before) in waiting {
            let now = before + seconds;
            let id = self.references.get(parent).map(Reference::id);
            let children = id.map(|id| (id, self.uses.parents.children(id).to_vec()));
            let mut goes_on = false;
            for (id, child) in children.into_iter().flat_map(|(id, all)| all.into_iter().map(move |child| (id, child))) {
                let Some(child) = self.references.key(child) else { continue };
                let delay = self.uses.parents.delay(child, id).unwrap_or(0.0);
                if delay > now {
                    goes_on = true;
                } else if delay > before {
                    self.activate_in_chain(child, &Use::by(parent), 0);
                }
            }
            if goes_on {
                self.uses.parents.waiting.insert(parent, now);
            } else {
                self.uses.parents.waiting.remove(parent);
            }
        }
    }
}
