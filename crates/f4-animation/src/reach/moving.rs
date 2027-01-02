//! A pose whose bones are moved one after the other.

use crate::{
    pose::{Placement, Pose},
    skeleton::Skeleton,
};

/// A pose that is changed bone by bone, and asked for in the space of the parents or of the model in between.
///
/// Only what is asked for is worked out, and only once as long as it stays true.
///
/// Bones are places in [`Skeleton::bones`].
///
/// # Panics
///
/// All methods that take a bone panic if the skeleton does not have it, see [`Self::has`].
#[derive(Clone, Debug)]
pub struct MovingPose<'a> {
    skeleton: &'a Skeleton,
    bones: Vec<MovingBone>,
}

/// Where a bone is, in both spaces. One of them can be out of date.
#[derive(Clone, Copy, Debug)]
struct MovingBone {
    in_parent: Placement,
    in_model: Placement,
    known: Known,
}

/// Which of the two placements of a bone are true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Known {
    InParent,
    InModel,
    Both,
}

/// What the bones that hang from another one do when that is moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Children {
    /// They move with it, as a hand does with the arm.
    Follow,
    /// They stay where they are in the model.
    Stay,
}

impl<'a> MovingPose<'a> {
    /// A pose whose bones are in the space of their parents, as animations give it.
    ///
    /// Bones that the pose lacks are at rest, and what it has beyond those of the skeleton is left out.
    pub fn new(skeleton: &'a Skeleton, pose: &Pose) -> Self {
        Self::with(skeleton, pose, Known::InParent)
    }

    /// The same for a pose whose bones are in the space of the model. Bones that it lacks are at rest beside their
    /// parents.
    pub fn from_model(skeleton: &'a Skeleton, pose: &Pose) -> Self {
        Self::with(skeleton, pose, Known::InModel)
    }

    fn with(skeleton: &'a Skeleton, pose: &Pose, known: Known) -> Self {
        let bones = skeleton.bones().iter().enumerate().map(|(index, bone)| match pose.bones.get(index) {
            Some(&place) => MovingBone { in_parent: place, in_model: place, known },
            None => MovingBone { in_parent: bone.rest, in_model: bone.rest, known: Known::InParent },
        });
        Self { skeleton, bones: bones.collect() }
    }

    /// The skeleton that it is a pose of.
    pub fn skeleton(&self) -> &'a Skeleton {
        self.skeleton
    }

    /// Whether the skeleton has such a bone.
    pub fn has(&self, bone: usize) -> bool {
        bone < self.bones.len()
    }

    /// Where a bone is in the space of its parent.
    pub fn in_parent(&mut self, bone: usize) -> Placement {
        if self.bones[bone].known == Known::InModel {
            let parent = self.parent(bone).map(|parent| self.in_model(parent));
            let moved = &mut self.bones[bone];
            moved.in_parent = parent.map_or(moved.in_model, |parent| parent.inverse() * moved.in_model);
            moved.known = Known::Both;
        }
        self.bones[bone].in_parent
    }

    /// Where a bone is in the space of the model.
    pub fn in_model(&mut self, bone: usize) -> Placement {
        if self.bones[bone].known == Known::InParent {
            let parent = self.parent(bone).map(|parent| self.in_model(parent));
            let moved = &mut self.bones[bone];
            moved.in_model = parent.map_or(moved.in_parent, |parent| parent * moved.in_parent);
            moved.known = Known::Both;
        }
        self.bones[bone].in_model
    }

    /// Moves a bone in the space of its parent. All that hangs from it follows.
    pub fn set_in_parent(&mut self, bone: usize, place: Placement) {
        self.let_children_follow(bone);
        let moved = &mut self.bones[bone];
        moved.in_parent = place;
        moved.known = Known::InParent;
    }

    /// Moves a bone in the space of the model.
    pub fn set_in_model(&mut self, bone: usize, place: Placement, children: Children) {
        match children {
            Children::Follow => self.let_children_follow(bone),
            Children::Stay => self.let_children_stay(bone),
        }
        let moved = &mut self.bones[bone];
        moved.in_model = place;
        moved.known = Known::InModel;
    }

    /// The pose with each bone in the space of its parent.
    pub fn into_pose(mut self) -> Pose {
        Pose { bones: (0..self.bones.len()).map(|bone| self.in_parent(bone)).collect() }
    }

    /// The pose with each bone in the space of the model.
    pub fn into_model(mut self) -> Pose {
        Pose { bones: (0..self.bones.len()).map(|bone| self.in_model(bone)).collect() }
    }

    fn parent(&self, bone: usize) -> Option<usize> {
        self.skeleton.bones()[bone].parent
    }

    /// Before a bone is moved: all below it keep their place beside their parents.
    fn let_children_follow(&mut self, bone: usize) {
        let below = self.skeleton.descendants(bone);
        for &below in &below {
            self.in_parent(below);
        }
        // Only now, as the places beside the parents follow from those in the model.
        for below in below {
            self.bones[below].known = Known::InParent;
        }
    }

    /// Before a bone is moved: its children keep their place in the model.
    fn let_children_stay(&mut self, bone: usize) {
        for child in bone + 1..self.bones.len() {
            if self.parent(child) == Some(bone) {
                self.in_model(child);
                self.bones[child].known = Known::InModel;
            }
        }
    }
}

impl Pose {
    /// The bones of a model in the space around it, if the model is at `place`: in the world, for example.
    ///
    /// With [`Placement::inverse`] this leads back from the world to the model, and [`MovingPose::from_model`] from
    /// there to the parents of the bones.
    #[must_use]
    pub fn at(&self, place: &Placement) -> Self {
        Self { bones: self.bones.iter().map(|&bone| *place * bone).collect() }
    }
}

impl Skeleton {
    /// All bones that hang from one, directly or not, in the order of the skeleton. None for a bone that there is not.
    pub fn descendants(&self, bone: usize) -> Vec<usize> {
        let mut hangs = vec![false; self.bones().len()];
        let mut descendants = vec![];
        // Parents come first.
        for (index, other) in self.bones().iter().enumerate().skip(bone + 1) {
            if other.parent.is_some_and(|parent| parent == bone || hangs[parent]) {
                hangs[index] = true;
                descendants.push(index);
            }
        }
        descendants
    }

    /// The bones that one hangs from: its parent, then the parent of that, and so on.
    pub fn ancestors(&self, bone: usize) -> impl Iterator<Item = usize> {
        let parent = |bone: usize| self.bones().get(bone)?.parent;
        std::iter::successors(parent(bone), move |&bone| parent(bone))
    }

    /// The bones on the way down from one bone to another, with both. None if the second does not hang from the first.
    pub fn chain(&self, start: usize, end: usize) -> Option<Vec<usize>> {
        if start == end {
            return (end < self.bones().len()).then(|| vec![end]);
        }
        let mut chain = vec![end];
        for bone in self.ancestors(end) {
            chain.push(bone);
            if bone == start {
                chain.reverse();
                return Some(chain);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use f4_core::name::Name;
    use glam::{Quat, Vec3};

    use super::{Children, MovingPose};
    use crate::{
        pose::Placement,
        skeleton::{Bone, Skeleton},
    };

    /// Each bone one to the right of its parent: 0 - 1 - 2 - 3, and 4 on 1.
    fn skeleton() -> Skeleton {
        let rest = Placement { translation: Vec3::X, ..Placement::IDENTITY };
        let bone = |parent| Bone { name: Name::new("bone"), parent, rest, is_position_locked: false };
        Skeleton::of([None, Some(0), Some(1), Some(2), Some(1)].map(bone).to_vec())
    }

    fn places(pose: MovingPose) -> Vec<Vec3> {
        pose.into_model().bones.iter().map(|bone| bone.translation.round()).collect()
    }

    /// Bone 1 turned to the left by a quarter, where it is.
    fn turned(pose: &mut MovingPose) -> Placement {
        Placement { rotation: Quat::from_rotation_z(FRAC_PI_2), ..pose.in_model(1) }
    }

    #[test]
    fn children_follow_a_bone() {
        let skeleton = skeleton();
        let expected = [[1.0, 0.0], [2.0, 0.0], [2.0, 1.0], [2.0, 2.0], [2.0, 1.0]].map(|[x, y]| Vec3::new(x, y, 0.0));

        let mut pose = MovingPose::new(&skeleton, &skeleton.rest_pose());
        let place = turned(&mut pose);
        pose.set_in_model(1, place, Children::Follow);
        assert_eq!(places(pose), expected);

        let mut pose = MovingPose::from_model(&skeleton, &skeleton.rest_pose().in_model(&skeleton));
        pose.set_in_parent(1, Placement { translation: Vec3::X, ..place });
        assert_eq!(places(pose), expected);
    }

    #[test]
    fn children_can_stay() {
        let skeleton = skeleton();
        let mut pose = MovingPose::new(&skeleton, &skeleton.rest_pose());
        let place = turned(&mut pose);
        pose.set_in_model(1, place, Children::Stay);
        assert_eq!(places(pose.clone()), [1.0, 2.0, 3.0, 4.0, 3.0].map(|x| Vec3::X * x));
        // Beside the turned bone, its children are to the right.
        let local = pose.into_pose();
        assert!(local.bones[2].translation.abs_diff_eq(-Vec3::Y, 1e-6), "{local:?}");
        assert!(local.bones[3].translation.abs_diff_eq(Vec3::X, 1e-6), "{local:?}");
    }

    #[test]
    fn what_a_pose_lacks_is_at_rest() {
        let skeleton = skeleton();
        let mut pose = skeleton.rest_pose().in_model(&skeleton);
        pose.bones.truncate(2);
        assert_eq!(MovingPose::from_model(&skeleton, &pose).into_pose(), skeleton.rest_pose());
    }

    #[test]
    fn families_of_bones() {
        let skeleton = skeleton();
        assert_eq!(skeleton.descendants(1), [2, 3, 4]);
        assert!(skeleton.descendants(4).is_empty());
        assert!(skeleton.descendants(9).is_empty());
        assert_eq!(skeleton.ancestors(4).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(skeleton.ancestors(9).count(), 0);
        assert_eq!(skeleton.chain(1, 3), Some(vec![1, 2, 3]));
        assert_eq!(skeleton.chain(2, 2), Some(vec![2]));
        assert_eq!(skeleton.chain(3, 1), None);
        assert_eq!(skeleton.chain(2, 4), None);
        assert_eq!(skeleton.chain(9, 9), None);
    }
}
