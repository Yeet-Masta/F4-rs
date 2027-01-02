//! Modifiers that let bones change places: left with right, or the arms of a robot with each other.

use std::sync::Arc;

use f4_formats::Result;

use super::{Surroundings, bone, bone_list};
use crate::{
    graph::{blend::Output, names::LocalEvent},
    members::Members,
    mirror::Mirrored,
    skeleton::Skeleton,
};

/// Swaps left and right of everything that played, and of the way of the character.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Swap {
    /// Whether what played is to be added to something else.
    is_added: bool,
}

/// Lets limbs take the poses of each other in turns. Events say which limb is in front.
#[derive(Clone, Debug)]
pub(in super::super) struct LimbCycle {
    /// The first bone of each limb.
    pub(super) limbs: Arc<[i16]>,
    left: Option<LocalEvent>,
    right: Option<LocalEvent>,
    reset: Option<LocalEvent>,
    /// The bones of each limb, which are alike.
    chains: Vec<Vec<usize>>,
    /// The limb that has the pose of the first one.
    front: usize,
}

impl Swap {
    pub(super) fn read(members: Members) -> Result<Self> {
        Ok(Self { is_added: members.flag("isAdditive")? })
    }

    pub(super) fn modify(self, output: &mut Output, surroundings: &Surroundings) {
        let Some(mirror) = surroundings.mirror else { return };
        output.complete(surroundings.skeleton);
        let kind = if self.is_added { Mirrored::Additions } else { Mirrored::Places };
        let before = output.pose.clone();
        for (bone, (place, weight)) in before.bones.iter().zip(&before.weights).enumerate() {
            let Some(partner) = mirror.partner(bone) else { continue };
            // Unlike for a clip that is mirrored, the axes are those of the bone that it comes from.
            output.pose.bones[partner] = mirror.place(place, bone, kind);
            output.pose.weights[partner] = *weight;
        }
        output.motion = mirror.motion(&output.motion);
    }
}

impl LimbCycle {
    pub(super) fn read(members: Members, event: impl Fn(&str) -> Result<Option<LocalEvent>>) -> Result<Self> {
        Ok(Self {
            limbs: bone_list(members, "limbBoneIndexA")?,
            left: event("EventCycleLeft")?,
            right: event("EventCycleRight")?,
            reset: event("EventCycleReset")?,
            chains: Vec::new(),
            front: 0,
        })
    }

    pub(super) fn activate(&mut self, skeleton: &Skeleton) {
        let chain = |first: &i16| {
            let first = bone(*first).filter(|first| *first < skeleton.bones().len());
            first.map_or_else(Vec::new, |first| [first].into_iter().chain(skeleton.descendants(first)).collect())
        };
        self.chains = self.limbs.iter().map(chain).collect();
    }

    /// Says whether another limb is in front now, or would be with more of them.
    pub(super) fn hear(&mut self, event: LocalEvent) -> bool {
        let count = self.limbs.len();
        if count <= 1 {
            return false;
        }
        let event = Some(event);
        self.front = match () {
            () if event == self.left => self.front.checked_sub(1).unwrap_or(count - 1),
            () if event == self.right => (self.front + 1) % count,
            () if event == self.reset => 0,
            () => return false,
        };
        true
    }

    pub(super) fn modify(&self, output: &mut Output) {
        if self.front == 0 {
            return;
        }
        let before = output.pose.bones.clone();
        let count = self.chains.len();
        for (index, from) in self.chains.iter().enumerate() {
            for (&to, &from) in self.chains[(self.front + index) % count].iter().zip(from) {
                output.pose.bones[to] = before[from];
            }
        }
    }
}
