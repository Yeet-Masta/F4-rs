//! The pose and the movement that come out of a graph, worked out from the leaves to the root.

use std::{collections::HashMap, sync::Arc};

use super::{
    BlendState, LayersState,
    mix::{Output, Part, PartialPose},
};
use crate::{
    animation::Layer,
    graph::{
        Event, Graph,
        feet::Controls,
        node::{Blend, BlendFlags, Kind, Layers, Mask},
        project::{Body, Properties},
        ragdoll::RagdollControls,
        running::{Home, NodeId, Part as RunningPart, Running, State},
        transition::{TransitionState, Way},
    },
    pose::{Placement, Pose},
};

/// What came out of a graph in a step.
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    /// The events that came since the last step.
    pub events: Vec<Event>,
    /// How the whole character moved in this step, seen from where it was before.
    pub motion: Placement,
    /// Where the bones of the project's [skeleton](super::super::Project::skeleton) are, each in the space of its parent.
    pub pose: Pose,
    /// What [`Feet`](super::super::Feet) and [`Hands`](super::super::Hands) do with the pose.
    pub(in super::super) controls: Controls,
}

impl Played {
    /// What the graph says about the ragdoll of the character. There is nothing for one without a ragdoll.
    pub fn ragdoll(&self) -> Option<&RagdollControls> {
        self.controls.ragdoll.as_deref()
    }
}

/// What the nodes play that others still need.
#[derive(Debug, Default)]
pub(in super::super) struct Outputs(HashMap<NodeId, Waiting>);

#[derive(Debug)]
struct Waiting {
    output: Output,
    /// How many others need it.
    uses: usize,
}

impl Outputs {
    fn get(&self, node: NodeId) -> Option<&Output> {
        self.0.get(&node).map(|waiting| &waiting.output)
    }

    /// What a node plays, for modifiers to change it.
    pub fn get_mut(&mut self, node: NodeId) -> Option<&mut Output> {
        self.0.get_mut(&node).map(|waiting| &mut waiting.output)
    }

    /// Takes what a node plays. The last one that needs it gets it without a copy.
    fn take(&mut self, node: NodeId) -> Option<Output> {
        let waiting = self.0.get_mut(&node)?;
        if waiting.uses > 1 {
            waiting.uses -= 1;
            return Some(waiting.output.clone());
        }
        self.0.remove(&node).map(|waiting| waiting.output)
    }
}

impl Graph {
    /// Lets time pass like [`step`](Self::step), and says what the bones and the whole character do.
    pub fn play(&mut self, seconds: f32) -> Played {
        let mut outputs = Outputs::default();
        let events = self.step_with(seconds, Some(&mut outputs));
        let rest = self.body.skeleton.rest_pose();
        let Some(Output { motion, mut pose, controls, .. }) = outputs.take(self.root) else {
            return Played { events, motion: Placement::IDENTITY, pose: rest, controls: Controls::default() };
        };
        pose.fill(&rest);
        for bone in &mut pose.bones {
            bone.rotation = bone.rotation.normalize();
        }
        Played { events, motion, pose: Pose { bones: pose.bones }, controls }
    }

    /// Works out what a node plays after its children.
    pub(in super::super) fn play_node(&mut self, node: NodeId, outputs: &mut Outputs) {
        self.rise_in_fade(node, outputs);
        if let Some(running) = self.nodes.get(node) {
            let output = self.output(running, outputs);
            outputs.0.insert(node, Waiting { output, uses: running.uses });
        }
    }

    /// Lets a fade begin where the actor lies, if it leads from joints that pull a ragdoll to bodies that follow. Nothing
    /// pulls them any more then.
    fn rise_in_fade(&mut self, node: NodeId, outputs: &mut Outputs) {
        let Some(transition) = self.nodes.transition_mut(node) else { return };
        let (children, Way::Fade(fade)) = (transition.children(), &mut transition.way) else { return };
        let mut children = children.iter().map(|child| child.node);
        let (Some(to), Some(from)) = (children.next(), children.next()) else { return };
        let parts = |node| outputs.get(node)?.controls.ragdoll.as_ref().map(|controls| controls.parts());
        let [follows, pulls] = parts(from).unwrap_or_default();
        let [will_follow, _] = parts(to).unwrap_or_default();
        if pulls <= 0.0 || follows > 0.0 || will_follow <= 0.0 {
            return;
        }
        let Some(from) = outputs.get_mut(from) else { return };
        if let Some(controls) = &mut from.controls.ragdoll {
            Arc::make_mut(controls).powered = None;
        }
        if let Some(pose) = fade.lying().or_else(|| self.bodies.as_ref().map(|bodies| &bodies.actor)) {
            from.pose.bones.clone_from(&pose.bones);
        }
        fade.gets_up();
    }

    /// What a node plays, for which its children are used up.
    fn output(&self, running: &Running, outputs: &mut Outputs) -> Output {
        let Body { skeleton, .. } = &*self.body;
        let count = skeleton.bones().len();
        let home = &running.home;
        let output = match (home.kind(), &running.state) {
            (_, State::Clip(state)) => home.clip().map(|(clip, source)| state.output(clip, source, &self.body)),
            (Some(Kind::Rest), _) => Some(Output::still(PartialPose::whole(skeleton.rest_pose(), Layer::Replaces))),
            (Some(Kind::Blend(blend)), State::Blend(state)) => {
                let parts = self.parts_of_blend(home, blend, state, outputs);
                let has_all_bones = blend.flags.contains(BlendFlags::HAS_ALL_BONES);
                Some(Output::blend(parts, &skeleton.rest_pose(), has_all_bones))
            }
            (Some(Kind::Layers(layers)), State::Layers(state)) => {
                Some(Output::layers(self.parts_of_layers(home, layers, state, outputs), count))
            }
            (Some(Kind::Bones { children, masks }), _) => {
                let mut children = children.iter().map(|child| outputs.take(home.node(*child)));
                let mut output = children.next().flatten();
                for (child, mask) in children.zip(masks) {
                    if let (Some(output), Some(child)) = (&mut output, child) {
                        output.take_bones(&child.pose, self.weights_of(home, mask));
                    }
                }
                output
            }
            (Some(Kind::Offset { child: Some(child), .. }), State::Offset(offset)) => {
                let mut output = outputs.take(home.node(*child));
                output.iter_mut().for_each(|output| offset.apply(output));
                output
            }
            (_, State::Transition(transition)) => output_of_transition(transition, outputs),
            // The others play what is in them. Some have only modifiers besides, which play nothing.
            _ => running.children.iter().find_map(|child| outputs.take(child.node)),
        };
        // An animation of a mesh, for example, moves no bones.
        output.unwrap_or_else(|| Output::still(PartialPose::missing(count)))
    }

    fn parts_of_blend<'a>(
        &'a self,
        home: &Home,
        blend: &'a Blend,
        state: &BlendState,
        outputs: &mut Outputs,
    ) -> Vec<Part<'a>> {
        let children = blend.children.iter().zip(&state.children).enumerate();
        let parts = children.filter(|(_, (_, state))| state.is_active).filter_map(|(index, (child, _))| {
            Some(Part {
                output: outputs.take(home.node(child.generator?))?,
                weight: state.weight(blend, index),
                motion_weight: child.motion_weight,
                mask: self.weights_of(home, &child.mask),
            })
        });
        parts.collect()
    }

    fn parts_of_layers<'a>(
        &'a self,
        home: &Home,
        layers: &'a Layers,
        state: &LayersState,
        outputs: &mut Outputs,
    ) -> Vec<Part<'a>> {
        let layers = layers.layers.iter().zip(&state.layers);
        let parts = layers.filter(|(_, state)| state.is_active).filter_map(|(layer, state)| {
            Some(Part {
                output: outputs.take(home.node(layer.generator?))?,
                weight: state.weight,
                motion_weight: f32::from(layer.moves),
                mask: self.weights_of(home, &layer.mask),
            })
        });
        parts.collect()
    }

    /// The weights of bones that a mask has for this character.
    fn weights_of<'a>(&'a self, home: &Home, mask: &'a Mask) -> &'a [f32] {
        mask.weights(self.parts.get(home.part), &self.properties)
    }
}

impl Mask {
    /// The weights that it stands for in a part of a graph.
    pub fn weights<'a>(&'a self, part: Option<&RunningPart>, properties: &'a Properties) -> &'a [f32] {
        let value = self.property.and_then(|property| part?.property(property));
        let weights: Option<&Arc<[f32]>> = match value {
            Some(value) => properties.weights(value),
            None => self.own.as_ref(),
        };
        weights.map_or(&[], |weights| weights)
    }
}

fn output_of_transition(transition: &TransitionState, outputs: &mut Outputs) -> Option<Output> {
    let children = transition.children();
    let mut children = children.iter().map(|child| outputs.take(child.node));
    let (first, second) = (children.next().flatten()?, children.next().flatten());
    match (&transition.way, second) {
        (Way::Fade(_), Some(from)) => {
            let [part, motion_part] = transition.parts();
            Some(from.fade(&first, part, motion_part))
        }
        (Way::Through(through), Some(second)) if !through.plays_alone() => {
            let part = transition.part_between(through);
            Some(first.fade(&second, part, part))
        }
        (Way::Fade(_) | Way::Through(_), _) => Some(first),
    }
}
