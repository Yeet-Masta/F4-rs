//! Behavior graphs: which animations play, and when one turns into another.
//!
//! [`Project::load`] reads the graph of a character, a creature or a thing, with all that it refers to. A [`Graph`] runs
//! it: one sets its variables, [sends](Graph::send) it events, and lets time [pass](Graph::step). Then it says
//! [which clips play](Graph::clips), where in them it is and how much of each there is, and which
//! [states](Graph::states) its state machines are in.
//!
//! People, and most creatures, have little in the graph of their project. What they do on foot or with a weapon is in
//! graphs of their own, each a [`Behavior`], that are [added](Graph::add) to it.
//!
//! [`Graph::play`] also gives the pose of all bones, and how the whole character moves. What it looks and aims at comes with
//! [`Graph::set_around`]. Graphs are read once, and can then run for any number of characters, on any thread.
//!
//! Inside, a graph is a tree of nodes. Each step goes through those that are active from the leaves to the root, and then
//! works out [how fast](sync) each has to play for all to keep step.

mod active;
mod aim;
mod blend;
mod clip;
mod curve;
mod expression;
mod family;
mod feet;
mod look;
mod machine;
mod machines;
mod modifier;
mod names;
mod node;
mod offset;
mod project;
mod ragdoll;
mod random;
mod read;
mod rule;
mod running;
mod sequence;
mod sync;
mod transition;
mod variables;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use glam::Vec4;

use self::{
    active::Direction,
    blend::Outputs,
    machines::Machines,
    names::{EventId, LocalEvent, Names},
    node::{Kind, Listens, LocalNode, Payload, Signal, Tag},
    random::Dice,
    running::{Home, NodeId, Nodes, Part},
    variables::Values,
};
pub use self::{
    aim::{Around, Passing},
    blend::Played,
    family::Files,
    feet::{Feet, Hands, Stand},
    look::{PlayedClip, PlayedSequence, SequencePlace, State},
    project::{Behavior, Project},
    ragdoll::{Bodies, Follow, PlaceMode, Power, RagdollControls, Shares},
    rule::{Tween, Tweening},
};

/// An event that came out of a graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// Its name. Those who look for it should ignore the case.
    pub name: String,
    /// What comes with it. Most have nothing.
    pub payload: String,
}

/// A graph that runs for a character.
#[derive(Clone, Debug)]
pub struct Graph {
    /// The family of the project, and those of the graphs that were added, in order.
    parts: Vec<Part>,
    nodes: Nodes,
    /// The active nodes, each after its children. Those that ended since this was listed are missing.
    active: Vec<Option<NodeId>>,
    root: NodeId,
    events: Names,
    variables: Names,
    values: Values,
    /// The properties of the character by name, which never change.
    properties: Arc<project::Properties>,
    /// The event that stands for each one in a clip that is mirrored.
    mirrored: Arc<[EventId]>,
    body: Arc<project::Body>,
    machines: Machines<NodeId, EventId>,
    /// Whose events count during a transition that does not say it.
    listens: Listens,
    /// Where the states for added graphs are.
    added: Option<NodeId>,
    /// Which states of the whole character are active, the most important one first.
    tags: Vec<(Tag, NodeId)>,
    dice: Dice,
    /// Events that wait until everything has played.
    queue: Vec<(EventId, Option<Payload>)>,
    /// Whether events are lost, because what sends them should be quiet.
    is_muted: bool,
    /// Whether the active nodes have to be listed anew.
    needs_update: bool,
    /// Whether a modifier was turned on or off since then.
    enable_changed: bool,
    /// Nodes that were made ready, but that may not become active.
    orphans: Vec<NodeId>,
    response: Response,
    /// Events that came out since the last step.
    heard: Vec<Event>,
    /// What the character looks and aims at.
    around: Around,
    /// The ragdoll of the character.
    bodies: Option<Bodies>,
}

/// What an event did.
#[derive(Clone, Copy, Debug, Default)]
struct Response {
    has_transition: bool,
    /// Whether something else than a state machine changed.
    has_changed: bool,
    /// Whether state machines have to go back to their first states.
    restarts: bool,
}

impl Response {
    fn is_any(self) -> bool {
        self.has_transition || self.has_changed || self.restarts
    }
}

impl Graph {
    /// Begins a graph in its first states. Its events come with the first step.
    ///
    /// Some of its choices are random, such as which idle plays. The same `seed` gives the same ones. The game takes a
    /// [number](f4_core::random::Random::number) for each character.
    #[must_use]
    pub fn new(project: &Project, seed: u32) -> Self {
        let family = &project.family;
        let mut graph = Self {
            parts: Vec::new(),
            nodes: Nodes::default(),
            active: Vec::new(),
            root: NodeId::Fixed(family.root.0),
            events: family.events.clone(),
            variables: family.variables.clone(),
            values: Values::new(family.starts.iter().map(|(_, value)| *value), &family.vectors, family.grips),
            properties: Arc::clone(&project.properties),
            mirrored: Arc::clone(&project.mirrored),
            body: Arc::clone(&project.body),
            machines: Machines::default(),
            listens: project.listens,
            added: family.added.map(|added| NodeId::Fixed(added.0)),
            tags: Vec::new(),
            dice: Dice::new(seed),
            queue: Vec::new(),
            is_muted: false,
            needs_update: false,
            enable_changed: false,
            orphans: Vec::new(),
            response: Response::default(),
            heard: Vec::new(),
            around: Around::default(),
            bodies: None,
        };
        graph.add_part(family, None);
        graph.hold(graph.root, false);
        graph.update_active();
        graph.sync_all();
        graph
    }

    /// Adds a graph, such as the one for what a weapon does. Its own events lead into it, and out of the one before.
    ///
    /// Events and variables of the same name are the same, and those that the character lacks do nothing. If the project
    /// has no place for other graphs, nothing happens, and this gives `false`.
    pub fn add(&mut self, behavior: &Behavior) -> bool {
        let Some(added) = self.added else { return false };
        let state = self.parts.len();
        self.add_part(&behavior.0, Some((added, state)));
        true
    }

    fn add_part(&mut self, family: &Arc<family::Family>, parent: Option<(NodeId, usize)>) {
        let first = self.nodes.extend(family.nodes.len());
        let events: Box<[_]> = family.events.iter().map(|name| self.events.find(name).map(EventId)).collect();
        let events =
            if parent.is_some() { events } else { (0..events.len() as u32).map(|own| Some(EventId(own))).collect() };
        let mut local_events = vec![None; self.events.len()];
        for (local, event) in (0..).zip(&events) {
            if let Some(place) = event.and_then(|event| local_events.get_mut(event.0 as usize)) {
                *place = Some(LocalEvent(local));
            }
        }
        let own = parent.is_none();
        let variables = (0..).zip(family.variables.iter()).map(|(index, name)| {
            if own { Some(index) } else { self.variables.find(name).map(|variable| variable as usize) }
        });
        let part = Part {
            family: Arc::clone(family),
            first,
            variables: variables.collect(),
            properties: family.properties.iter().map(|name| self.properties.get(name)).collect(),
            events,
            local_events: local_events.into(),
        };
        let node = |local: LocalNode| part.node(local);
        self.machines.add(&family.machines, parent, node, |event| part.event(event));
        self.parts.push(part);
    }

    /// Sets a variable with a fraction. Gives `false` if there is none with this name.
    pub fn set_real(&mut self, name: &str, value: f32) -> bool {
        self.set_integer(name, value.to_bits().cast_signed())
    }

    /// Sets a variable that is a whole number, or yes or no. Gives `false` if there is none with this name.
    pub fn set_integer(&mut self, name: &str, value: i32) -> bool {
        let Some(variable) = self.variables.find(name) else { return false };
        self.values.set(variable as usize, value);
        true
    }

    /// A variable with a fraction.
    #[must_use]
    pub fn real(&self, name: &str) -> Option<f32> {
        self.integer(name).map(|bits| f32::from_bits(bits.cast_unsigned()))
    }

    /// A variable that is a whole number, or yes or no.
    #[must_use]
    pub fn integer(&self, name: &str) -> Option<i32> {
        self.variables.find(name).map(|variable| self.values.get(variable as usize))
    }

    /// Sets a variable that is a place, a direction or a rotation. Gives `false` if there is none with this name.
    pub fn set_vector(&mut self, name: &str, value: Vec4) -> bool {
        let place = self.variables.find(name).and_then(|variable| self.values.vector_mut(variable as usize));
        place.map(|place| *place = value).is_some()
    }

    /// Says what is around the character, which counts from the next step on.
    pub fn set_around(&mut self, around: Around) {
        self.around = around;
    }

    /// Gives the character its ragdoll, or says where it is now. Without one, a graph says nothing about ragdolls, and
    /// nobody gets up where theirs lies.
    pub fn set_bodies(&mut self, bodies: Option<Bodies>) {
        self.bodies = bodies;
    }

    /// Says that bones of the ragdoll were touched, by something that does not belong to the character. `is_touched` gets
    /// the numbers that files have for bones. Graphs that wait for that send an event with the next step.
    pub fn touch(&mut self, is_touched: &dyn Fn(usize) -> bool) {
        for node in self.active.iter().copied().flatten() {
            if let Some((_, node::Modifier::Ragdoll(ragdoll), _)) = self.nodes.modifier_mut(node) {
                ragdoll.touch(is_touched);
            }
        }
    }

    /// The names of all events that the character knows.
    pub fn events(&self) -> impl Iterator<Item = &str> {
        self.events.iter()
    }

    /// The names of all variables, with whether each has a fraction.
    pub fn variables(&self) -> impl Iterator<Item = (&str, bool)> {
        let kinds = self.parts.first().into_iter().flat_map(|part| &part.family.starts);
        self.variables.iter().zip(kinds).map(|(name, (kind, _))| (name, *kind == variables::Kind::Real))
    }

    /// Sends an event, and says whether it changed anything. The events that it leads to come with the next step.
    pub fn send(&mut self, event: &str) -> bool {
        let Some(event) = self.events.find(event) else { return false };
        self.response = Response::default();
        let is_used = self.hear(EventId(event)).is_any();
        if is_used {
            self.pass_on_events();
        }
        is_used
    }

    /// Lets time pass, and gives the events that came since the last step. [`play`](Self::play) also says what the bones
    /// do, which takes longer. Without that, variables do not learn how far somebody turned to look or aim at something.
    pub fn step(&mut self, seconds: f32) -> Vec<Event> {
        self.step_with(seconds, None)
    }

    /// Lets time pass, and works out what each node plays if there is a place for it.
    fn step_with(&mut self, seconds: f32, outputs: Option<&mut Outputs>) -> Vec<Event> {
        self.update(seconds);
        self.change_what_played(outputs);
        self.pass_on_events();
        std::mem::take(&mut self.heard)
    }

    fn update(&mut self, seconds: f32) {
        self.bind_all_enabled();
        if self.needs_update {
            self.update_active();
            self.sync_all();
        }
        for (index, seconds) in self.shares_of_time(seconds).into_iter().enumerate() {
            // What ended meanwhile is left out.
            let Some(node) = self.active.get(index).copied().flatten() else { continue };
            self.is_muted = self.nodes.get(node).is_some_and(|running| running.ignores_events);
            if self.updates(node) {
                self.update_node(node, seconds);
            }
            self.is_muted = false;
        }
        self.follow_eventless();
        if self.needs_update {
            self.update_active();
        }
        self.sync_all();
    }

    /// How much time passes for each active node. Some stand still, and clips are as fast as they have to be to keep step.
    fn shares_of_time(&self, seconds: f32) -> Vec<f32> {
        let mut shares = vec![0.0; self.active.len()];
        if seconds == 0.0 {
            return shares;
        }
        for (index, node) in self.active.iter().enumerate().rev() {
            let Some(running) = node.and_then(|node| self.nodes.get(node)) else { continue };
            let parent = running.parent.and_then(|parent| self.nodes.get(parent)?.index);
            let parent_stands_still = parent.is_some_and(|parent| shares[parent] == 0.0);
            if running.is_stopped || parent_stands_still {
                continue;
            }
            shares[index] = seconds;
            if running.children.is_empty() && running.is_generator() {
                let mut next = Some(running);
                while let Some(running) = next {
                    if running.is_generator() {
                        shares[index] *= running.sync.speed;
                    }
                    next = running.parent.and_then(|parent| self.nodes.get(parent));
                }
            }
        }
        shares
    }

    fn update_node(&mut self, node: NodeId, seconds: f32) {
        let Some(running) = self.nodes.get(node) else { return };
        if !running.is_generator() {
            self.update_modifier(node, seconds);
            return;
        }
        let home = running.home.clone();
        let has_output = self.bind(node, Direction::ToNode);
        match home.kind() {
            Some(Kind::Machine(_) | Kind::Added { .. }) => self.update_machine(node, seconds),
            Some(Kind::Clip(_)) => self.update_clip(node, seconds),
            Some(Kind::Blend(blend)) => self.update_blend(node, blend, seconds),
            Some(Kind::Layers(layers)) => self.update_layers(node, layers, seconds),
            Some(Kind::Selector(selector)) => self.update_selector(node, selector),
            Some(Kind::Cyclic(cyclic)) => self.update_cyclic(node, cyclic, seconds),
            Some(Kind::Sequence(sequence)) => self.update_sequence(node, sequence, seconds),
            Some(Kind::Offset { .. }) => self.update_offset(node),
            Some(Kind::Transition(_)) => self.update_transition(node, seconds),
            Some(
                Kind::Graph { .. }
                | Kind::Reference { .. }
                | Kind::Modified { .. }
                | Kind::Wrapper { .. }
                | Kind::Bones { .. }
                | Kind::Rest
                | Kind::Modifiers { .. }
                | Kind::Driven(_)
                | Kind::Once { .. }
                | Kind::Modifier { .. },
            )
            | None => {}
        }
        if has_output {
            self.bind(node, Direction::FromNode);
        }
    }

    /// Lets modifiers that work on what was played do so.
    fn change_what_played(&mut self, mut outputs: Option<&mut Outputs>) {
        for index in 0..self.active.len() {
            let Some(node) = self.active[index] else { continue };
            let Some(home) =
                self.nodes.get(node).filter(|running| running.is_generator()).map(|running| running.home.clone())
            else {
                continue;
            };
            let has_output = self.bind(node, Direction::ToNode);
            if let Some(outputs) = &mut outputs {
                self.play_node(node, outputs);
            }
            if let Some(Kind::Modified { modifier: Some(modifier), .. }) = home.kind() {
                let output = outputs.as_mut().and_then(|outputs| outputs.get_mut(node));
                let played = self.nodes.get(node).map_or(0.0, |running| running.sync.duration);
                self.modify(home.node(*modifier), output, played);
            }
            if has_output {
                self.bind(node, Direction::FromNode);
            }
        }
    }

    /// Takes the transitions that need no event, and that count wherever one is.
    fn follow_eventless(&mut self) {
        for machine in self.machines.without_event().to_vec() {
            let ways = self.machines.all.get(machine).map(|place| place.eventless.clone()).unwrap_or_default();
            for way in ways {
                if self.follow_global(machine, way) {
                    break;
                }
            }
        }
    }

    /// Works out the length and speed of everything that plays, from the leaves to the root.
    fn sync_all(&mut self) {
        for index in 0..self.active.len() {
            let Some(node) = self.active[index] else { continue };
            let Some(running) = self.nodes.get(node).filter(|running| running.is_generator()) else { continue };
            let home = running.home.clone();
            let child = |local: &Option<LocalNode>| local.map(|local| home.node(local));
            let same_as = match home.kind() {
                Some(Kind::Graph { root }) => Some(home.node(*root)),
                Some(Kind::Reference { graph: played } | Kind::Modified { generator: played, .. }) => child(played),
                Some(Kind::Wrapper { child: played } | Kind::Offset { child: played, .. }) => child(played),
                Some(Kind::Bones { children, .. }) => children.first().map(|played| home.node(*played)),
                Some(Kind::Cyclic(cyclic)) => child(&cyclic.blend),
                Some(Kind::Machine(_) | Kind::Added { .. }) => self.playing_in(node),
                Some(Kind::Selector(selector)) => self.selected_in(node, selector),
                Some(Kind::Clip(_)) => {
                    self.sync_clip(node);
                    continue;
                }
                Some(Kind::Blend(blend)) => {
                    self.sync_blend(node, blend);
                    continue;
                }
                Some(Kind::Layers(layers)) => {
                    self.sync_layers(node, layers);
                    continue;
                }
                Some(Kind::Transition(_)) => {
                    self.sync_transition(node);
                    continue;
                }
                Some(
                    Kind::Rest
                    | Kind::Sequence(_)
                    | Kind::Modifiers { .. }
                    | Kind::Driven(_)
                    | Kind::Once { .. }
                    | Kind::Modifier { .. },
                )
                | None => None,
            };
            let played = same_as.and_then(|played| self.nodes.get(played)).map(|played| played.sync);
            if let Some(running) = self.nodes.get_mut(node) {
                match played {
                    Some(played) => running.sync = played,
                    None => running.sync.give_up(),
                }
            }
        }
    }

    /// Lets an event wait until everything has played.
    fn emit(&mut self, home: &Home, signal: &Signal) {
        if let Some(event) = signal.event
            && !self.is_muted
            && let Some(event) = self.parts.get(home.part).and_then(|part| part.event(event))
        {
            self.queue.push((event, signal.payload.clone()));
        }
    }

    /// Lets the whole graph hear the events that came out of it, which can lead to more, and keeps them for outside.
    fn pass_on_events(&mut self) {
        /// Events that lead to each other in a circle end here.
        const MOST_ROUNDS: usize = 5;
        let mut heard = Vec::new();
        for _ in 0..MOST_ROUNDS {
            let all = std::mem::take(&mut self.queue);
            if all.is_empty() {
                break;
            }
            let mut events: Vec<(EventId, Option<Payload>)> = Vec::new();
            for event in all {
                self.keep(&mut heard, event.0, event.1.as_ref());
                if !events.contains(&event) {
                    events.push(event);
                }
            }
            for (event, _) in events {
                self.hear(event);
            }
        }
        self.queue.clear();
        self.heard.append(&mut heard);
    }

    /// Keeps an event for outside. Entering and leaving the same at once counts as nothing.
    fn keep(&self, heard: &mut Vec<Event>, event: EventId, payload: Option<&Payload>) {
        const ENTER: &str = "Enter";
        const EXIT: &str = "Exit";
        let Some(name) = self.events.name(event.0) else { return };
        let payload = payload.map_or("", |payload| &*payload.0);
        let is = |kept: &Event, payload: &str| {
            kept.name.eq_ignore_ascii_case(name) && kept.payload.eq_ignore_ascii_case(payload)
        };
        let opposite = if payload.eq_ignore_ascii_case(ENTER) {
            Some(EXIT)
        } else if payload.eq_ignore_ascii_case(EXIT) {
            Some(ENTER)
        } else {
            None
        };
        if let Some(place) = opposite.and_then(|opposite| heard.iter().position(|kept| is(kept, opposite))) {
            heard.remove(place);
        } else if !heard.iter().any(|kept| is(kept, payload)) {
            heard.push(Event { name: name.to_owned(), payload: payload.to_owned() });
        }
    }

    /// Lets all active nodes hear an event, and says what it did.
    fn hear(&mut self, event: EventId) -> Response {
        let before = std::mem::take(&mut self.response);
        for index in 0..self.active.len() {
            let Some(node) = self.active.get(index).copied().flatten() else { continue };
            let Some(running) = self.nodes.get(node).filter(|running| !running.ignores_events) else { continue };
            let home = running.home.clone();
            let is_generator = running.is_generator();
            let Some(event) = self.parts.get(home.part).and_then(|part| part.local_event(event)) else { continue };
            // Graphs do not hear what is not in their own list.
            if home.event_flags(event).is_none() {
                continue;
            }
            match home.kind() {
                Some(Kind::Machine(_) | Kind::Added { .. }) => self.event_in_machine(node, &home, Some(event)),
                Some(Kind::Blend(blend)) => self.event_in_blend(node, blend, event),
                Some(Kind::Layers(layers)) => self.event_in_layers(node, layers, event),
                Some(Kind::Cyclic(cyclic)) => self.event_in_cyclic(node, cyclic, event),
                _ if !is_generator => self.event_in_modifier(node, &home, event),
                _ => {}
            }
        }
        if !self.response.has_transition {
            for (machine, way) in self.machines.for_event(event) {
                self.follow_global(machine, way);
            }
        }
        self.catch_up();
        if self.response.restarts {
            for index in 0..self.active.len() {
                let Some(node) = self.active.get(index).copied().flatten() else { continue };
                if self.nodes.machine(node).is_some()
                    && let Some(home) = self.home(node)
                {
                    self.bind(node, Direction::ToNode);
                    self.event_in_machine(node, &home, None);
                }
            }
            self.catch_up();
        }
        let after = self.response;
        self.response = Response {
            has_transition: before.has_transition || after.has_transition,
            has_changed: before.has_changed || after.has_changed,
            restarts: before.restarts || after.restarts,
        };
        self.response
    }

    /// Lists the active nodes anew if something changed.
    fn catch_up(&mut self) {
        if self.needs_update {
            self.update_active();
            self.sync_all();
        }
    }
}

/// A graph can be made on one thread and run on another.
const _: () = {
    const fn is_sendable<T: Send + Sync>() {}
    is_sendable::<Graph>();
    is_sendable::<Project>();
    is_sendable::<Behavior>();
};
