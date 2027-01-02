//! Ragdolls: the simpler skeleton of somebody whose bones are bodies, and how it goes along with an animation.
//!
//! | For | There is |
//! |---|---|
//! | The ragdoll of a character, from two files | [`Project::ragdoll`](crate::graph::Project::ragdoll) |
//! | Poses from the actor to the ragdoll and back | [`Ragdoll::from_actor`], [`Ragdoll::to_actor`] |
//! | What the bodies do in the next step of physics | [`Driver::drive`], which gives [`Orders`] |
//! | The pose of the actor after that step | [`Driver::take_over`] |
//! | Getting up | [`frame`]: where a character is that lies there like a ragdoll, and which pose is most like it |
//!
//! Nothing here knows about bodies: [`Orders`] and poses are plain data, one item for each bone. Bodies of a mesh are in
//! the order of its bones, so a bone and its body have the same number. Those beyond the last bone hang on the others.
//!
//! What a graph says about the ragdoll is in [`Played::ragdoll`](crate::graph::Played::ragdoll).

mod driver;
pub mod frame;

use f4_core::name::Name;
use f4_formats::{Result, hkx::Packfile};
use glam::Vec3;

pub use self::driver::{Driver, Followed, Orders, Scene, Taken};
use self::frame::Marks;
#[cfg(test)]
use crate::skeleton::Bone;
use crate::{
    mapping::{Distances, Mapping},
    members::Members,
    pose::{Placement, Pose},
    skeleton::Skeleton,
};

/// How many of the game's units a meter has, which is what files have ragdolls in.
pub const METER: f32 = 69.99125;

/// The bones of a ragdoll, and how they follow from those of its actor.
#[derive(Clone, Debug, PartialEq)]
pub struct Ragdoll {
    /// Its bones, each of which is a body. Each comes after the one that it hangs on.
    skeleton: Skeleton,
    from_actor: Mapping,
    to_actor: Mapping,
    /// The number of each bone in graphs, which can have another order.
    numbers: Vec<usize>,
    /// Where up is for the actor.
    up: Vec3,
}

/// What the file with the skeleton of a character says about its ragdoll.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mappings {
    from_actor: Mapping,
    to_actor: Mapping,
}

impl Mappings {
    /// Reads the mappings of a file with two skeletons, the second of which is for the ragdoll. There are none if it has
    /// only one.
    pub fn read(file: &Packfile) -> Result<Option<Self>> {
        let mut skeletons = file.objects().filter(|object| object.class_name() == "hkaAnimationContainer");
        let Some(container) = skeletons.next().map(Members) else { return Ok(None) };
        let skeletons = container.objects("skeletons")?;
        let &[_, ragdoll, ..] = skeletons.as_slice() else { return Ok(None) };
        let (mut from_actor, mut to_actor) = (None, None);
        for mapper in file.objects().filter(|object| object.is_a("hkaSkeletonMapper")) {
            let mapping = Members(mapper).part("mapping")?;
            let is_ragdoll = |name| {
                let skeleton = mapping.object(name)?;
                Ok::<_, f4_formats::Error>(skeleton.is_some_and(|skeleton| skeleton.place() == ragdoll.place()))
            };
            if is_ragdoll("skeletonA")? {
                to_actor = Some(Mapping::read(mapper)?);
            }
            if is_ragdoll("skeletonB")? {
                from_actor = Some(Mapping::read(mapper)?);
            }
        }
        Ok(from_actor.zip(to_actor).map(|(from_actor, to_actor)| Self { from_actor, to_actor }))
    }
}

impl Ragdoll {
    /// Reads the ragdoll of a mesh, whose `data` is that of a `bhkRagdollSystem`. `body_of` has the body that a bone of
    /// the actor is tied to in the mesh.
    ///
    /// There is none if a bone that it needs has no body.
    pub(crate) fn read(
        mappings: &Mappings,
        up: Vec3,
        data: &Packfile,
        body_of: &dyn Fn(Name) -> Option<usize>,
    ) -> Result<Option<Self>> {
        let Some(system) = data.objects().find(|object| object.is_a("hknpRagdollData")).map(Members) else {
            return Ok(None);
        };
        let Some(skeleton) = system.object("skeleton")? else { return Ok(None) };
        let mut skeleton = Skeleton::read(skeleton)?;
        skeleton.scale(METER);

        let Mappings { from_actor, to_actor } = mappings;
        let mut numbers: Vec<_> = (0..to_actor.from.bones().len()).collect();
        for (bone, partner) in to_actor.partners() {
            let Some(body) = body_of(to_actor.to.bones()[partner].name) else { return Ok(None) };
            numbers[bone] = body;
        }
        if from_actor.to.bones().len() != numbers.len() {
            return Err(system.invalid("the two ways between an actor and a ragdoll lead to different ones"));
        }
        if numbers.iter().any(|&number| number >= skeleton.bones().len()) {
            return Err(system.invalid("a bone of a ragdoll is none of its bodies"));
        }
        let from_actor = from_actor.clone().leading_to(&skeleton, &numbers);
        let to_actor = to_actor.clone().coming_from(&skeleton, &numbers);
        Ok(Some(Self { skeleton, from_actor, to_actor, numbers, up }))
    }

    /// Its bones. Each is a body, and the places are in units of the game.
    pub fn skeleton(&self) -> &Skeleton {
        &self.skeleton
    }

    /// Which bone each one hangs on.
    pub fn parents(&self) -> impl ExactSizeIterator<Item = Option<usize>> {
        self.skeleton.bones().iter().map(|bone| bone.parent)
    }

    /// Where up is for the actor.
    pub fn up(&self) -> Vec3 {
        self.up
    }

    /// The bone with a number that a graph has for it. Numbers that it does not know stay.
    pub fn bone(&self, number: usize) -> usize {
        self.numbers.get(number).copied().unwrap_or(number)
    }

    /// Three bones that say how a pose is turned, by their numbers in a graph. There are none if they cannot do that.
    pub fn marks(&self, marks: [usize; 3]) -> Option<Marks> {
        Marks::new(marks.map(|mark| self.bone(mark)), self.skeleton.bones().len())
    }

    /// The pose of the ragdoll that fits a pose of the actor. In both, bones are in the space of their parents.
    pub fn from_actor(&self, pose: &Pose) -> Pose {
        self.model_from_actor(pose).in_parents(&self.skeleton)
    }

    /// The same, but with the bones of the ragdoll in the space of the model.
    pub fn model_from_actor(&self, pose: &Pose) -> Pose {
        let model = pose.in_model(&self.from_actor.from);
        self.from_actor.pose(&model, &self.skeleton.rest_pose(), Distances::OfRest)
    }

    /// The pose of the actor that fits a pose of the ragdoll in the space of the model. Bones of the actor that no body
    /// stands for are beside their parents as in `local`.
    pub fn to_actor(&self, model: &Pose, local: &Pose) -> Pose {
        self.to_actor.pose(model, local, Distances::OfPose).in_parents(&self.to_actor.to)
    }
}

impl Pose {
    /// The bones in the space of their parents, for those that are all in one space.
    #[must_use]
    pub fn in_parents(&self, skeleton: &Skeleton) -> Self {
        let bones = self.bones.iter().zip(skeleton.bones());
        let bones = bones.map(|(place, bone)| {
            bone.parent.and_then(|parent| self.bones.get(parent)).map_or(*place, |parent| parent.inverse() * *place)
        });
        Self { bones: bones.collect() }
    }

    /// The bones in the space of a character, for those that are in the world.
    #[must_use]
    pub fn seen_from(&self, place: &Placement) -> Self {
        let back = place.inverse();
        Self { bones: self.bones.iter().map(|bone| back * *bone).collect() }
    }

    /// Moves all bones farther apart.
    fn stretch(&mut self, factor: f32) {
        self.bones.iter_mut().for_each(|bone| bone.translation *= factor);
    }

    /// What is between this and another pose: this for a weight of 0, the other for 1.
    fn blend(&self, other: &Self, weight: f32) -> Self {
        Self { bones: self.bones.iter().zip(&other.bones).map(|(one, other)| one.blend(other, weight)).collect() }
    }
}

#[cfg(test)]
impl Ragdoll {
    /// The ragdoll of an actor with the same bones, whose numbers in graphs are others.
    pub(crate) fn same(skeleton: Skeleton, numbers: Vec<usize>) -> Self {
        let mapping = Mapping::same(skeleton.clone());
        Self { skeleton, from_actor: mapping.clone(), to_actor: mapping, numbers, up: Vec3::Z }
    }

    /// Bones of somebody who stands: hips, a spine, and a leg to the side of it.
    pub(crate) fn standing(numbers: Vec<usize>) -> Self {
        let places = [(None, Vec3::ZERO), (Some(0), Vec3::new(0.0, 0.0, 10.0)), (Some(0), Vec3::new(5.0, 0.0, -10.0))];
        let bones = places.map(|(parent, translation)| Bone {
            name: Name::new("bone"),
            parent,
            rest: Placement { translation, ..Placement::IDENTITY },
            is_position_locked: false,
        });
        Self::same(Skeleton::of(bones.to_vec()), numbers)
    }
}
