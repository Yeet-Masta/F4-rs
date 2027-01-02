//! Poses that go from one skeleton to another: from that of a person to the simpler one of its ragdoll, and back.

use f4_formats::{Result, hkx::Object, hkx::Value};

use crate::{
    members::Members,
    pose::{Placement, Pose, turned},
    reach::turn,
    skeleton::Skeleton,
};

/// How the bones of one skeleton follow from those of another.
///
/// A file with a ragdoll has two of them, one for each direction.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapping {
    /// The skeleton whose poses are known.
    pub from: Skeleton,
    /// The skeleton that gets poses.
    pub to: Skeleton,
    pairs: Vec<Pair>,
    chains: Vec<Chain>,
    /// Bones of `to` that have no partner. Each comes after its parent, if that has none either.
    alone: Vec<usize>,
}

/// A bone that follows another one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pair {
    from: usize,
    to: usize,
    /// Where the bone is in the space of the one that it follows.
    beside: Placement,
}

/// Bones in a row that follow other bones in a row, of which there may be more or fewer.
#[derive(Clone, Debug, PartialEq)]
struct Chain {
    /// What the first bone follows.
    start: Pair,
    /// What the last bone follows. The chain is turned toward it, and nothing else.
    end: Pair,
    /// The bones between the first and the last.
    between: Vec<usize>,
}

/// How far bones stay from their parents whose place is locked, see [`Bone::is_position_locked`].
///
/// [`Bone::is_position_locked`]: crate::Bone::is_position_locked
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distances {
    /// As it comes out.
    Free,
    /// As in the skeleton at rest.
    OfRest,
    /// As in the pose that says where bones without a partner are.
    OfPose,
}

impl Mapping {
    /// Reads a `hkaSkeletonMapper`.
    ///
    /// # Errors
    ///
    /// If it names bones that its skeletons do not have, or if it is made for animations of another skeleton and not for
    /// a ragdoll. The game's files have none of that kind.
    pub fn read(object: Object) -> Result<Self> {
        const RAGDOLL: i64 = 0;

        let members = Members(object);
        let members = match object.get("mapping") {
            Some(Value::Struct(mapping)) => Members(mapping),
            _ => return Err(members.invalid("no mapping between skeletons")),
        };
        if members.integer("mappingType")? != RAGDOLL {
            return Err(members.invalid("only mappings for ragdolls are known"));
        }
        let skeleton = |name| {
            let skeleton = members.object(name)?;
            Skeleton::read(skeleton.ok_or_else(|| members.invalid("a mapping needs two skeletons"))?)
        };
        let (from, to) = (skeleton("skeletonA")?, skeleton("skeletonB")?);

        let pair = |members: Members, [bone, partner, beside]: [&str; 3]| {
            let pair =
                Pair { from: members.count(partner)?, to: members.count(bone)?, beside: placement(members, beside)? };
            if pair.from >= from.bones().len() || pair.to >= to.bones().len() {
                return Err(members.invalid("a mapping has a bone that there is not"));
            }
            Ok(pair)
        };
        let pairs = members.objects("simpleMappings")?;
        let pairs = pairs.into_iter().map(|simple| pair(Members(simple), ["boneB", "boneA", "aFromBTransform"]));
        let pairs = pairs.collect::<Result<_>>()?;
        let chains = members.objects("chainMappings")?.into_iter().map(|chain| {
            let chain = Members(chain);
            let start = pair(chain, ["startBoneB", "startBoneA", "startAFromBTransform"])?;
            let end = pair(chain, ["endBoneB", "endBoneA", "endAFromBTransform"])?;
            let bones = to.chain(start.to, end.to).filter(|bones| bones.len() > 1);
            let bones = bones.ok_or_else(|| chain.invalid("a chain of bones that do not hang together"))?;
            Ok(Chain { start, end, between: bones[1..bones.len() - 1].to_vec() })
        });
        let chains = chains.collect::<Result<_>>()?;
        let alone = members.counts("unmappedBones")?;
        if alone.iter().any(|&bone| bone >= to.bones().len()) {
            return Err(members.invalid("a mapping has a bone that there is not"));
        }
        Ok(Self { from, to, pairs, chains, alone })
    }

    /// Each bone of [`Self::from`] that leads to one of [`Self::to`], with that one.
    pub(crate) fn partners(&self) -> impl Iterator<Item = (usize, usize)> {
        self.pairs.iter().map(|pair| (pair.from, pair.to))
    }

    /// The same mapping for another skeleton in place of [`Self::from`], which has the bones in another order. `numbers`
    /// has the new number of each.
    pub(crate) fn coming_from(mut self, skeleton: &Skeleton, numbers: &[usize]) -> Self {
        let ends = self.chains.iter_mut().flat_map(|chain| [&mut chain.start, &mut chain.end]);
        self.pairs.iter_mut().chain(ends).for_each(|pair| pair.from = numbers[pair.from]);
        self.from = skeleton.clone();
        self
    }

    /// The same for [`Self::to`].
    pub(crate) fn leading_to(mut self, skeleton: &Skeleton, numbers: &[usize]) -> Self {
        for chain in &mut self.chains {
            (chain.start.to, chain.end.to) = (numbers[chain.start.to], numbers[chain.end.to]);
            chain.between.iter_mut().for_each(|bone| *bone = numbers[*bone]);
        }
        self.pairs.iter_mut().for_each(|pair| pair.to = numbers[pair.to]);
        self.alone.iter_mut().for_each(|bone| *bone = numbers[*bone]);
        self.to = skeleton.clone();
        self
    }

    /// The pose of [`Self::to`] that fits a pose of [`Self::from`]. Both are in the space of the model.
    ///
    /// `local` is another pose of `to`, with bones in the space of their parents. Bones without a partner are beside
    /// their parents as in this pose, and chains are as much bent as there. Bones that one of the two poses lacks are at
    /// rest there.
    pub fn pose(&self, pose: &Pose, local: &Pose, distances: Distances) -> Pose {
        let pose = completed(pose, &self.from.rest_pose().in_model(&self.from));
        let local = completed(local, &self.to.rest_pose());
        // Every bone is in one of the lists. If a file forgets one, it is where the other pose has it.
        let mut mapped = local.in_model(&self.to);

        for pair in &self.pairs {
            mapped.bones[pair.to] = pose.bones[pair.from] * pair.beside;
        }
        for chain in &self.chains {
            chain.apply(&pose, &local, &self.to, &mut mapped);
        }
        for &bone in &self.alone {
            mapped.hang(bone, &local, &self.to);
        }
        match distances {
            Distances::Free => {}
            Distances::OfRest => mapped.keep_distances(&self.to.rest_pose(), &self.to),
            Distances::OfPose => mapped.keep_distances(&local, &self.to),
        }
        mapped
    }
}

impl Chain {
    /// Puts the first bone where it belongs, and turns the chain so that its end is in the right direction.
    fn apply(&self, pose: &Pose, local: &Pose, skeleton: &Skeleton, mapped: &mut Pose) {
        let first = pose.bones[self.start.from] * self.start.beside;
        let in_last = local.bones[self.end.to].translation;
        let in_first = self.between.iter().rev().fold(in_last, |place, &bone| local.bones[bone].point(place));
        let current = first.point(in_first) - first.translation;
        let wanted = (pose.bones[self.end.from] * self.end.beside).translation - first.translation;
        let turn = turn::shortest(current.normalize_or_zero(), wanted.normalize_or_zero());

        mapped.bones[self.start.to] = Placement { rotation: turn * first.rotation, ..first };
        for &bone in &self.between {
            mapped.hang(bone, local, skeleton);
        }
    }
}

impl Pose {
    /// Puts a bone beside its parent as it is in another pose. This one is in the space of the model.
    fn hang(&mut self, bone: usize, local: &Self, skeleton: &Skeleton) {
        let parent = skeleton.bones()[bone].parent.map(|parent| self.bones[parent]);
        let place = local.bones[bone];
        self.bones[bone] = parent.map_or(place, |parent| parent * place);
    }

    /// Puts bones whose place is locked back to where another pose has them beside their parents. This one is in the
    /// space of the model. Both must have all bones.
    fn keep_distances(&mut self, local: &Self, skeleton: &Skeleton) {
        // Parents come first.
        for (index, bone) in skeleton.bones().iter().enumerate().filter(|(_, bone)| bone.is_position_locked) {
            let place = local.bones[index].translation;
            let hung = |parent: usize| {
                let parent = self.bones[parent];
                parent.translation + turned(parent.rotation, place)
            };
            self.bones[index].translation = bone.parent.map_or(place, hung);
        }
    }
}

/// A pose with as many bones as `rest`, which has the places of those that are missing.
fn completed(pose: &Pose, rest: &Pose) -> Pose {
    let missing = rest.bones.iter().skip(pose.bones.len());
    Pose { bones: pose.bones.iter().chain(missing).copied().take(rest.bones.len()).collect() }
}

/// A member that says where something is.
fn placement(members: Members, name: &str) -> Result<Placement> {
    match members.0.get(name) {
        Some(Value::Pose { translation, rotation, scale }) => Ok(Placement { translation, rotation, scale }),
        _ => Err(members.invalid(format!("no usable {name} in a mapping"))),
    }
}

#[cfg(test)]
impl Mapping {
    /// Lets each bone follow the same one of an equal skeleton.
    pub fn same(skeleton: Skeleton) -> Self {
        let pairs = (0..skeleton.bones().len()).map(|bone| Pair { from: bone, to: bone, beside: Placement::IDENTITY });
        let pairs = pairs.collect();
        Self { from: skeleton.clone(), to: skeleton, pairs, chains: Vec::new(), alone: Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use f4_core::name::Name;
    use glam::{Quat, Vec3};

    use super::{Chain, Distances, Mapping, Pair};
    use crate::{
        pose::{Placement, Pose},
        skeleton::{Bone, Skeleton},
    };

    fn at(x: f32, y: f32) -> Placement {
        Placement { translation: Vec3::new(x, y, 0.0), ..Placement::IDENTITY }
    }

    /// Bones in a row, each `length` to the right of the one before.
    fn row(bones: usize, length: f32) -> Skeleton {
        let bone = |index: usize| Bone {
            name: Name::new("bone"),
            parent: index.checked_sub(1),
            rest: if index == 0 { Placement::IDENTITY } else { at(length, 0.0) },
            is_position_locked: false,
        };
        Skeleton::of((0..bones).map(bone).collect())
    }

    fn places(pose: &Pose) -> Vec<Vec3> {
        pose.bones.iter().map(|bone| (bone.translation * 1000.0).round() / 1000.0).collect()
    }

    /// Two bones to four: the first is a chain of three, and the last has no partner.
    fn mapping() -> Mapping {
        let pair = |from, to| Pair { from, to, beside: Placement::IDENTITY };
        let chain = Chain { start: pair(0, 0), end: pair(1, 2), between: vec![1] };
        Mapping { from: row(2, 2.0), to: row(4, 1.0), pairs: vec![pair(1, 2)], chains: vec![chain], alone: vec![3] }
    }

    #[test]
    fn a_chain_turns_toward_its_end() {
        // Up and not to the right, and the last bone is turned as well.
        let end = Placement { rotation: Quat::from_rotation_z(FRAC_PI_2), ..at(0.0, 2.0) };
        let pose = Pose { bones: vec![Placement::IDENTITY, end] };
        let mapping = mapping();
        let mapped = mapping.pose(&pose, &mapping.to.rest_pose(), Distances::Free);
        let expected = [0.0, 1.0, 2.0, 3.0].map(|y| Vec3::Y * y);
        assert_eq!(places(&mapped), expected);
        assert!(mapped.bones[0].rotation.abs_diff_eq(end.rotation, 1e-6), "{mapped:?}");
    }

    #[test]
    fn locked_bones_keep_their_distance() {
        let mut mapping = mapping();
        let mut bones = mapping.to.bones().to_vec();
        bones[2].is_position_locked = true;
        mapping.to = Skeleton::of(bones);
        // Three to the right, where only two are reached. In the other pose, all bones are half as far apart.
        let pose = Pose { bones: vec![Placement::IDENTITY, at(3.0, 0.0)] };
        let mut local = mapping.to.rest_pose();
        for bone in &mut local.bones {
            bone.translation *= 0.5;
        }
        let x = |distances| {
            mapping.pose(&pose, &local, distances).bones.iter().map(|bone| bone.translation.x).collect::<Vec<_>>()
        };
        assert_eq!(x(Distances::Free), [0.0, 0.5, 3.0, 3.5]);
        assert_eq!(x(Distances::OfPose), [0.0, 0.5, 1.0, 3.5]);
        assert_eq!(x(Distances::OfRest), [0.0, 0.5, 1.5, 3.5]);
    }

    #[test]
    fn what_a_pose_lacks_is_at_rest() {
        let mapped = mapping().pose(&Pose::default(), &Pose::default(), Distances::Free);
        assert_eq!(places(&mapped), [0.0, 1.0, 2.0, 3.0].map(|x| Vec3::X * x));
    }
}
