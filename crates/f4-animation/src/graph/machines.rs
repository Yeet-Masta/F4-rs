//! The state machines of a graph as a tree, for transitions that lead into machines that are not active yet.

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

use super::{
    family::Family,
    names::LocalEvent,
    node::{Kind, LocalNode, TransitionKind, Way, WayFlags},
};

/// State machines, each of which comes after the one that it is in.
#[derive(Clone, Debug)]
pub(super) struct Machines<Node, Event> {
    pub all: Vec<Place<Node, Event>>,
    by_node: HashMap<Node, usize>,
    /// Which machines have a transition for an event that always counts.
    by_event: HashMap<Event, Vec<usize>>,
    /// Which machines have such transitions without an event.
    eventless: Vec<usize>,
}

/// Where a state machine is, and its transitions whose events count even if it is not active.
#[derive(Clone, Debug)]
pub(super) struct Place<Node, Event> {
    pub node: Node,
    /// The machine that it is in, and in which of its states, counted from 0.
    pub parent: Option<(usize, usize)>,
    /// The first machine in each state.
    pub nested: Vec<Option<usize>>,
    /// Numbers of transitions among the wildcards.
    by_event: HashMap<Event, usize>,
    /// The same for those without an event, by priority.
    pub eventless: Vec<usize>,
}

impl<Node, Event> Default for Machines<Node, Event> {
    fn default() -> Self {
        Self { all: Vec::new(), by_node: HashMap::new(), by_event: HashMap::new(), eventless: Vec::new() }
    }
}

impl<Node: Copy + Eq + Hash, Event: Copy + Eq + Hash> Machines<Node, Event> {
    pub fn place(&self, node: Node) -> Option<&Place<Node, Event>> {
        self.all.get(*self.by_node.get(&node)?)
    }

    /// The machines that have a transition for an event, with its number among their wildcards.
    pub fn for_event(&self, event: Event) -> Vec<(usize, usize)> {
        let machines = self.by_event.get(&event).into_iter().flatten();
        machines.filter_map(|&machine| Some((machine, *self.all.get(machine)?.by_event.get(&event)?))).collect()
    }

    /// The machines that have transitions without an event.
    pub fn without_event(&self) -> &[usize] {
        &self.eventless
    }

    /// Adds the machines of other graphs, whose first one is in a state of a machine that is here already. Unless they are
    /// linked, events only count for them while they are active.
    pub fn add<N: Copy + Eq + Hash, E: Copy + Eq + Hash>(
        &mut self,
        others: &Machines<N, E>,
        parent: Option<(Node, usize)>,
        node: impl Fn(N) -> Node,
        event: impl Fn(E) -> Option<Event>,
        is_linked: bool,
    ) {
        let offset = self.all.len();
        let parent = parent.and_then(|(node, state)| Some((*self.by_node.get(&node)?, state)));
        for place in &others.all {
            let number = self.all.len();
            // The order does not matter, as each event has one entry.
            let by_event = place.by_event.iter().filter(|_| is_linked);
            let by_event = by_event.filter_map(|(key, way)| Some((event(*key)?, *way)));
            let place = Place {
                node: node(place.node),
                parent: place.parent.map(|(parent, state)| (parent + offset, state)).or(parent),
                nested: place.nested.iter().map(|nested| nested.map(|nested| nested + offset)).collect(),
                by_event: by_event.collect(),
                eventless: if is_linked { place.eventless.clone() } else { Vec::new() },
            };
            for event in place.by_event.keys() {
                self.by_event.entry(*event).or_default().push(number);
            }
            if !place.eventless.is_empty() {
                self.eventless.push(number);
            }
            self.by_node.insert(place.node, number);
            self.all.push(place);
        }
        if let Some((parent, state)) = parent
            && offset < self.all.len()
            && let Some(place) = self.all.get_mut(parent)
        {
            place.nested.resize(place.nested.len().max(state + 1), None);
            place.nested[state] = Some(offset);
        }
    }
}

/// The parts of a node that play, in the order in which machines are looked for.
pub(super) fn playing_parts(kind: &Kind) -> Vec<Option<LocalNode>> {
    match kind {
        Kind::Graph { root } => vec![Some(*root)],
        Kind::Reference { graph } => vec![*graph],
        Kind::Machine(machine) => machine.states.iter().map(|state| state.generator).collect(),
        Kind::Added { rest } => vec![Some(*rest)],
        Kind::Blend(blend) => blend.children.iter().map(|child| child.generator).collect(),
        Kind::Layers(layers) => layers.layers.iter().map(|layer| layer.generator).collect(),
        Kind::Selector(selector) => selector.generators.to_vec(),
        Kind::Modified { generator, .. } => vec![*generator],
        Kind::Wrapper { child } => vec![*child],
        Kind::Offset { child, clip, .. } => vec![*child, *clip],
        Kind::Bones { children, .. } => children.iter().copied().map(Some).collect(),
        Kind::Cyclic(cyclic) => vec![cyclic.blend],
        Kind::Transition(transition) => match transition.way {
            TransitionKind::Through { generator, .. } => vec![generator],
            TransitionKind::Fade { .. } => Vec::new(),
        },
        Kind::Clip(_)
        | Kind::Rest
        | Kind::Sequence(_)
        | Kind::Modifiers { .. }
        | Kind::Driven(_)
        | Kind::Once { .. }
        | Kind::Modifier { .. } => Vec::new(),
    }
}

/// The transitions of a machine whose events always count.
fn global_ways(ways: &[Way]) -> (HashMap<LocalEvent, usize>, Vec<usize>) {
    let mut by_event = HashMap::<_, usize>::new();
    let mut eventless = Vec::<usize>::new();
    for (number, way) in ways.iter().enumerate().filter(|(_, way)| way.flags.contains(WayFlags::IS_GLOBAL)) {
        let goes_before = |other: usize| way.priority > ways[other].priority;
        if let Some(event) = way.event {
            let best = by_event.entry(event).or_insert(number);
            if goes_before(*best) {
                *best = number;
            }
        } else {
            let place = eventless.iter().position(|&other| goes_before(other)).unwrap_or(eventless.len());
            eventless.insert(place, number);
        }
    }
    (by_event, eventless)
}

impl Machines<LocalNode, LocalEvent> {
    /// Finds the machines of a family.
    pub fn of(family: &Family) -> Self {
        /// What is left to do for a node.
        enum Step {
            Enter { node: LocalNode, parent: Option<(usize, usize)> },
            Leave { node: LocalNode, parts: Vec<LocalNode> },
        }
        let mut machines = Self::default();
        let mut seen = HashSet::new();
        // The first machine at or below each node that was left.
        let mut first = HashMap::<LocalNode, Option<usize>>::new();
        let mut steps = vec![Step::Enter { node: family.root, parent: None }];
        while let Some(step) = steps.pop() {
            match step {
                Step::Enter { node, parent } => {
                    let Some(definition) = family.node(node) else { continue };
                    if !seen.insert(node) {
                        // It is in several places: the others have the same machine in them.
                        if let (Some(Some(known)), Some((parent, state))) = (first.get(&node), parent) {
                            machines.nest(parent, state, *known);
                        }
                        continue;
                    }
                    let parts = playing_parts(&definition.kind);
                    let ways = match &definition.kind {
                        Kind::Machine(machine) => Some(&*machine.wildcards),
                        Kind::Added { .. } => Some(&[][..]),
                        _ => None,
                    };
                    let own = ways.map(|ways| machines.enter(node, parent, parts.len(), ways));
                    first.insert(node, own);
                    steps.push(Step::Leave { node, parts: parts.iter().flatten().copied().collect() });
                    for (state, part) in parts.into_iter().enumerate().rev() {
                        let parent = own.map(|own| (own, state)).or(parent);
                        steps.extend(part.map(|node| Step::Enter { node, parent }));
                    }
                }
                Step::Leave { node, parts } => {
                    if first.get(&node).is_none_or(Option::is_none) {
                        let found = parts.iter().find_map(|part| first.get(part).copied().flatten());
                        first.insert(node, found);
                    }
                }
            }
        }
        machines
    }

    fn enter(&mut self, node: LocalNode, parent: Option<(usize, usize)>, states: usize, ways: &[Way]) -> usize {
        let number = self.all.len();
        let (by_event, eventless) = global_ways(ways);
        for event in by_event.keys() {
            self.by_event.entry(*event).or_default().push(number);
        }
        if !eventless.is_empty() {
            self.eventless.push(number);
        }
        self.by_node.insert(node, number);
        self.all.push(Place { node, parent, nested: vec![None; states], by_event, eventless });
        if let Some((parent, state)) = parent {
            self.nest(parent, state, number);
        }
        number
    }

    /// Says that a machine is in a state of another one. The last one that was found counts.
    fn nest(&mut self, parent: usize, state: usize, number: usize) {
        if let Some(nested) = self.all.get_mut(parent).and_then(|place| place.nested.get_mut(state)) {
            *nested = Some(number);
        }
    }
}
