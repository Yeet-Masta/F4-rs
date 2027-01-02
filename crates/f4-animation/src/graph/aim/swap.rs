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
        self.front = if event == self.left {
            self.front.checked_sub(1).unwrap_or(count - 1)
        } else if event == self.right {
            (self.front + 1) % count
        } else if event == self.reset {
            0
        } else {
            return false;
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

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};

    use super::{
        super::{Around, tests::*},
        *,
    };
    use crate::{mirror::Mirror, pose::Placement};

    /// A body with limbs of two bones each, in the directions.
    fn body(limbs: &[Vec3]) -> Skeleton {
        let mut bones = vec![hanging(None, Vec3::ZERO)];
        for limb in limbs {
            bones.push(hanging(Some(0), *limb));
            bones.push(hanging(Some(bones.len() - 1), *limb));
        }
        Skeleton::of(bones)
    }

    #[test]
    fn a_raised_arm_and_the_way_change_sides() {
        let skeleton = body(&[Vec3::X, -Vec3::X]);
        let across = Quat::from_xyzw(1.0, 0.0, 0.0, 0.0);
        let mirror = Mirror::new(&skeleton, &[0, 3, 4, 1, 2], across);
        let around = Around::default();
        let mut output = at_rest(&skeleton);
        output.pose.bones[1].translation = Vec3::new(1.0, 0.0, 0.5);
        output.pose.weights[2] = 0.0;
        output.motion = Placement { translation: Vec3::new(1.0, 2.0, 0.0), ..Placement::IDENTITY };
        let swap = Swap { is_added: false };
        // Without a mirror nothing happens.
        let plain = output.pose.bones.clone();
        swap.modify(&mut output, &surroundings(&skeleton, &around));
        assert_eq!(output.pose.bones, plain);
        swap.modify(&mut output, &Surroundings { mirror: Some(&mirror), ..surroundings(&skeleton, &around) });
        assert!(output.pose.bones[3].translation.abs_diff_eq(Vec3::new(-1.0, 0.0, 0.5), 1e-6), "{output:?}");
        assert!(output.pose.bones[1].translation.abs_diff_eq(Vec3::X, 1e-6));
        assert!(output.motion.translation.abs_diff_eq(Vec3::new(-1.0, 2.0, 0.0), 1e-6));
        assert_eq!(output.pose.weights, [1.0; 5]);
    }

    #[test]
    fn limbs_take_turns() {
        let skeleton = body(&[Vec3::X, Vec3::Y, Vec3::Z]);
        let [left, right, reset] = [0, 1, 2].map(LocalEvent);
        let mut cycle = LimbCycle {
            limbs: Arc::new([1, 3, 5]),
            left: Some(left),
            right: Some(right),
            reset: Some(reset),
            chains: Vec::new(),
            front: 0,
        };
        cycle.activate(&skeleton);
        let mut places = |event| {
            assert!(cycle.hear(event));
            let mut output = at_rest(&skeleton);
            cycle.modify(&mut output);
            [1, 2, 3, 4, 5, 6].map(|bone| output.pose.bones[bone].translation)
        };
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z];
        assert_eq!(places(right), [z, z, x, x, y, y]);
        assert_eq!(places(right), [y, y, z, z, x, x]);
        assert_eq!(places(right), [x, x, y, y, z, z]);
        assert_eq!(places(left), [y, y, z, z, x, x]);
        assert_eq!(places(reset), [x, x, y, y, z, z]);
        assert!(!cycle.hear(LocalEvent(7)));
    }
}
