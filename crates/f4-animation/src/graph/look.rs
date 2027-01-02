//! What a graph plays and which states it is in, as one sees it from outside.

use super::{
    Graph,
    blend::{BlendState, LayersState},
    node::Kind,
    running::{NodeId, State as NodeState},
    transition::{TransitionState, Way},
};

/// The state of an active state machine.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// The name of the state machine.
    pub machine: String,
    /// The number of the state, by which transitions name it.
    pub id: i32,
    /// The name of the state.
    pub name: String,
    /// For how many seconds it has been in this state.
    pub time: f32,
    /// How many transitions are not done yet.
    pub transitions: usize,
}

/// An animation of a skeleton that plays.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayedClip {
    /// What the graph calls it.
    pub name: String,
    /// The path of the animation in the folder of the project, without its extension.
    pub animation: String,
    /// How fast it plays, before it has to keep step with others.
    pub speed: f32,
    /// How much of the pose comes from it, from 0 to 1. Those of additive animations can add up to more.
    pub weight: f32,
    /// How much of the movement of the whole character comes from it.
    pub motion_weight: f32,
    /// Where in the animation it is, in seconds.
    pub time: f32,
}

/// An animation of a mesh that plays, such as that of a door.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayedSequence {
    /// The name of the sequence in the mesh.
    pub name: String,
    /// How much of it counts.
    pub part: f32,
    /// Where in it one is.
    pub place: SequencePlace,
}

/// Where in a sequence one is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SequencePlace {
    /// In seconds since it began, which it does with the step after the graph came to it. Whether it begins again at its
    /// end is known to the mesh.
    Time(f32),
    /// As a part of its length, from 0 to 1.
    Part(f32),
}

/// How much of the pose and of the movement comes from something.
#[derive(Clone, Copy, Debug)]
struct Weights {
    pose: f32,
    motion: f32,
}

impl Weights {
    fn times(self, pose: f32, motion: f32) -> Self {
        Self { pose: self.pose * pose, motion: self.motion * motion }
    }
}

impl Graph {
    /// The states of all active state machines.
    #[must_use]
    pub fn states(&self) -> Vec<State> {
        let active = self.active.iter().flatten();
        active
            .filter_map(|&node| {
                let machine = self.nodes.machine(node)?;
                let definition = self.nodes.get(node)?.home.definition()?;
                Some(State {
                    machine: definition.name.to_string(),
                    id: machine.current,
                    name: self.state_name(node)?,
                    time: machine.time,
                    transitions: machine.transitions.len(),
                })
            })
            .collect()
    }

    /// All animations of skeletons that play now.
    #[must_use]
    pub fn clips(&self) -> Vec<PlayedClip> {
        let mut clips = Vec::new();
        let mut seen = Vec::new();
        let mut left = vec![(self.root, Weights { pose: 1.0, motion: 1.0 })];
        while let Some((node, weights)) = left.pop() {
            if seen.contains(&node) || !self.nodes.is_active(node) {
                continue;
            }
            seen.push(node);
            clips.extend(self.clip(node, weights));
            let mut children = self.weigh_children(node, weights);
            children.reverse();
            left.append(&mut children);
        }
        clips
    }

    fn clip(&self, node: NodeId, weights: Weights) -> Option<PlayedClip> {
        let running = self.nodes.get(node)?;
        let NodeState::Clip(state) = &running.state else { return None };
        let (clip, _) = running.home.clip()?;
        let animation = clip.animation.rsplit_once('.').map_or(&*clip.animation, |(stem, _)| stem);
        Some(PlayedClip {
            name: running.home.definition()?.name.to_string(),
            animation: animation.to_owned(),
            speed: state.settings.speed,
            weight: weights.pose,
            motion_weight: weights.motion,
            time: state.time,
        })
    }

    /// The children of a node that play, with their weights.
    fn weigh_children(&self, node: NodeId, weights: Weights) -> Vec<(NodeId, Weights)> {
        let Some(running) = self.nodes.get(node) else { return Vec::new() };
        let home = &running.home;
        let all_alike = || {
            let children = running.children.iter().map(|child| (child.node, weights));
            children.filter(|(child, _)| self.nodes.get(*child).is_some_and(|child| child.is_generator())).collect()
        };
        match (home.kind(), &running.state) {
            (Some(Kind::Blend(blend)), NodeState::Blend(state)) if blend.finds_pose.is_none() => {
                let weigh = |index: usize, state: &BlendState| {
                    let child = &blend.children[index];
                    let weight = state.played_weight(blend, index)?;
                    Some((home.node(child.generator?), weights.times(weight, weight * child.motion_weight)))
                };
                (0..blend.children.len()).filter_map(|index| weigh(index, state)).collect()
            }
            (Some(Kind::Layers(layers)), NodeState::Layers(LayersState { layers: states })) => {
                let layers = layers.layers.iter().zip(states);
                let weigh = layers.filter_map(|(layer, state)| {
                    let motion = if layer.moves { state.weight } else { 0.0 };
                    Some((home.node(layer.generator?), weights.times(state.weight, motion)))
                });
                weigh.collect()
            }
            (Some(Kind::Bones { children, .. }), _) => {
                let motion = |index| if index == 0 { 1.0 } else { 0.0 };
                let children = children.iter().enumerate();
                children.map(|(index, child)| (home.node(*child), weights.times(1.0, motion(index)))).collect()
            }
            (_, NodeState::Transition(transition)) => weigh_transition(transition, weights).unwrap_or_else(all_alike),
            _ => all_alike(),
        }
    }

    /// All animations of meshes that play now.
    #[must_use]
    pub fn sequences(&self) -> Vec<PlayedSequence> {
        let sequence = |&node: &NodeId| {
            let running = self.nodes.get(node)?;
            let Some(Kind::Sequence(sequence)) = running.home.kind() else { return None };
            let NodeState::Sequence { part, time_part, time } = running.state else { return None };
            let place = if sequence.is_by_part {
                SequencePlace::Part(time_part)
            } else {
                SequencePlace::Time(time.unwrap_or_default())
            };
            Some(PlayedSequence { name: sequence.name.to_string(), part, place })
        };
        self.active.iter().flatten().filter_map(sequence).collect()
    }
}

/// How much there is of both sides of a transition, if it has two.
fn weigh_transition(transition: &TransitionState, weights: Weights) -> Option<Vec<(NodeId, Weights)>> {
    let children = transition.children();
    let [first, second] = children.as_slice() else { return None };
    let (one, other) = match &transition.way {
        Way::Fade(_) => {
            let [pose, motion] = transition.parts();
            (weights.times(pose, motion), weights.times(1.0 - pose, 1.0 - motion))
        }
        // The original takes the first of the two for what it leads away from, whatever it is.
        Way::Through(_) => (weights.times(0.0, 0.0), weights),
    };
    Some(vec![(first.node, one), (second.node, other)])
}
