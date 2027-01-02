//! Scripts that are told once when something happens, if they want to know just that.

use super::Listener;
use crate::Handle;

/// Who wants to know what, in the order in which they began. Each thing and script is there once, and has filters.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Filtered<K, F>(Vec<Watched<K, F>>);

/// What a script wants to know about a thing.
#[derive(Clone, Debug, PartialEq)]
struct Watched<K, F> {
    thing: K,
    listener: Listener,
    filters: Vec<F>,
}

// A derived one would need `K` and `F` to have the same trait.
impl<K, F> Default for Filtered<K, F> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: PartialEq, F: PartialEq> Filtered<K, F> {
    fn find_mut(&mut self, thing: &K, listener: Listener) -> Option<&mut Vec<F>> {
        let watched = self.0.iter_mut().find(|watched| watched.thing == *thing && watched.listener == listener);
        watched.map(|watched| &mut watched.filters)
    }

    /// Adds a filter for a script, if it is not there.
    pub fn register(&mut self, thing: K, listener: Listener, filter: F) {
        match self.find_mut(&thing, listener) {
            Some(filters) if filters.contains(&filter) => {}
            Some(filters) => filters.push(filter),
            None => self.0.push(Watched { thing, listener, filters: vec![filter] }),
        }
    }

    /// Removes a filter of a script. The last one takes its place.
    pub fn unregister(&mut self, thing: &K, listener: Listener, filter: &F) {
        let Some(filters) = self.find_mut(thing, listener) else { return };
        if let Some(place) = filters.iter().position(|other| other == filter) {
            filters.swap_remove(place);
            self.clean();
        }
    }

    /// Removes all filters of a script, for one thing or for all.
    pub fn unregister_all(&mut self, listener: Listener, thing: Option<&K>) {
        self.0.retain(|watched| watched.listener != listener || thing.is_some_and(|thing| watched.thing != *thing));
    }

    /// Everybody who has a filter for this thing that lets through what has happened, each once. The first such filter of
    /// each is gone then, and the last one takes its place.
    pub fn take(&mut self, thing: &K, mut lets_through: impl FnMut(&F) -> bool) -> Vec<Listener> {
        let mut told = Vec::new();
        for Watched { listener, filters, .. } in self.0.iter_mut().filter(|watched| watched.thing == *thing) {
            if let Some(place) = filters.iter().position(&mut lets_through) {
                filters.swap_remove(place);
                told.push(*listener);
            }
        }
        self.clean();
        told
    }

    /// Removes filters, for all things and scripts.
    pub fn retain_filters(&mut self, mut is_kept: impl FnMut(&F) -> bool) {
        for watched in &mut self.0 {
            watched.filters.retain(&mut is_kept);
        }
        self.clean();
    }

    pub fn filters_mut(&mut self) -> impl Iterator<Item = &mut F> {
        self.0.iter_mut().flat_map(|watched| &mut watched.filters)
    }

    pub fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.0.iter_mut().map(|watched| &mut watched.listener)
    }

    /// Forgets those who have no filter left.
    fn clean(&mut self) {
        self.0.retain(|watched| !watched.filters.is_empty());
    }
}

impl<F> Filtered<Handle, F> {
    /// Lets nobody wait for what happens to a thing that is gone.
    pub fn forget_thing(&mut self, thing: Handle) {
        self.0.retain(|watched| watched.thing != thing);
    }

    /// Gives a thing another handle. Who wanted to know something of the one that had it before is forgotten, if
    /// somebody takes their place.
    pub fn rename(&mut self, from: Handle, to: Handle) {
        if from != to && self.0.iter().any(|watched| watched.thing == from) {
            self.forget_thing(to);
            for watched in self.0.iter_mut().filter(|watched| watched.thing == from) {
                watched.thing = to;
            }
        }
    }
}
