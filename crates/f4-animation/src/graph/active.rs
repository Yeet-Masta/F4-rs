//! Which parts of a graph are active: those that are children of others that are.

use std::sync::Arc;

use super::{
    Graph,
    blend::{BlendState, CyclicState, LayersState, SelectorState},
    clip::ClipState,
    machine::MachineState,
    modifier::Memory,
    node::{Kind, Machine, Member, Source, Transition},
    offset::OffsetState,
    running::{Child, Home, NodeId, Running, State},
    transition::TransitionState,
    variables::Slot,
};

/// Which way values go between variables and nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    ToNode,
    FromNode,
}

/// The state of a part before it is activated.
fn first_state(kind: &Kind) -> State {
    match kind {
        Kind::Machine(machine) => State::Machine(MachineState::new(machine)),
        Kind::Added { .. } => State::Machine(MachineState::default()),
        Kind::Clip(clip) => State::Clip(ClipState::new(clip)),
        Kind::Blend(blend) => State::Blend(BlendState::new(blend)),
        Kind::Layers(layers) => State::Layers(LayersState::new(layers)),
        Kind::Selector(selector) => State::Selector(SelectorState::new(selector)),
        Kind::Cyclic(cyclic) => State::Cyclic(CyclicState::new(cyclic)),
        Kind::Offset { place, .. } => State::Offset(OffsetState::new(*place)),
        Kind::Sequence(sequence) => State::Sequence { part: sequence.part, time_part: sequence.time_part, time: None },
        Kind::Modifiers { is_enabled, .. } | Kind::Once { is_enabled, .. } => {
            State::Holder { is_enabled: *is_enabled, is_on: false }
        }
        Kind::Driven(driven) => State::Holder { is_enabled: driven.is_enabled, is_on: false },
        Kind::Modifier { is_enabled, modifier } => {
            State::Modifier { is_enabled: *is_enabled, modifier: modifier.clone(), memory: Memory::default() }
        }
        Kind::Graph { .. }
        | Kind::Reference { .. }
        | Kind::Modified { .. }
        | Kind::Wrapper { .. }
        | Kind::Bones { .. }
        | Kind::Rest
        | Kind::Transition(_) => State::Nothing,
    }
}

impl Graph {
    /// Where the definition of a part is, whether it is active or not.
    pub(super) fn home(&self, node: NodeId) -> Option<Home> {
        match node {
            NodeId::Fixed(number) => {
                let part = self.parts.partition_point(|part| part.first <= number).checked_sub(1)?;
                let of = self.parts.get(part)?;
                Some(Home::new(part, of, super::node::LocalNode(number - of.first)))
            }
            NodeId::Transition(_) => Some(self.nodes.get(node)?.home.clone()),
        }
    }

    /// Makes a part ready, if it is not yet. It becomes active once another one has it as a child.
    pub(super) fn prepare(&mut self, node: NodeId) -> Option<&mut Running> {
        if self.nodes.get(node).is_none() {
            let home = self.home(node)?;
            let state = first_state(home.kind()?);
            self.nodes.insert(node, Running::new(home, state));
        }
        self.nodes.get_mut(node)
    }

    /// Makes a copy of a transition of a file, which is there until it is [released](Self::release).
    pub(super) fn copy_transition(
        &mut self,
        effect: NodeId,
        from: Option<NodeId>,
        to: Option<NodeId>,
    ) -> Option<NodeId> {
        let home = self.home(effect)?;
        let Kind::Transition(Transition { way, to_self, listens }) = home.kind()? else { return None };
        let through = match way {
            super::node::TransitionKind::Through { generator, .. } => generator.map(|generator| home.node(generator)),
            super::node::TransitionKind::Fade { .. } => None,
        };
        let listens = listens.unwrap_or(self.listens);
        let state = TransitionState::new(way, *to_self, listens, from, to, through);
        Some(self.nodes.insert_transition(Running::new(home, State::Transition(state))))
    }

    /// Ends the life of a transition. If it is still active, it goes when nothing has it as a child any more.
    pub(super) fn release(&mut self, transition: NodeId) {
        if self.nodes.get(transition).is_some_and(|running| running.uses == 0) {
            self.nodes.remove(transition);
        } else if let Some(state) = self.nodes.transition_mut(transition) {
            state.is_held = false;
        }
    }

    /// Copies values between the variables and a part. Says whether variables follow the part.
    pub(super) fn bind(&mut self, node: NodeId, direction: Direction) -> bool {
        let Some(running) = self.nodes.get_mut(node) else { return false };
        let Some(part) = self.parts.get(running.home.part) else { return false };
        let Some(definition) = running.home.definition() else { return false };
        let bindings = &definition.bindings;
        if direction == Direction::FromNode && !bindings.has_output {
            return false;
        }
        for binding in &bindings.all {
            if binding.is_output != (direction == Direction::FromNode) {
                continue;
            }
            let Some(slot) = running.state.slot(binding.member) else { continue };
            if let Slot::Vector(vector) = slot {
                let place =
                    if let Source::Variable(variable) = binding.source { part.variable(variable) } else { None };
                let value = place.and_then(|place| self.values.vector(place));
                value.into_iter().for_each(|value| *vector = value);
                continue;
            }
            if let Slot::Grip(grip) = slot {
                let place =
                    if let Source::Variable(variable) = binding.source { part.variable(variable) } else { None };
                match direction {
                    Direction::ToNode => {
                        place.and_then(|place| self.values.grip(place)).into_iter().for_each(|held| *grip = held);
                    }
                    Direction::FromNode => {
                        place.and_then(|place| self.values.grip_mut(place)).into_iter().for_each(|held| *held = *grip);
                    }
                }
                continue;
            }
            if let Slot::Bones(bones) = slot {
                if let Source::Property(property) = binding.source
                    && let Some(found) = part.property(property).and_then(|value| self.properties.bones(value))
                {
                    *bones = Arc::clone(found);
                }
                continue;
            }
            match (direction, binding.source) {
                (Direction::ToNode, source) => {
                    let bits = match source {
                        Source::Variable(variable) => part.variable(variable).map(|place| self.values.get(place)),
                        Source::Property(property) => part.property(property),
                    };
                    let has_changed = bits.is_some_and(|bits| slot.take(bits, binding.kind));
                    running.enable_changed |= has_changed && binding.member == Member::IsEnabled;
                }
                (Direction::FromNode, Source::Variable(variable)) => {
                    if let (Some(place), Some(bits)) = (part.variable(variable), slot.give(binding.kind)) {
                        self.values.set(place, bits);
                    }
                }
                (Direction::FromNode, Source::Property(_)) => {}
            }
        }
        let has_bindings = !bindings.all.is_empty();
        let has_output = bindings.has_output;
        if has_bindings && running.enable_changed {
            self.enable_changed = true;
            self.needs_update = true;
        }
        has_output
    }

    /// Gives a modifier the variable that turns it on and off, and nothing else.
    fn bind_enabled(&mut self, node: NodeId) {
        let Some(running) = self.nodes.get_mut(node) else { return };
        let Some(part) = self.parts.get(running.home.part) else { return };
        let Some(definition) = running.home.definition() else { return };
        let binding = definition.bindings.all.iter().find(|binding| binding.member == Member::IsEnabled);
        let Some(binding) = binding else { return };
        let bits = match binding.source {
            Source::Variable(variable) => part.variable(variable).map(|place| self.values.get(place)),
            Source::Property(property) => part.property(property),
        };
        let Some(Slot::Bool(slot)) = running.state.slot(Member::IsEnabled) else { return };
        running.enable_changed |= bits.is_some_and(|bits| Slot::Bool(slot).take(bits, binding.kind));
        if running.enable_changed {
            self.enable_changed = true;
            self.needs_update = true;
        }
    }

    /// Lets a part be the child of one more. It is activated if it was not active, or if it `is_reset`.
    pub(super) fn hold(&mut self, node: NodeId, is_reset: bool) {
        let Some(running) = self.prepare(node) else { return };
        if is_reset || !running.is_activated {
            let was_active = running.is_activated;
            let has_output = self.bind(node, Direction::ToNode);
            if was_active {
                self.deactivate(node);
                if has_output {
                    self.bind(node, Direction::FromNode);
                }
            }
            if let Some(running) = self.nodes.get_mut(node) {
                (running.is_activated, running.works) = (true, false);
            }
            self.activate(node);
            if let Some(running) = self.nodes.get_mut(node) {
                running.works = !running.is_generator() && running.is_enabled();
            }
            if has_output {
                self.bind(node, Direction::FromNode);
            }
            self.find_children(node, is_reset);
        }
        if let Some(running) = self.nodes.get_mut(node) {
            running.uses += 1;
        }
    }

    /// Lets a part be the child of one less. Without any it is not active any more, and forgets everything.
    pub(super) fn drop_one(&mut self, node: NodeId) {
        let Some(running) = self.nodes.get_mut(node) else { return };
        running.uses = running.uses.saturating_sub(1);
        if running.uses > 0 {
            return;
        }
        for child in std::mem::take(&mut running.children) {
            self.drop_one(child.node);
        }
        let has_output = self.bind(node, Direction::ToNode);
        self.deactivate(node);
        if has_output {
            self.bind(node, Direction::FromNode);
        }
        let Some(running) = self.nodes.get_mut(node) else { return };
        if let Some(place) = running.index.take().and_then(|index| self.active.get_mut(index)) {
            *place = None;
        }
        running.is_activated = false;
        let transitions =
            if let State::Selector(selector) = &mut running.state { selector.take_transitions() } else { Vec::new() };
        for transition in transitions {
            self.release(transition);
        }
        let Some(running) = self.nodes.get(node) else { return };
        if !matches!(&running.state, State::Transition(transition) if transition.is_held) {
            self.nodes.remove(node);
        }
    }

    /// Finds the children that a part has now. Others that it had are dropped.
    pub(super) fn find_children(&mut self, node: NodeId, is_reset: bool) {
        let children = self.children_of(node);
        let Some(running) = self.nodes.get_mut(node) else { return };
        let old = std::mem::replace(&mut running.children, children.clone());
        for child in children {
            self.hold(child.node, is_reset || child.is_reset);
        }
        for child in old {
            self.drop_one(child.node);
        }
    }

    /// Finds the children of a part that changed, and the active parts before they are needed again.
    pub(super) fn request_update(&mut self, node: NodeId) {
        self.find_children(node, false);
        self.needs_update = true;
    }

    /// The active children of a part. What plays comes first.
    fn children_of(&mut self, node: NodeId) -> Vec<Child> {
        let Some(running) = self.nodes.get_mut(node) else { return Vec::new() };
        let home = running.home.clone();
        let Some(kind) = home.kind() else { return Vec::new() };
        let one = |local: &Option<_>| local.map(|local| home.node(local));
        match (kind, &mut running.state) {
            (Kind::Graph { root }, _) => vec![Child::following(home.node(*root))],
            (Kind::Reference { graph: child }, _) => one(child).map(Child::following).into_iter().collect(),
            (Kind::Wrapper { child } | Kind::Offset { child, .. }, _) => {
                one(child).map(Child::following).into_iter().collect()
            }
            (Kind::Modified { generator, modifier }, _) => {
                let generator = one(generator).map(Child::following);
                generator.into_iter().chain(one(modifier).map(Child::new)).collect()
            }
            (Kind::Bones { children, .. }, _) => children.iter().map(|child| Child::new(home.node(*child))).collect(),
            (Kind::Cyclic(cyclic), _) => one(&cyclic.blend).map(Child::following).into_iter().collect(),
            (Kind::Modifiers { modifiers, .. }, State::Holder { is_enabled: true, .. }) => {
                modifiers.iter().map(|modifier| Child::new(home.node(*modifier))).collect()
            }
            (Kind::Driven(driven), State::Holder { is_enabled: true, is_on: true }) => {
                one(&driven.modifier).map(Child::new).into_iter().collect()
            }
            (Kind::Blend(blend), State::Blend(state)) => state.children(blend, &home),
            (Kind::Layers(layers), State::Layers(state)) => state.children(layers, &home),
            (Kind::Selector(selector), State::Selector(state)) => state.children(selector, &home),
            (Kind::Transition(_), State::Transition(transition)) => {
                let children = transition.children();
                transition.children_are_found();
                children
            }
            (Kind::Machine(_) | Kind::Added { .. }, _) => {
                self.playing_in(node).map(Child::following).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn activate(&mut self, node: NodeId) {
        let Some(running) = self.nodes.get(node) else { return };
        let home = running.home.clone();
        match home.kind() {
            Some(Kind::Machine(_) | Kind::Added { .. }) => self.activate_machine(node),
            Some(Kind::Clip(_)) => self.activate_clip(node),
            Some(Kind::Blend(blend)) => self.activate_blend(node, blend),
            Some(Kind::Layers(layers)) => self.activate_layers(node, layers),
            Some(Kind::Selector(selector)) => self.activate_selector(node, selector),
            Some(Kind::Cyclic(cyclic)) => self.activate_cyclic(node, cyclic),
            Some(Kind::Sequence(_)) => self.restart_sequence(node),
            Some(Kind::Transition(_)) => self.activate_transition(node),
            Some(Kind::Driven(driven)) => {
                if let Some(Running { state: State::Holder { is_on, .. }, .. }) = self.nodes.get_mut(node) {
                    *is_on = driven.is_on_at_first;
                }
            }
            Some(Kind::Once { at_start: Some(modifier), .. }) => {
                if running.is_enabled() {
                    self.run_once(home.node(*modifier));
                }
            }
            Some(Kind::Modifier { .. }) => self.activate_modifier(node),
            Some(
                Kind::Graph { .. }
                | Kind::Reference { .. }
                | Kind::Modified { .. }
                | Kind::Wrapper { .. }
                | Kind::Offset { .. }
                | Kind::Bones { .. }
                | Kind::Rest
                | Kind::Modifiers { .. }
                | Kind::Once { at_start: None, .. },
            )
            | None => {}
        }
    }

    pub(super) fn deactivate(&mut self, node: NodeId) {
        let Some(running) = self.nodes.get_mut(node) else { return };
        let home = running.home.clone();
        match &mut running.state {
            State::Machine(_) => self.deactivate_machine(node),
            State::Clip(clip) => clip.keeps_time = false,
            State::Blend(blend) => blend.deactivate(),
            State::Transition(transition) => transition.deactivate(),
            State::Modifier { .. } => self.deactivate_modifier(node),
            State::Holder { .. } => {
                if let Some(Kind::Once { at_end: Some(modifier), .. }) = home.kind() {
                    self.run_once(home.node(*modifier));
                }
            }
            State::Nothing
            | State::Layers(_)
            | State::Selector(_)
            | State::Cyclic(_)
            | State::Offset(_)
            | State::Sequence { .. } => {}
        }
    }

    /// Lets a modifier do its work a single time.
    fn run_once(&mut self, modifier: NodeId) {
        if self.prepare(modifier).is_none() {
            return;
        }
        let has_output = self.bind(modifier, Direction::ToNode);
        self.activate(modifier);
        if let Some(running) = self.nodes.get_mut(modifier) {
            running.is_activated = true;
        }
        self.update_modifier(modifier, 0.0);
        self.deactivate(modifier);
        if has_output {
            self.bind(modifier, Direction::FromNode);
        }
        if self.nodes.get(modifier).is_some_and(|running| running.uses == 0) {
            self.nodes.remove(modifier);
        }
    }

    /// Takes the variables that turn modifiers on and off, for all that are active.
    pub(super) fn bind_all_enabled(&mut self) {
        for index in 0..self.active.len() {
            if let Some(node) = self.active[index] {
                self.bind_enabled(node);
            }
        }
    }

    /// Lists the active parts anew, each after its children.
    pub(super) fn update_active(&mut self) {
        if std::mem::take(&mut self.enable_changed) {
            for index in 0..self.active.len() {
                let Some(node) = self.active[index] else { continue };
                let running = self.nodes.get_mut(node);
                if running.is_some_and(|running| std::mem::take(&mut running.enable_changed)) {
                    self.request_update(node);
                }
            }
        }
        self.active.clear();
        self.list_active(self.root);
        for &node in self.active.iter().flatten() {
            if let Some(running) = self.nodes.get_mut(node) {
                running.is_seen = false;
            }
        }
        if let Some(root) = self.nodes.get_mut(self.root) {
            root.is_stopped = false;
        }
        for orphan in std::mem::take(&mut self.orphans) {
            if self.nodes.get(orphan).is_some_and(|running| running.uses == 0) {
                self.nodes.remove(orphan);
            }
        }
        self.needs_update = false;
    }

    fn list_active(&mut self, node: NodeId) {
        let Some(running) = self.nodes.get(node) else { return };
        let (is_ignoring, was_seen, children) = (running.ignores_events, running.is_seen, running.children.clone());
        for child in &children {
            if let Some(running) = self.nodes.get_mut(child.node) {
                if !is_ignoring && !child.ignores_events {
                    running.ignores_events = false;
                } else if !running.is_seen {
                    running.ignores_events = true;
                }
            }
            self.list_active(child.node);
            // It only stands still if it does so for all that have it.
            if !was_seen && let Some(running) = self.nodes.get_mut(child.node) {
                running.is_stopped &= child.is_stopped;
            }
        }
        if was_seen {
            return;
        }
        for child in &children {
            if let Some(running) = self.nodes.get_mut(child.node)
                && (child.follows_parent || running.parent.is_none())
            {
                running.parent = Some(node);
            }
        }
        let index = self.active.len();
        if let Some(running) = self.nodes.get_mut(node) {
            running.is_stopped = true;
            running.is_seen = true;
            running.parent = None;
            running.index = Some(index);
        }
        self.active.push(Some(node));
    }

    /// Sends the events for entering or leaving all states at and below a part.
    pub(super) fn tell_states(&mut self, node: NodeId, enters: bool) {
        let mut left = vec![node];
        while let Some(node) = left.pop() {
            if self.nodes.machine(node).is_some() {
                if enters {
                    self.enter_state(node);
                } else {
                    self.exit_state(node);
                }
                left.extend(self.playing_state(node).filter(|child| self.nodes.get(*child).is_some()));
            } else if let Some(running) = self.nodes.get(node) {
                left.extend(running.children.iter().map(|child| child.node));
            }
        }
    }
}

/// How many transitions a machine can have at once, and its other numbers, for machines of added graphs.
pub(super) fn most_transitions(machine: Option<&Machine>) -> usize {
    const MOST: usize = 32;
    machine.map_or(MOST, |machine| machine.most_transitions)
}
