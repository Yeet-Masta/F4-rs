//! References that have to do with each other.

use std::collections::HashMap;

use f4_forms::{Any, FormId, Link, keyword::Keyword, placed::LinkedObject};
use f4_save::ReferenceChanges;
use slotmap::SecondaryMap;

use crate::{ReferenceKey, References};

/// Which references are linked to which.
///
/// Both sides are kept by number, as the other one can be in a cell that is not loaded.
#[derive(Clone, Debug, Default)]
pub struct Links {
    linked: SecondaryMap<ReferenceKey, Vec<LinkedObject>>,
    /// What is linked to a reference, with the keyword, in the order in which it came.
    children: HashMap<FormId, Vec<LinkedChild>>,
}

/// Something that is linked to a reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkedChild {
    /// What the link is for.
    pub keyword: Option<Link<Keyword>>,
    /// The reference that has the link.
    pub child: FormId,
}

impl Links {
    /// All links of a reference, in the order of its record.
    pub fn of(&self, key: ReferenceKey) -> &[LinkedObject] {
        self.linked.get(key).map_or(&[], Vec::as_slice)
    }

    /// All references in the world that are linked to this one.
    ///
    /// The original loses some: if one is linked for two reasons and one link changes, it loses both.
    pub fn children(&self, id: FormId) -> &[LinkedChild] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn add_all(&mut self, key: ReferenceKey, id: FormId, linked: &[LinkedObject]) {
        if linked.is_empty() {
            return;
        }
        for link in linked {
            self.add_child(link.object, LinkedChild { keyword: link.keyword, child: id });
        }
        self.linked.insert(key, linked.to_vec());
    }

    pub(crate) fn remove(&mut self, key: ReferenceKey, id: FormId) {
        for link in self.linked.remove(key).into_iter().flatten() {
            self.remove_child(link.object, id);
        }
    }

    fn set(&mut self, key: ReferenceKey, link: LinkedObject) {
        if let Some(links) = self.linked.get_mut(key) {
            match links.iter_mut().find(|old| old.keyword == link.keyword) {
                Some(old) => *old = link,
                None => links.push(link),
            }
        } else if link.object.is_some() {
            self.linked.insert(key, vec![link]);
        }
    }

    fn add_child(&mut self, parent: Option<Link<Any>>, child: LinkedChild) {
        let Some(parent) = parent else { return };
        let children = self.children.entry(parent.id).or_default();
        if !children.contains(&child) {
            children.push(child);
        }
    }

    /// Takes out all links from a child. The last ones come into the gaps.
    fn remove_child(&mut self, parent: Option<Link<Any>>, child: FormId) {
        let Some(parent) = parent else { return };
        let Some(children) = self.children.get_mut(&parent.id) else { return };
        while let Some(place) = children.iter().position(|old| old.child == child) {
            children.swap_remove(place);
        }
        if children.is_empty() {
            self.children.remove(&parent.id);
        }
    }
}

impl References {
    /// What a reference is linked to for a keyword, or without one.
    ///
    /// Aliases of quests can link it to something else. That comes first, and is up to the quests.
    pub fn linked(&self, key: ReferenceKey, keyword: Option<Link<Keyword>>) -> Option<Link<Any>> {
        self.extra.links.of(key).iter().find(|link| link.keyword == keyword)?.object
    }

    /// Links a reference to another one for a keyword, or to nothing.
    pub fn set_linked(&mut self, key: ReferenceKey, keyword: Option<Link<Keyword>>, object: Option<Link<Any>>) {
        let old = self.linked(key, keyword);
        let Some(reference) = self.get_mut(key).filter(|_| old != object) else { return };
        reference.changes |= ReferenceChanges::LINKS;
        let child = reference.id();
        let links = &mut self.extra.links;
        links.set(key, LinkedObject { keyword, object });
        links.remove_child(old, child);
        links.add_child(object, LinkedChild { keyword, child });
    }
}
