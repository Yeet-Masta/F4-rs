//! Who listens to whom.

use std::{collections::HashMap, hash::Hash, mem};

use f4_core::name::Name;

use crate::{Handle, heap::ObjectId};

/// Objects that listen to the events of something else.
#[derive(Debug, Default)]
pub(in crate::machine) struct Listeners {
    /// To what happens to things.
    pub events: Sources<Handle>,
    /// To what scripts make up.
    pub custom: Sources<ObjectId>,
}

/// The names of events, each with those who listen to it.
pub(in crate::machine) type Events<'a> = Vec<(Name, &'a [ObjectId])>;

/// For each source and the name of each event, those who listen in the order in which they began.
#[derive(Debug)]
pub(in crate::machine) struct Sources<K>(HashMap<K, HashMap<Name, Vec<ObjectId>>>);

// A derived one would need `K` to have the same trait.
impl<K> Default for Sources<K> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Hash + Eq + Copy> Sources<K> {
    fn get(&self, source: K, event: Name) -> &[ObjectId] {
        self.0.get(&source).and_then(|events| events.get(&event)).map_or(&[], Vec::as_slice)
    }

    fn add(&mut self, source: K, event: Name, listener: ObjectId) {
        let listeners = self.0.entry(source).or_default().entry(event).or_default();
        if !listeners.contains(&listener) {
            listeners.push(listener);
        }
    }

    fn remove(&mut self, source: K, event: Name, listener: ObjectId) {
        let Some(events) = self.0.get_mut(&source) else { return };
        if let Some(listeners) = events.get_mut(&event) {
            listeners.retain(|&other| other != listener);
        }
        events.retain(|_, listeners| !listeners.is_empty());
        if events.is_empty() {
            self.0.remove(&source);
        }
    }

    fn remove_everywhere(&mut self, listener: ObjectId) {
        self.0.retain(|_, events| {
            events.retain(|_, listeners| {
                listeners.retain(|&other| other != listener);
                !listeners.is_empty()
            });
            !events.is_empty()
        });
    }

    /// Everybody, in the order of numbers that sources have, and then of the names of events.
    pub fn in_order(&self, number: impl Fn(K) -> u64) -> Vec<(K, Events<'_>)> {
        let all = self.0.iter().map(|(&source, events)| {
            let mut events: Vec<_> = events.iter().map(|(&event, listeners)| (event, listeners.as_slice())).collect();
            events.sort_unstable_by_key(|(event, _)| event.to_lowercase());
            (source, events)
        });
        let mut all: Vec<_> = all.collect();
        all.sort_unstable_by_key(|&(source, _)| number(source));
        all
    }

    /// Forgets those who listened to something, if others take their place.
    pub fn replace(&mut self, source: K, events: HashMap<Name, Vec<ObjectId>>) {
        if !events.is_empty() {
            self.0.insert(source, events);
        }
    }

    fn listeners(&self) -> impl Iterator<Item = ObjectId> {
        self.0.values().flat_map(HashMap::values).flatten().copied()
    }
}

impl Listeners {
    pub fn to_events(&self, source: Handle, event: Name) -> &[ObjectId] {
        self.events.get(source, event)
    }

    pub fn to_script(&self, source: ObjectId, event: Name) -> &[ObjectId] {
        self.custom.get(source, event)
    }

    pub fn add_to_events(&mut self, source: Handle, event: Name, listener: ObjectId) {
        self.events.add(source, event, listener);
    }

    pub fn add_to_script(&mut self, source: ObjectId, event: Name, listener: ObjectId) {
        self.custom.add(source, event, listener);
    }

    pub fn remove_from_events(&mut self, source: Handle, event: Name, listener: ObjectId) {
        self.events.remove(source, event, listener);
    }

    pub fn remove_from_script(&mut self, source: ObjectId, event: Name, listener: ObjectId) {
        self.custom.remove(source, event, listener);
    }

    pub fn remove_from_all_events(&mut self, listener: ObjectId) {
        self.events.remove_everywhere(listener);
    }

    pub fn remove_from_all_scripts(&mut self, listener: ObjectId) {
        self.custom.remove_everywhere(listener);
    }

    /// Says that what happened to one thing happens to another from now on. Those who listened to that one before are
    /// forgotten, but only if somebody takes their place.
    pub fn move_source(&mut self, from: Handle, to: Handle) {
        if let Some(events) = self.events.0.get_mut(&from).map(mem::take) {
            self.events.0.remove(&from);
            self.events.0.insert(to, events);
        }
    }

    /// All objects that are needed for this.
    pub fn objects(&self) -> impl Iterator<Item = ObjectId> {
        self.events.listeners().chain(self.custom.listeners()).chain(self.custom.0.keys().copied())
    }
}
