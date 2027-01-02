//! Graphs that are added to that of a character while it runs, and taken away again.
//!
//! Each added graph is a state of one state machine. Nothing leads into it but its own events, so taking it away means that
//! these are not heard any more. If it plays just then, it goes on until something else does.

use std::sync::Arc;

use super::{
    Behavior, Graph,
    family::Family,
    machines::Machines,
    names::{EventId, LocalEvent},
    running::Part,
};

/// Whether a graph is there for a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stay {
    /// So many want it.
    Wanted(u32),
    /// Nobody wants it any more, but it still plays.
    Leaving,
    /// It is not there any more. Another one can take its state.
    Gone,
}

impl Graph {
    /// Whether the project has a place for other graphs.
    #[must_use]
    pub fn takes_others(&self) -> bool {
        self.added.is_some()
    }

    /// Adds a graph, such as the one for what a weapon does. Its own events lead into it, and out of the one before.
    ///
    /// Events and variables of the same name are the same, and those that the character lacks do nothing. If the project
    /// has no place for other graphs, nothing happens, and this gives `false`.
    ///
    /// One that is added again is there only once, but has to be [removed](Self::remove) as often as it was added.
    pub fn add(&mut self, behavior: &Behavior) -> bool {
        if self.added.is_none() {
            return false;
        }
        if let Some(known) = self.find_added(behavior) {
            let stay = &mut self.parts[known].stay;
            let was_leaving = *stay == Stay::Leaving;
            *stay = Stay::Wanted(if let Stay::Wanted(others) = *stay { others + 1 } else { 1 });
            if was_leaving {
                self.link();
            }
            return true;
        }
        let part = self.make_part(&behavior.0, false);
        // The first state is that in which no added graph plays.
        let free = self.parts.iter().skip(1).position(|other| other.stay == Stay::Gone);
        let state = free.map_or(self.parts.len(), |free| free + 1);
        if let Some(place) = self.parts.get_mut(state) {
            *place = part;
        } else {
            self.parts.push(part);
        }
        self.order.push(state);
        self.link();
        true
    }

    /// Takes away a graph that was [added](Self::add). If it plays, it does so until an event leads to something else, but
    /// its own events do not lead to it any more.
    ///
    /// Gives `false` if it was not there.
    pub fn remove(&mut self, behavior: &Behavior) -> bool {
        let Some(known) = self.find_added(behavior) else { return false };
        let stay = &mut self.parts[known].stay;
        match *stay {
            Stay::Wanted(others @ 2..) => *stay = Stay::Wanted(others - 1),
            Stay::Wanted(_) => {
                *stay = Stay::Leaving;
                self.forget_unused();
                self.link();
            }
            Stay::Leaving | Stay::Gone => return false,
        }
        true
    }

    /// Whether a graph that was [added](Self::add) plays now, also if it was removed meanwhile.
    #[must_use]
    pub fn is_playing(&self, behavior: &Behavior) -> bool {
        self.find_added(behavior)
            .and_then(|known| self.parts.get(known))
            .is_some_and(|part| self.nodes.is_active(part.node(part.family.root)))
    }

    /// Lets go of graphs that were removed and have ended.
    pub(super) fn forget_unused(&mut self) {
        let mut has_changed = false;
        for index in 1..self.parts.len() {
            let part = &self.parts[index];
            if part.stay == Stay::Leaving && !self.nodes.has_any_of(index, part.nodes()) {
                self.parts[index].stay = Stay::Gone;
                // The last one takes its place in the list, as in the game.
                if let Some(place) = self.order.iter().position(|state| *state == index) {
                    self.order.swap_remove(place);
                }
                has_changed = true;
            }
        }
        if has_changed {
            self.link();
        }
    }

    /// Lists the added graphs anew if their state machine has ended meanwhile.
    pub(super) fn follow_closing(&mut self) {
        if std::mem::take(&mut self.was_closed) {
            self.sort_added();
            self.link();
        }
    }

    /// Puts the added graphs in the order of their states, which the game does when their state machine begins again. If none
    /// of them plays, it also gives free states to the last ones.
    fn sort_added(&mut self) {
        let is_idle = self
            .parts
            .iter()
            .enumerate()
            .skip(1)
            .all(|(state, part)| part.stay == Stay::Gone || !self.nodes.has_any_of(state, part.nodes()));
        let mut state = 1;
        while is_idle && state < self.parts.len() {
            if self.parts[state].stay == Stay::Gone {
                self.parts.swap_remove(state);
            } else {
                state += 1;
            }
        }
        let there = self.parts.iter().enumerate().skip(1).filter(|(_, part)| part.stay != Stay::Gone);
        self.order = there.map(|(state, _)| state).collect();
    }

    fn find_added(&self, behavior: &Behavior) -> Option<usize> {
        let is_it = |part: &Part| part.stay != Stay::Gone && Arc::ptr_eq(&part.family, &behavior.0);
        self.parts.iter().skip(1).position(is_it).map(|index| index + 1)
    }

    /// Makes room for a graph, and finds what its names mean for the character. The graph of the character itself brings the
    /// names.
    pub(super) fn make_part(&mut self, family: &Arc<Family>, is_own: bool) -> Part {
        let events: Box<[_]> = if is_own {
            (0..family.events.len() as u32).map(|own| Some(EventId(own))).collect()
        } else {
            family.events.iter().map(|name| self.events.find(name).map(EventId)).collect()
        };
        let mut local_events = vec![None; self.events.len()];
        for (local, event) in (0..).zip(&events) {
            if let Some(place) = event.and_then(|event| local_events.get_mut(event.0 as usize)) {
                *place = Some(LocalEvent(local));
            }
        }
        let first = self.find_room(family.nodes.len() as u32);
        let variables = (0..).zip(family.variables.iter()).map(|(index, name)| {
            if is_own { Some(index) } else { self.variables.find(name).map(|variable| variable as usize) }
        });
        Part {
            family: Arc::clone(family),
            first,
            variables: variables.collect(),
            properties: family.properties.iter().map(|name| self.properties.get(name)).collect(),
            events,
            local_events: local_events.into(),
            stay: Stay::Wanted(1),
        }
    }

    /// The first number from which so many parts of a graph have room, between or after those of the others.
    fn find_room(&mut self, count: u32) -> u32 {
        let there = self.parts.iter().filter(|part| part.stay != Stay::Gone);
        let mut taken: Vec<_> = there.map(Part::nodes).collect();
        taken.sort_unstable_by_key(|nodes| nodes.start);
        let mut first = 0;
        for nodes in taken {
            if first + count <= nodes.start {
                break;
            }
            first = nodes.end;
        }
        self.nodes.make_room(first + count);
        first
    }

    /// Lists all state machines anew, with the events that lead into them from everywhere. A graph that leaves has none.
    pub(super) fn link(&mut self) {
        self.machines = Machines::default();
        // If several graphs have an event, the last one gets it.
        for state in [0].into_iter().chain(self.order.iter().copied()) {
            let Some(part) = self.parts.get(state) else { continue };
            let parent = self.added.filter(|_| state > 0).map(|added| (added, state));
            let is_linked = part.stay != Stay::Leaving;
            let node = |local| part.node(local);
            self.machines.add(&part.family.machines, parent, node, |event| part.event(event), is_linked);
        }
    }
}
