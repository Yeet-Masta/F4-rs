//! References that are only there with others.

use std::collections::{HashMap, HashSet};

use f4_forms::{Any, FormId, Link, placed};
use slotmap::SecondaryMap;

use crate::{ReferenceKey, References};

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

/// Which references are only there with which.
#[derive(Clone, Debug, Default)]
pub struct Enabling {
    parents: SecondaryMap<ReferenceKey, EnableParent>,
    /// What is only there with a reference, the last one first.
    children: HashMap<FormId, Vec<FormId>>,
}

impl Enabling {
    /// What a reference is only there with.
    pub fn parent(&self, key: ReferenceKey) -> Option<EnableParent> {
        self.parents.get(key).copied()
    }

    /// The references in the world that are only there with this one, the last one that came first.
    pub fn children(&self, id: FormId) -> &[FormId] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn remove(&mut self, key: ReferenceKey, id: FormId) {
        let Some(EnableParent { parent, .. }) = self.parents.remove(key) else { return };
        let Some(children) = self.children.get_mut(&parent.id) else { return };
        children.retain(|&child| child != id);
        if children.is_empty() {
            self.children.remove(&parent.id);
        }
    }
}

impl References {
    /// Lets a reference only be there with another one, from now on. Returns whether that is possible: it is not if the
    /// other one is only there with this one, also by way of others.
    pub(crate) fn add_enable_parent(&mut self, key: ReferenceKey, parent: EnableParent) -> bool {
        let Some(reference) = self.get(key) else { return false };
        let id = reference.id();
        if self.depends_on(parent.parent.id, id) {
            return false;
        }
        let enabling = &mut self.extra.enabling;
        enabling.remove(key, id);
        enabling.parents.insert(key, parent);
        enabling.children.entry(parent.parent.id).or_default().insert(0, id);
        if let Some(is_parent_disabled) = self.is_disabled(parent.parent.id)
            && let Some(reference) = self.get_mut(key)
        {
            reference.set_disabled(parent.is_disabled(is_parent_disabled));
        }
        true
    }

    /// Whether a reference is another one, or only there with it, as far as they are in the world.
    fn depends_on(&self, mut id: FormId, other: FormId) -> bool {
        let mut seen = HashSet::new();
        while id != other {
            let parent = self.key(id).and_then(|key| self.extra.enabling.parent(key));
            let Some(EnableParent { parent, .. }) = parent.filter(|_| seen.insert(id)) else { return false };
            id = parent.id;
        }
        true
    }

    fn is_disabled(&self, id: FormId) -> Option<bool> {
        Some(self.get(self.key(id)?)?.is_disabled())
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
