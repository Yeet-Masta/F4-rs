//! What is known about the parts of a graph while it runs. Parts that are not active have no state.

use std::{ops::Range, sync::Arc};

use super::{
    added::Stay,
    blend::{BlendState, CyclicState, LayersState, SelectorState},
    clip::ClipState,
    family::Family,
    machine::MachineState,
    modifier::Memory,
    names::{EventId, LocalEvent, LocalVariable},
    node::{Clip, Kind, LocalNode, Machine, Member, Modifier, Node},
    offset::OffsetState,
    sync::Sync,
    transition::TransitionState,
    variables::Slot,
};

/// A part of a graph that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum NodeId {
    /// One that the files have, counted over all families.
    Fixed(u32),
    /// A transition. Each one that runs is a copy of what the file has.
    Transition(u32),
}

/// A family of a character, with what its numbers mean for the character.
#[derive(Clone, Debug)]
pub(super) struct Part {
    pub family: Arc<Family>,
    /// The number of its first node.
    pub first: u32,
    pub events: Box<[Option<EventId>]>,
    /// The other way round. If several events have the same name but for capitals, the last one counts.
    pub local_events: Box<[Option<LocalEvent>]>,
    /// The places of its variables. Those that the character lacks follow nothing.
    pub variables: Box<[Option<usize>]>,
    /// The bits of the properties of the character.
    pub properties: Box<[Option<i32>]>,
    pub stay: Stay,
}

/// Where the definition of a part is. It stays valid while the graph changes.
#[derive(Clone, Debug)]
pub(super) struct Home {
    family: Arc<Family>,
    pub part: usize,
    first: u32,
    local: LocalNode,
}

/// A child that plays or changes something now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Child {
    pub node: NodeId,
    pub ignores_events: bool,
    /// Whether it begins again if it is active already.
    pub is_reset: bool,
    /// Whether it is played as fast as its parent says.
    pub follows_parent: bool,
    /// Whether its time stands still.
    pub is_stopped: bool,
}

/// A part that is active, or that was made ready for it.
#[derive(Clone, Debug)]
pub(super) struct Running {
    pub home: Home,
    pub children: Vec<Child>,
    /// The one whose speed it follows.
    pub parent: Option<NodeId>,
    /// How many others have it as a child.
    pub uses: usize,
    /// Its place among those that are active.
    pub index: Option<usize>,
    pub is_activated: bool,
    /// Whether a modifier does its work, which variables can change.
    pub works: bool,
    pub ignores_events: bool,
    pub is_stopped: bool,
    /// For walks through the graph that come to everything once.
    pub is_seen: bool,
    pub enable_changed: bool,
    pub sync: Sync,
    pub state: State,
}

/// What a part remembers, and the numbers in it that follow variables.
#[derive(Clone, Debug)]
pub(super) enum State {
    Nothing,
    Machine(MachineState),
    Clip(ClipState),
    Blend(BlendState),
    Layers(LayersState),
    Selector(SelectorState),
    Cyclic(CyclicState),
    Offset(OffsetState),
    Sequence {
        part: f32,
        time_part: f32,
        time: Option<f32>,
    },
    Transition(TransitionState),
    /// Modifiers that only have others in them. What an event turns on and off has `is_on`.
    Holder {
        is_enabled: bool,
        is_on: bool,
    },
    Modifier {
        is_enabled: bool,
        modifier: Modifier,
        memory: Memory,
    },
}

/// All parts of the graphs of a character. Most are not active.
#[derive(Clone, Debug, Default)]
pub(super) struct Nodes {
    fixed: Vec<Option<Box<Running>>>,
    transitions: Vec<Option<Box<Running>>>,
}

impl Child {
    pub fn new(node: NodeId) -> Self {
        Self { node, ignores_events: false, is_reset: false, follows_parent: false, is_stopped: false }
    }

    pub fn following(node: NodeId) -> Self {
        Self { follows_parent: true, ..Self::new(node) }
    }
}

impl Part {
    /// The numbers of its nodes.
    pub fn nodes(&self) -> Range<u32> {
        self.first..self.first + self.family.nodes.len() as u32
    }

    /// Whether a node belongs to it. Those of a part that is gone can belong to another one.
    pub fn has(&self, node: u32) -> bool {
        self.stay != Stay::Gone && self.nodes().contains(&node)
    }

    pub fn node(&self, local: LocalNode) -> NodeId {
        NodeId::Fixed(self.first + local.0)
    }

    pub fn event(&self, event: LocalEvent) -> Option<EventId> {
        self.events.get(event.0 as usize).copied().flatten()
    }

    pub fn local_event(&self, event: EventId) -> Option<LocalEvent> {
        self.local_events.get(event.0 as usize).copied().flatten()
    }

    pub fn variable(&self, variable: LocalVariable) -> Option<usize> {
        self.variables.get(variable.0 as usize).copied().flatten()
    }

    pub fn property(&self, property: u32) -> Option<i32> {
        self.properties.get(property as usize).copied().flatten()
    }
}

impl Home {
    pub fn new(part: usize, of: &Part, local: LocalNode) -> Self {
        Self { family: Arc::clone(&of.family), part, first: of.first, local }
    }

    pub fn definition(&self) -> Option<&Node> {
        self.family.node(self.local)
    }

    pub fn kind(&self) -> Option<&Kind> {
        Some(&self.definition()?.kind)
    }

    pub fn machine(&self) -> Option<&Machine> {
        if let Kind::Machine(machine) = self.kind()? { Some(machine) } else { None }
    }

    /// The clip that it is, and how long its animation is.
    pub fn clip(&self) -> Option<(&Clip, &super::family::Source)> {
        let Kind::Clip(clip) = self.kind()? else { return None };
        Some((clip, self.family.clips.get(&self.local)?))
    }

    /// Another node of the same family.
    pub fn node(&self, local: LocalNode) -> NodeId {
        NodeId::Fixed(self.first + local.0)
    }

    /// Where another node of the same family is defined.
    pub fn beside(&self, local: LocalNode) -> Self {
        Self { local, ..self.clone() }
    }

    /// What the file of this node says about an event. There is nothing if it does not know the event.
    pub fn event_flags(&self, event: LocalEvent) -> Option<super::read::EventFlags> {
        self.family.graphs.get(self.definition()?.graph)?.get(&event).copied()
    }
}

impl Running {
    pub fn new(home: Home, state: State) -> Self {
        Self {
            home,
            children: Vec::new(),
            parent: None,
            uses: 0,
            index: None,
            is_activated: false,
            works: false,
            ignores_events: false,
            is_stopped: false,
            is_seen: false,
            enable_changed: false,
            sync: Sync::default(),
            state,
        }
    }

    pub fn is_generator(&self) -> bool {
        !matches!(self.state, State::Holder { .. } | State::Modifier { .. })
    }

    /// Whether a modifier is turned on. Everything else always is.
    pub fn is_enabled(&self) -> bool {
        match self.state {
            State::Holder { is_enabled, .. } | State::Modifier { is_enabled, .. } => is_enabled,
            _ => true,
        }
    }
}

impl Nodes {
    pub fn get(&self, node: NodeId) -> Option<&Running> {
        match node {
            NodeId::Fixed(index) => self.fixed.get(index as usize)?.as_deref(),
            NodeId::Transition(index) => self.transitions.get(index as usize)?.as_deref(),
        }
    }

    pub fn get_mut(&mut self, node: NodeId) -> Option<&mut Running> {
        match node {
            NodeId::Fixed(index) => self.fixed.get_mut(index as usize)?.as_deref_mut(),
            NodeId::Transition(index) => self.transitions.get_mut(index as usize)?.as_deref_mut(),
        }
    }

    /// Makes room for at least so many parts of graphs.
    pub fn make_room(&mut self, count: u32) {
        let count = self.fixed.len().max(count as usize);
        self.fixed.resize_with(count, || None);
    }

    /// Whether any part with one of these numbers is active or ready, or a transition of this family goes on.
    pub fn has_any_of(&self, part: usize, nodes: Range<u32>) -> bool {
        let fixed = self.fixed.get(nodes.start as usize..nodes.end as usize).unwrap_or_default();
        fixed.iter().any(Option::is_some) || self.transitions.iter().flatten().any(|running| running.home.part == part)
    }

    pub fn insert(&mut self, node: NodeId, running: Running) {
        let NodeId::Fixed(index) = node else { return };
        if let Some(slot) = self.fixed.get_mut(index as usize) {
            *slot = Some(Box::new(running));
        }
    }

    pub fn insert_transition(&mut self, running: Running) -> NodeId {
        let free = self.transitions.iter().position(Option::is_none).unwrap_or(self.transitions.len());
        self.transitions.resize_with(self.transitions.len().max(free + 1), || None);
        self.transitions[free] = Some(Box::new(running));
        NodeId::Transition(free as u32)
    }

    pub fn remove(&mut self, node: NodeId) {
        let (slots, index) = match node {
            NodeId::Fixed(index) => (&mut self.fixed, index),
            NodeId::Transition(index) => (&mut self.transitions, index),
        };
        if let Some(slot) = slots.get_mut(index as usize) {
            *slot = None;
        }
    }

    pub fn machine(&self, node: NodeId) -> Option<&MachineState> {
        if let State::Machine(machine) = &self.get(node)?.state { Some(machine) } else { None }
    }

    pub fn machine_mut(&mut self, node: NodeId) -> Option<&mut MachineState> {
        if let State::Machine(machine) = &mut self.get_mut(node)?.state { Some(machine) } else { None }
    }

    pub fn transition(&self, node: NodeId) -> Option<&TransitionState> {
        if let State::Transition(transition) = &self.get(node)?.state { Some(transition) } else { None }
    }

    pub fn transition_mut(&mut self, node: NodeId) -> Option<&mut TransitionState> {
        if let State::Transition(transition) = &mut self.get_mut(node)?.state { Some(transition) } else { None }
    }

    pub fn clip_mut(&mut self, node: NodeId) -> Option<&mut ClipState> {
        if let State::Clip(clip) = &mut self.get_mut(node)?.state { Some(clip) } else { None }
    }

    /// A modifier with what it remembers, and whether it is turned on.
    pub fn modifier_mut(&mut self, node: NodeId) -> Option<(bool, &mut Modifier, &mut Memory)> {
        let State::Modifier { is_enabled, modifier, memory } = &mut self.get_mut(node)?.state else { return None };
        Some((*is_enabled, modifier, memory))
    }

    /// Whether a part is active. What was only made ready is not.
    pub fn is_active(&self, node: NodeId) -> bool {
        self.get(node).is_some_and(|running| running.is_activated)
    }
}

impl State {
    /// A number that a variable is bound to.
    pub fn slot(&mut self, member: Member) -> Option<Slot<'_>> {
        match self {
            Self::Nothing => None,
            Self::Machine(machine) => match member {
                Member::StartState => Some(Slot::Integer(&mut machine.start_state)),
                Member::CurrentState => Some(Slot::Integer(&mut machine.current)),
                Member::IsRunning => Some(Slot::Bool(&mut machine.is_running)),
                _ => None,
            },
            Self::Clip(clip) => match member {
                Member::Speed => Some(Slot::Real(&mut clip.settings.speed)),
                Member::StartTime => Some(Slot::Real(&mut clip.settings.start_time)),
                Member::EnforcedDuration => Some(Slot::Real(&mut clip.settings.enforced_duration)),
                Member::UserPart => Some(Slot::Real(&mut clip.settings.user_part)),
                Member::Cropped(side) => Some(Slot::Real(clip.settings.cropped.get_mut(side)?)),
                _ => None,
            },
            Self::Blend(blend) => match member {
                Member::BlendPlace => Some(Slot::Real(&mut blend.place)),
                Member::ChildWeight(child) => Some(Slot::Real(&mut blend.children.get_mut(child)?.weight)),
                _ => None,
            },
            Self::Layers(layers) => match member {
                Member::LayerWeight(layer) => Some(Slot::Real(&mut layers.layers.get_mut(layer)?.full_weight)),
                Member::LayerIsOn(layer) => Some(Slot::Bool(&mut layers.layers.get_mut(layer)?.is_on_at_first)),
                _ => None,
            },
            Self::Selector(selector) => (member == Member::Selected).then_some(Slot::Short(&mut selector.selected)),
            Self::Cyclic(cyclic) => (member == Member::BlendPlace).then_some(Slot::Real(&mut cyclic.place)),
            Self::Offset(offset) => (member == Member::OffsetPlace).then_some(Slot::Real(&mut offset.place)),
            Self::Sequence { part, time_part, .. } => match member {
                Member::SequencePart => Some(Slot::Real(part)),
                Member::SequenceTimePart => Some(Slot::Real(time_part)),
                _ => None,
            },
            Self::Transition(transition) => transition.slot(member),
            Self::Holder { is_enabled, .. } => (member == Member::IsEnabled).then_some(Slot::Bool(is_enabled)),
            Self::Modifier { is_enabled, modifier, .. } => {
                if member == Member::IsEnabled {
                    Some(Slot::Bool(is_enabled))
                } else {
                    modifier.slot(member)
                }
            }
        }
    }
}
