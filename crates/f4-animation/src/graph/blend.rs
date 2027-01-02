//! What plays several things at once, or one of several.

mod mix;
mod played;

pub use self::played::Played;
pub(super) use self::{
    mix::{Output, PartialPose, Sum},
    played::Outputs,
};
use super::{
    Graph,
    names::LocalEvent,
    node::{Blend, BlendChild, BlendFlags, Cyclic, Kind, Layer, Layers, Selector},
    ragdoll::Finder,
    running::{Child, Home, NodeId, State},
    sync::{Partner, Point},
    variables::limit,
};
use crate::pose::Pose;

/// The state of a blend that plays.
#[derive(Clone, Debug)]
pub(super) struct BlendState {
    /// Where on the line between the children it is.
    pub place: f32,
    pub children: Vec<BlendedChild>,
    /// Whether the children are on a line, which a cyclic blend around it takes over.
    is_line: bool,
    /// The children by their places on the line.
    order: Vec<usize>,
    /// The two children around the place, and how much there is of the second one.
    interval: [usize; 2],
    part: f32,
    /// What looks for the child that is most like the pose of the ragdoll.
    pub finder: Option<Finder>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct BlendedChild {
    /// How much of it there is, or where on the line it is.
    pub weight: f32,
    is_active: bool,
    /// Whether it began just now.
    is_new: bool,
}

/// The state of layers that play.
#[derive(Clone, Debug)]
pub(super) struct LayersState {
    pub layers: Vec<LayerState>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LayerState {
    /// How much of it there is when it is on.
    pub full_weight: f32,
    pub is_on_at_first: bool,
    /// How much of it there is now.
    pub weight: f32,
    /// How far it is on, from 0 to 1.
    part: f32,
    fading: Option<Fading>,
    /// For how many seconds it has faded.
    faded: f32,
    is_active: bool,
    is_new: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fading {
    In,
    Out,
}

/// The state of a choice between several things.
#[derive(Clone, Debug)]
pub(super) struct SelectorState {
    pub selected: i16,
    current: usize,
    at_first: usize,
    /// Transitions from one choice to another, the newest one last.
    transitions: Vec<NodeId>,
}

/// The state of a blend on a circle that events can freeze.
#[derive(Clone, Debug)]
pub(super) struct CyclicState {
    pub place: f32,
    mode: Mode,
}

/// Whether a cyclic blend follows its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// It takes its place at once.
    Starts,
    Follows,
    Frozen,
    /// It stays as it is, because it is about to end.
    Leaves,
}

/// The places of some children from the lowest to the highest.
fn sort(order: &mut [usize], place: impl Fn(usize) -> f32) {
    // Adding 0 makes a negative 0 a positive one, as the two count as the same.
    order.sort_by(|&one, &other| (place(one) + 0.0).total_cmp(&(place(other) + 0.0)));
}

impl BlendState {
    pub fn new(blend: &Blend) -> Self {
        let child = |weight| BlendedChild { weight, is_active: false, is_new: false };
        Self {
            place: blend.place,
            children: blend.children.iter().map(|of| child(of.weight)).collect(),
            is_line: blend.flags.contains(BlendFlags::IS_LINE),
            order: (0..blend.children.len()).collect(),
            interval: [0; 2],
            part: 0.0,
            finder: blend.finds_pose.as_ref().map(|finds| Finder::new(&finds.finding)),
        }
    }

    pub fn children(&self, blend: &Blend, home: &Home) -> Vec<Child> {
        let keeps_step = blend.flags.contains(BlendFlags::KEEPS_STEP);
        let children = blend.children.iter().zip(&self.children).enumerate().filter(|(_, (_, state))| state.is_active);
        children
            .filter_map(|(index, (child, _))| {
                let node = home.node(child.generator?);
                Some(Child { follows_parent: keeps_step || blend.leader == Some(index), ..Child::new(node) })
            })
            .collect()
    }

    pub fn deactivate(&mut self) {
        self.order.sort_unstable();
        for child in &mut self.children {
            child.is_active = false;
        }
        self.finder.iter_mut().for_each(Finder::end);
    }

    /// How much of a child there is.
    pub fn weight(&self, blend: &Blend, child: usize) -> f32 {
        if self.is_line {
            let [begin, end] = self.interval;
            return match child {
                _ if child == end => self.part,
                _ if child == begin => 1.0 - self.part,
                _ => 0.0,
            };
        }
        let weight = limit(self.children.get(child).map_or(0.0, |child| child.weight), 0.0, 1.0);
        if blend.flags.contains(BlendFlags::IS_SMOOTH) { weight * weight * (3.0 - 2.0 * weight) } else { weight }
    }

    /// How much of a child there is, if it plays.
    pub fn played_weight(&self, blend: &Blend, child: usize) -> Option<f32> {
        let weight = self.weight(blend, child);
        (weight > 0.0 || blend.flags.contains(BlendFlags::KEEPS_ALL)).then_some(weight)
    }

    /// Finds the two children around the place on the line.
    fn find_interval(&mut self, blend: &Blend) {
        let children = &self.children;
        sort(&mut self.order, |child| children[child].weight);
        let order = &self.order;
        let place_of = |index: usize| children[order[index]].weight;
        let count = order.len();
        let Some(last) = count.checked_sub(1) else { return };
        let is_circle = blend.flags.contains(BlendFlags::IS_CIRCLE);
        let (first_place, last_place) = (place_of(0), place_of(last));
        let [low, high] = if is_circle { blend.ends } else { [first_place, last_place] };
        let place = if self.place <= low {
            low
        } else if self.place >= high {
            if is_circle { low } else { high }
        } else {
            self.place
        };
        // The way from the last child over the ends of the circle to the first one.
        let around = (blend.ends[1] - last_place) + (first_place - blend.ends[0]);
        let mut end = (0..count).find(|&index| place < place_of(index)).unwrap_or(count);
        self.part = if end == 0 && is_circle {
            1.0 - (first_place - place) / around
        } else if end == count {
            if is_circle {
                end = 0;
                (place - last_place) / around
            } else {
                end = last;
                1.0
            }
        } else {
            let before = place_of(end.saturating_sub(1));
            (place - before) / (place_of(end) - before)
        };
        self.interval = [order[end.checked_sub(1).unwrap_or(last)], order[end]];
    }

    /// Finds the children that play. Says whether they are others than before.
    fn find_active(&mut self, blend: &Blend) -> bool {
        if self.is_line {
            self.find_interval(blend);
        }
        let mut has_changed = false;
        for index in 0..self.children.len() {
            let weight = self.weight(blend, index);
            let child = &mut self.children[index];
            if blend.flags.contains(BlendFlags::KEEPS_ALL) {
                child.is_active = true;
            } else if blend.leader == Some(index) {
                (child.is_active, child.is_new) = (true, false);
            } else {
                let was_active = std::mem::replace(&mut child.is_active, weight != 0.0);
                child.is_new = !was_active && child.is_active;
                has_changed |= was_active != child.is_active;
            }
        }
        has_changed
    }
}

impl LayersState {
    pub fn new(layers: &Layers) -> Self {
        let layer = |layer: &Layer| LayerState {
            full_weight: layer.weight,
            is_on_at_first: layer.is_on_at_first,
            weight: 0.0,
            part: 0.0,
            fading: None,
            faded: 0.0,
            is_active: false,
            is_new: false,
        };
        Self { layers: layers.layers.iter().map(layer).collect() }
    }

    pub fn children(&self, layers: &Layers, home: &Home) -> Vec<Child> {
        let layers = layers.layers.iter().zip(&self.layers).filter(|(_, state)| state.is_active);
        layers.filter_map(|(layer, _)| Some(Child::new(home.node(layer.generator?)))).collect()
    }

    fn activate(&mut self, leader: Option<usize>) {
        for (index, layer) in self.layers.iter_mut().enumerate() {
            layer.weight = if layer.is_on_at_first { layer.full_weight } else { 0.0 };
            layer.part = f32::from(layer.is_on_at_first);
            (layer.fading, layer.faded) = (None, 0.0);
            layer.is_active = layer.weight > 0.0 || leader == Some(index);
            layer.is_new = layer.is_active;
        }
    }

    /// Changes each layer. Says whether others play than before.
    fn change(&mut self, layers: &Layers, change: impl Fn(&mut LayerState, &Layer)) -> bool {
        let mut has_changed = false;
        for (index, (state, layer)) in self.layers.iter_mut().zip(&layers.layers).enumerate() {
            change(state, layer);
            if layers.leader == Some(index) {
                state.is_new = false;
            } else {
                let was_active = std::mem::replace(&mut state.is_active, state.weight > 0.0);
                state.is_new = !was_active && state.is_active;
                has_changed |= was_active != state.is_active;
            }
        }
        has_changed
    }
}

impl LayerState {
    fn set(&mut self, is_on: bool) {
        self.part = f32::from(is_on);
        self.weight = if is_on { self.full_weight } else { 0.0 };
    }

    fn pass(&mut self, layer: &Layer, seconds: f32) {
        let Some(fading) = self.fading else {
            self.weight = self.full_weight * self.part;
            return;
        };
        self.faded += seconds;
        let whole = if fading == Fading::In { layer.fade_in } else { layer.fade_out };
        if self.faded >= whole {
            self.set(fading == Fading::In);
            (self.fading, self.faded) = (None, 0.0);
        } else {
            let part = self.faded / whole;
            self.part = if fading == Fading::In { part } else { 1.0 - part };
            self.weight = self.part * self.full_weight;
        }
    }

    fn hear(&mut self, layer: &Layer, event: LocalEvent) {
        let is_on = layer.on == Some(event);
        if self.weight > 0.0 {
            let (own, other, fading) = if layer.off == Some(event) {
                (layer.fade_out, layer.fade_in, Fading::Out)
            } else if is_on {
                (layer.fade_in, layer.fade_out, Fading::In)
            } else {
                return;
            };
            if own > 0.0 {
                if other > 0.0 {
                    let turns = self.fading.is_some_and(|before| before != fading);
                    if layer.fades_fully {
                        if self.fading != Some(fading) {
                            self.faded = 0.0;
                        }
                    } else if turns {
                        // It goes back from where it is.
                        self.faded = if fading == Fading::Out { (1.0 - self.part) * own } else { own * self.part };
                    }
                }
                self.fading = Some(fading);
            } else {
                self.set(fading == Fading::In);
            }
        } else if is_on {
            if layer.fade_in > 0.0 {
                (self.faded, self.fading) = (0.0, Some(Fading::In));
            } else {
                self.set(true);
            }
        }
    }
}

impl SelectorState {
    pub fn new(selector: &Selector) -> Self {
        Self { selected: selector.selected, current: 0, at_first: 0, transitions: Vec::new() }
    }

    pub fn children(&self, selector: &Selector, home: &Home) -> Vec<Child> {
        if let Some(&newest) = self.transitions.last() {
            return vec![Child::following(newest)];
        }
        let index = if selector.can_change { self.current } else { self.at_first };
        let generator = selector.generators.get(index).copied().flatten();
        generator.map(|generator| Child::new(home.node(generator))).into_iter().collect()
    }

    fn index(&self, selector: &Selector) -> usize {
        usize::try_from(self.selected).unwrap_or_default().min(selector.generators.len().saturating_sub(1))
    }

    /// The transitions, which nobody needs any more.
    pub fn take_transitions(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.transitions)
    }
}

impl CyclicState {
    pub fn new(cyclic: &Cyclic) -> Self {
        Self { place: cyclic.place, mode: Mode::Starts }
    }
}

/// The weights of things on a circle from 0 to 1 whose places are given in order, for a place on it.
fn weights_on_circle(places: &[f32], place: f32) -> Vec<f32> {
    let mut weights = vec![0.0; places.len()];
    let Some(last) = places.len().checked_sub(1) else { return weights };
    let next = places.iter().position(|&other| place < other).unwrap_or(0);
    let previous = next.checked_sub(1).unwrap_or(last);
    let (start, mut end) = (places[previous], places[next]);
    if end < start {
        end += 1.0;
    }
    let part = limit((place - start) / (end - start), 0.0, 1.0);
    weights[next] = part;
    weights[previous] = 1.0 - part;
    weights
}

impl Graph {
    fn blend_mut(&mut self, node: NodeId) -> Option<&mut BlendState> {
        if let State::Blend(blend) = &mut self.nodes.get_mut(node)?.state { Some(blend) } else { None }
    }

    fn layers_mut(&mut self, node: NodeId) -> Option<&mut LayersState> {
        if let State::Layers(layers) = &mut self.nodes.get_mut(node)?.state { Some(layers) } else { None }
    }

    fn selector_mut(&mut self, node: NodeId) -> Option<&mut SelectorState> {
        if let State::Selector(selector) = &mut self.nodes.get_mut(node)?.state { Some(selector) } else { None }
    }

    fn cyclic_mut(&mut self, node: NodeId) -> Option<&mut CyclicState> {
        if let State::Cyclic(cyclic) = &mut self.nodes.get_mut(node)?.state { Some(cyclic) } else { None }
    }

    pub(super) fn activate_blend(&mut self, node: NodeId, blend: &Blend) {
        let Some(state) = self.blend_mut(node) else { return };
        (state.interval, state.part) = ([0; 2], 0.0);
        for child in &mut state.children {
            (child.is_active, child.is_new) = (false, false);
            if blend.finds_pose.is_some() {
                child.weight = 0.0;
            }
        }
        if let Some(mut finder) = state.finder.take() {
            finder.begin(self.bodies.as_ref(), || self.first_poses(node, blend));
            if let Some(state) = self.blend_mut(node) {
                state.finder = Some(finder);
            }
            self.find_pose(node, blend, 0.0);
        }
        let Some(state) = self.blend_mut(node) else { return };
        if state.find_active(blend) {
            self.request_update(node);
        }
    }

    pub(super) fn update_blend(&mut self, node: NodeId, blend: &Blend, seconds: f32) {
        let Some(running) = self.nodes.get_mut(node) else { return };
        running.sync.pass(seconds);
        self.find_pose(node, blend, seconds);
        if self.blend_mut(node).is_some_and(|state| state.find_active(blend)) {
            self.request_update(node);
        }
    }

    pub(super) fn event_in_blend(&mut self, node: NodeId, blend: &Blend, event: LocalEvent) {
        let Some(finder) = self.blend_mut(node).and_then(|state| state.finder.as_mut()) else { return };
        if let Some(events) = &blend.finds_pose {
            if events.play == Some(event) {
                finder.is_looking = false;
            } else if events.find == Some(event) {
                finder.look_again();
            }
        }
    }

    /// Lets a blend look for the child that is most like the ragdoll.
    fn find_pose(&mut self, node: NodeId, blend: &Blend, seconds: f32) {
        let Some(finds) = &blend.finds_pose else { return };
        let Some(State::Blend(state)) = self.nodes.get_mut(node).map(|running| &mut running.state) else { return };
        if let Some(finder) = &mut state.finder {
            let weights = state.children.iter_mut().map(|child| &mut child.weight);
            finder.look(&finds.finding, self.bodies.as_ref(), seconds, weights);
        }
    }

    /// The poses with which the children of a blend would begin. Each is tried out in a copy of the graph.
    fn first_poses(&self, node: NodeId, blend: &Blend) -> Vec<Pose> {
        let Some(home) = self.home(node) else { return Vec::new() };
        let rest = self.body.skeleton.rest_pose();
        let pose = |child: &BlendChild| {
            let Some(child) = child.generator else { return rest.clone() };
            let mut copy = self.clone();
            copy.root = home.node(child);
            copy.hold(copy.root, true);
            copy.update_active();
            copy.sync_all();
            copy.play(0.0).pose
        };
        blend.children.iter().map(pose).collect()
    }

    /// The children of a node that can keep step: first those that played before, and then new ones.
    fn partners(&mut self, node: NodeId, children: &[(NodeId, f32, bool)], has_leader: bool) -> Vec<Partner<NodeId>> {
        let (mut old, mut new) = (Vec::new(), Vec::new());
        let (mut is_cyclic, mut is_additive) = (true, true);
        for &(key, weight, is_new) in children {
            let Some(sync) = self.nodes.get(key).map(|child| child.sync) else { continue };
            is_cyclic &= sync.is_cyclic;
            is_additive &= sync.is_additive;
            if sync.duration != 0.0 {
                let weight = if sync.is_additive && !has_leader { 0.0 } else { weight };
                if is_new { &mut new } else { &mut old }.push(Partner { key, sync, weight, is_new });
            }
        }
        if let Some(running) = self.nodes.get_mut(node) {
            (running.sync.is_cyclic, running.sync.is_additive) = (is_cyclic, is_additive);
        }
        old.append(&mut new);
        old
    }

    fn keep_no_step(&mut self, node: NodeId) {
        if let Some(running) = self.nodes.get_mut(node) {
            running.sync.give_up();
            running.sync.time = 0.0;
        }
    }

    /// Lets all children stand still while a blend looks for one of them.
    fn wait_in_blend(&mut self, node: NodeId, blend: &Blend, home: Home) {
        self.keep_no_step(node);
        let Some(state) = self.blend_mut(node) else { return };
        let active: Vec<_> = state.children.iter().map(|child| child.is_active).collect();
        let is_active = |index: usize| active.get(index).is_some_and(|active| *active);
        let beginning = state.finder.as_mut().and_then(|finder| finder.take_beginning(is_active));
        for (index, child) in blend.children.iter().enumerate().filter(|(index, _)| is_active(*index)) {
            let Some(child) = child.generator.map(|child| home.node(child)) else { continue };
            if let Some(running) = self.nodes.get_mut(child) {
                running.sync.give_up();
                running.sync.speed = 0.0;
            }
            if beginning == Some(index) {
                self.set_time_of(child, 0.0);
            }
        }
    }

    pub(super) fn sync_blend(&mut self, node: NodeId, blend: &Blend) {
        let Some(home) = self.home(node) else { return };
        let Some(state) = self.blend_mut(node) else { return };
        if state.finder.as_ref().is_some_and(|finder| finder.is_looking) {
            self.wait_in_blend(node, blend, home);
            return;
        }
        let mut children = Vec::new();
        for (index, child) in blend.children.iter().enumerate() {
            let weight = match blend.leader {
                Some(leader) => f32::from(leader == index),
                None => state.weight(blend, index),
            };
            let Some(playing) = state.children.get_mut(index).filter(|playing| playing.is_active) else { continue };
            let Some(generator) = child.generator.map(|generator| home.node(generator)) else { continue };
            children.push((index, generator, weight, playing.is_new));
        }
        let listed: Vec<_> = children.iter().map(|&(_, child, weight, is_new)| (child, weight, is_new)).collect();
        let partners = self.partners(node, &listed, blend.leader.is_some());
        // What has no length yet stays new.
        for &(index, child, ..) in &children {
            if partners.iter().any(|partner| partner.key == child)
                && let Some(playing) = self.blend_mut(node).and_then(|state| state.children.get_mut(index))
            {
                playing.is_new = false;
            }
        }
        if !blend.flags.contains(BlendFlags::KEEPS_STEP) {
            self.keep_no_step(node);
            return;
        }
        self.keep_step(node, partners);
        let leader = children.iter().find(|(index, ..)| blend.leader == Some(*index)).map(|&(_, child, ..)| child);
        if let Some(leader) = leader.and_then(|leader| self.nodes.get(leader)).map(|leader| leader.sync)
            && let Some(running) = self.nodes.get_mut(node)
            && running.sync.points().len() != leader.points().len()
        {
            for point in leader.points() {
                running.sync.add_point(Point { time: point.time / leader.speed, ..*point });
            }
        }
    }

    pub(super) fn activate_layers(&mut self, node: NodeId, layers: &Layers) {
        if let Some(state) = self.layers_mut(node) {
            state.activate(layers.leader);
        }
    }

    pub(super) fn update_layers(&mut self, node: NodeId, layers: &Layers, seconds: f32) {
        let Some(state) = self.layers_mut(node) else { return };
        if state.change(layers, |state, layer| state.pass(layer, seconds)) {
            self.request_update(node);
        }
    }

    pub(super) fn event_in_layers(&mut self, node: NodeId, layers: &Layers, event: LocalEvent) {
        let Some(state) = self.layers_mut(node) else { return };
        if state.change(layers, |state, layer| state.hear(layer, event)) {
            self.request_update(node);
        }
    }

    pub(super) fn sync_layers(&mut self, node: NodeId, layers: &Layers) {
        let Some(home) = self.home(node) else { return };
        let Some(state) = self.layers_mut(node) else { return };
        let mut children = Vec::new();
        for (index, (playing, layer)) in state.layers.iter().zip(&layers.layers).enumerate() {
            let weight = layers.leader.map_or(playing.weight, |leader| f32::from(leader == index));
            if let Some(generator) = layer.generator.filter(|_| playing.is_active) {
                children.push((index, home.node(generator), weight, playing.is_new));
            }
        }
        let listed: Vec<_> = children.iter().map(|&(_, child, weight, is_new)| (child, weight, is_new)).collect();
        let partners = self.partners(node, &listed, layers.leader.is_some());
        for &(index, child, ..) in &children {
            if partners.iter().any(|partner| partner.key == child)
                && let Some(playing) = self.layers_mut(node).and_then(|state| state.layers.get_mut(index))
            {
                playing.is_new = false;
            }
        }
        if layers.keeps_step {
            self.keep_step(node, partners);
        } else {
            self.keep_no_step(node);
        }
    }

    pub(super) fn activate_selector(&mut self, node: NodeId, selector: &Selector) {
        if let Some(state) = self.selector_mut(node) {
            state.current = state.index(selector);
            state.at_first = state.current;
        }
    }

    pub(super) fn update_selector(&mut self, node: NodeId, selector: &Selector) {
        let Some(home) = self.home(node) else { return };
        let Some(state) = self.selector_mut(node) else { return };
        for (index, effect) in state.transitions.clone().into_iter().enumerate().rev() {
            let goes_on = self.nodes.transition(effect).is_some_and(|transition| !transition.is_done());
            if goes_on && self.nodes.is_active(effect) {
                continue;
            }
            if let Some(state) = self.selector_mut(node) {
                state.transitions.remove(index);
            }
            self.release(effect);
            self.request_update(node);
        }
        let Some(state) = self.selector_mut(node) else { return };
        let before = state.current;
        if selector.can_change {
            state.current = state.index(selector);
        }
        if state.current == before {
            return;
        }
        let generator = |index: usize| selector.generators.get(index).copied().flatten().map(|local| home.node(local));
        let from = state.transitions.last().copied().or_else(|| generator(before));
        let to = generator(state.current);
        if let Some(effect) = selector.effect
            && let Some(effect) = self.copy_transition(home.node(effect), from, to)
            && let Some(state) = self.selector_mut(node)
        {
            state.transitions.push(effect);
        }
        self.request_update(node);
    }

    /// What a selector keeps step with.
    pub(super) fn selected_in(&mut self, node: NodeId, selector: &Selector) -> Option<NodeId> {
        let home = self.home(node)?;
        let state = self.selector_mut(node)?;
        let generator = selector.generators.get(state.current).copied().flatten();
        state.transitions.last().copied().or_else(|| generator.map(|generator| home.node(generator)))
    }

    /// The blend that a cyclic blend changes.
    fn blend_of(home: &Home, cyclic: &Cyclic) -> Option<(NodeId, Home)> {
        let blend = home.beside(cyclic.blend?);
        let node = home.node(cyclic.blend?);
        matches!(blend.kind(), Some(Kind::Blend(_))).then_some((node, blend))
    }

    pub(super) fn activate_cyclic(&mut self, node: NodeId, cyclic: &Cyclic) {
        if let Some(state) = self.cyclic_mut(node) {
            state.mode = Mode::Starts;
        }
        let Some((blend, _)) = self.home(node).and_then(|home| Self::blend_of(&home, cyclic)) else { return };
        self.prepare(blend);
        if let Some(blend) = self.blend_mut(blend) {
            blend.is_line = false;
        }
    }

    pub(super) fn update_cyclic(&mut self, node: NodeId, cyclic: &Cyclic, seconds: f32) {
        /// How much of something on the circle can come or go in a second.
        const FASTEST: f32 = 3.0;
        let Some((blend_node, home)) = self.home(node).and_then(|home| Self::blend_of(&home, cyclic)) else { return };
        let Some(Kind::Blend(blend)) = home.kind() else { return };
        let Some(&mut CyclicState { place, mode }) = self.cyclic_mut(node) else { return };
        if !matches!(mode, Mode::Starts | Mode::Follows) {
            return;
        }
        let mut order: Vec<_> = (0..blend.children.len()).collect();
        let place_of = |child: usize| blend.children[child].weight;
        sort(&mut order, place_of);
        let places: Vec<_> = order.iter().map(|&child| place_of(child)).collect();
        let wanted = weights_on_circle(&places, place);
        let Some(state) = self.blend_mut(blend_node) else { return };
        for (&child, wanted) in order.iter().zip(wanted) {
            let weight = &mut state.children[child].weight;
            *weight = match mode {
                Mode::Starts => wanted,
                _ if *weight < wanted => (*weight + FASTEST * seconds).min(wanted),
                _ => (*weight - FASTEST * seconds).max(wanted),
            };
        }
        if mode != Mode::Starts {
            let total: f32 = order.iter().map(|&child| state.children[child].weight).sum();
            if total > 0.0 {
                let scale = 1.0 / total;
                for child in &mut state.children {
                    child.weight *= scale;
                }
            }
        } else if let Some(state) = self.cyclic_mut(node) {
            state.mode = Mode::Follows;
        }
        self.update_blend(blend_node, blend, seconds);
    }

    pub(super) fn event_in_cyclic(&mut self, node: NodeId, cyclic: &Cyclic, event: LocalEvent) {
        let Some(state) = self.cyclic_mut(node) else { return };
        let event = Some(event);
        state.mode = match state.mode {
            Mode::Frozen if event == cyclic.cross => Mode::Follows,
            Mode::Leaves if event == cyclic.back => Mode::Follows,
            Mode::Starts | Mode::Follows if event == cyclic.freeze => Mode::Frozen,
            _ if event == cyclic.out => Mode::Leaves,
            Mode::Starts | Mode::Follows | Mode::Frozen | Mode::Leaves => return,
        };
        self.response.has_changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::node::{BlendChild, Mask},
        *,
    };

    #[test]
    fn places_on_a_circle_are_between_two() {
        let places = [0.0, 0.25, 0.5, 0.75];
        assert_eq!(weights_on_circle(&places, 0.125), [0.5, 0.5, 0.0, 0.0]);
        assert_eq!(weights_on_circle(&places, 0.9375), [0.75, 0.0, 0.0, 0.25]);
        assert_eq!(weights_on_circle(&places, 0.5), [0.0, 0.0, 1.0, 0.0]);
        assert!(weights_on_circle(&[], 0.5).is_empty());
    }

    #[test]
    fn smooth_weights_are_slow_at_both_ends() {
        let child = |weight| BlendChild { generator: None, weight, motion_weight: 1.0, mask: Mask::default() };
        let mut blend = Blend {
            children: [child(0.25), child(2.0)].into(),
            place: 0.0,
            ends: [0.0; 2],
            leader: None,
            flags: BlendFlags::empty(),
            finds_pose: None,
        };
        let weights = |blend: &Blend| [0, 1].map(|child| BlendState::new(blend).weight(blend, child));
        assert_eq!(weights(&blend), [0.25, 1.0]);
        blend.flags = BlendFlags::IS_SMOOTH;
        assert_eq!(weights(&blend), [0.15625, 1.0]);
    }

    fn layer(fade_in: f32, fade_out: f32, fades_fully: bool) -> (Layer, LayerState) {
        let layer = Layer {
            generator: None,
            weight: 0.5,
            mask: Mask::default(),
            fade_in,
            fade_out,
            on: Some(LocalEvent(1)),
            off: Some(LocalEvent(2)),
            is_on_at_first: false,
            moves: true,
            fades_fully,
        };
        let layers = Layers { layers: [layer.clone()].into(), leader: None, keeps_step: false };
        (layer, LayersState::new(&layers).layers[0])
    }

    #[test]
    fn layers_fade_in_and_turn_round_where_they_are() {
        let (layer, mut state) = layer(1.0, 2.0, false);
        state.hear(&layer, LocalEvent(1));
        state.pass(&layer, 0.25);
        assert_eq!(state.weight, 0.125);
        state.hear(&layer, LocalEvent(2));
        state.pass(&layer, 0.0);
        assert_eq!(state.weight, 0.125);
        state.pass(&layer, 0.25);
        assert_eq!(state.weight, 0.0625);
        state.pass(&layer, 0.25);
        assert_eq!((state.weight, state.fading), (0.0, None));
    }

    #[test]
    fn layers_without_fades_are_on_or_off() {
        let (layer, mut state) = layer(0.0, 0.0, true);
        state.hear(&layer, LocalEvent(1));
        assert_eq!(state.weight, 0.5);
        state.hear(&layer, LocalEvent(3));
        assert_eq!(state.weight, 0.5);
        state.hear(&layer, LocalEvent(2));
        assert_eq!(state.weight, 0.0);
    }
}
