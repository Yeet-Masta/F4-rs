//! References that are only there with others.

use std::collections::HashMap;

use f4_forms::{Any, FormId, Link, placed};
use f4_save::ReferenceChanges;
use slotmap::SecondaryMap;

use crate::{Reference, ReferenceKey, References};

/// What a reference is only there with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnableParent {
    /// The other reference.
    pub parent: Link<Any>,
    /// Bits such as [`IS_OPPOSITE`](Self::IS_OPPOSITE). What the others mean is not known.
    pub flags: u8,
}

impl EnableParent {
    /// It is only there without the other one.
    pub const IS_OPPOSITE: u8 = 1;
    /// It is there at once and does not fade in.
    pub const POPS_IN: u8 = 1 << 1;
    /// It is gone at once and does not fade out.
    pub const POPS_OUT: u8 = 1 << 2;

    /// Whether it is not there if this is so of the other one.
    fn is_disabled(self, is_parent_disabled: bool) -> bool {
        is_parent_disabled != (self.flags & Self::IS_OPPOSITE != 0)
    }
}

impl From<placed::EnableParent> for EnableParent {
    fn from(record: placed::EnableParent) -> Self {
        let placed::EnableParent { object, flags } = record;
        Self { parent: object, flags }
    }
}

/// An [`EnableParent`] of a reference, and how the reference was before it followed that.
#[derive(Clone, Copy, Debug)]
struct Dependence {
    parent: EnableParent,
    was_disabled: bool,
    had_change: bool,
}

/// Which references are only there with which.
#[derive(Clone, Debug, Default)]
pub struct Enabling {
    parents: SecondaryMap<ReferenceKey, Dependence>,
    /// What is only there with a reference, the last one first.
    children: HashMap<FormId, Vec<FormId>>,
}

impl Enabling {
    /// What a reference is only there with.
    pub fn parent(&self, key: ReferenceKey) -> Option<EnableParent> {
        self.parents.get(key).map(|dependence| dependence.parent)
    }

    /// The references in the world that are only there with this one, the last one that came first.
    pub fn children(&self, id: FormId) -> &[FormId] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn remove(&mut self, key: ReferenceKey, id: FormId) {
        let Some(Dependence { parent: EnableParent { parent, .. }, .. }) = self.parents.remove(key) else { return };
        let Some(children) = self.children.get_mut(&parent.id) else { return };
        children.retain(|&child| child != id);
        if children.is_empty() {
            self.children.remove(&parent.id);
        }
    }
}

impl References {
    /// Lets a reference that just came into the world follow what it is only there with, and lets those follow that
    /// are only there with it. As in the original, that counts as a change that has to be saved.
    ///
    /// If references are only there with each other in a circle, the one with the lowest number is there on its own.
    /// The original takes the one that it read first, which mostly is the same.
    pub(crate) fn follow_enable_parent(&mut self, key: ReferenceKey, parent: Option<EnableParent>) {
        let Some(reference) = self.get(key) else { return };
        let id = reference.id();
        let (was_disabled, had_change) =
            (reference.is_disabled(), reference.changes.contains(ReferenceChanges::FORM_FLAGS));
        if let Some(parent) = parent {
            let enabling = &mut self.extra.enabling;
            enabling.parents.insert(key, Dependence { parent, was_disabled, had_change });
            enabling.children.entry(parent.parent.id).or_default().insert(0, id);
            if let Some(first) = self.lowest_in_circle(key) {
                self.forget_enable_parent(first);
            }
            if let Some(parent) = self.extra.enabling.parent(key)
                && let Some(is_parent_disabled) = self.key(parent.parent.id).map(|key| self.is_disabled(key))
                && let Some(reference) = self.get_mut(key)
            {
                reference.set_disabled(parent.is_disabled(is_parent_disabled));
            }
        }
        self.update_enabled_with(key);
    }

    /// The reference with the lowest number among those that this one is only there with, if it is one of them itself.
    fn lowest_in_circle(&self, key: ReferenceKey) -> Option<ReferenceKey> {
        let next = |key| self.key(self.extra.enabling.parent(key)?.parent.id);
        let mut lowest = key;
        let mut place = next(key)?;
        while place != key {
            lowest = std::cmp::min_by_key(lowest, place, |&key| self.get(key).map(Reference::id));
            place = next(place)?;
        }
        Some(lowest)
    }

    /// Lets a reference be there on its own, as it was at first.
    fn forget_enable_parent(&mut self, key: ReferenceKey) {
        let Some(&Dependence { was_disabled, had_change, .. }) = self.extra.enabling.parents.get(key) else { return };
        let Some(reference) = self.get_mut(key) else { return };
        reference.set_disabled(was_disabled);
        reference.changes.set(ReferenceChanges::FORM_FLAGS, had_change);
        let id = reference.id();
        self.extra.enabling.remove(key, id);
        self.update_enabled_with(key);
    }

    fn is_disabled(&self, key: ReferenceKey) -> bool {
        self.get(key).is_some_and(Reference::is_disabled)
    }

    /// Lets all references follow that are only there with this one, after it came or went, and those that are only
    /// there with them. Gives the ones that came or went themselves.
    pub fn update_enabled_with(&mut self, key: ReferenceKey) -> Vec<ReferenceKey> {
        let mut changed = Vec::new();
        self.update_children(key, &mut changed);
        changed
    }

    fn update_children(&mut self, key: ReferenceKey, changed: &mut Vec<ReferenceKey>) {
        let Some(parent) = self.get(key) else { return };
        let is_parent_disabled = parent.is_disabled();
        for child in self.extra.enabling.children(parent.id()).to_vec() {
            let Some(child) = self.key(child) else { continue };
            let Some(link) = self.extra.enabling.parent(child) else { continue };
            let Some(reference) = self.get_mut(child) else { continue };
            let is_disabled = link.is_disabled(is_parent_disabled);
            if reference.is_disabled() != is_disabled {
                reference.set_disabled(is_disabled);
                changed.push(child);
                self.update_children(child, changed);
            }
        }
    }
}
