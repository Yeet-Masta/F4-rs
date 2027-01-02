//! The bones that animations move.

use f4_core::name::Name;
use f4_formats::{Result, hkx::Object, hkx::Value};

use crate::{
    members::Members,
    pose::{Placement, Pose},
};

/// The bones of an actor or of another thing that moves, such as a door.
#[derive(Clone, Debug, PartialEq)]
pub struct Skeleton {
    /// What it is called, mostly like its first bone.
    pub name: Name,
    /// The bones. Each comes after its parent.
    bones: Vec<Bone>,
    /// Numbers that animations can change beside the bones.
    pub slots: Vec<Slot>,
}

/// One of the bones of a [`Skeleton`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone {
    /// Its name, which is that of a node in the mesh of the skeleton.
    pub name: Name,
    /// Which bone it is attached to. Only the first bone of the game's skeletons is attached to none.
    pub parent: Option<usize>,
    /// Where it is, in the space of its parent, if nothing moves it.
    pub rest: Placement,
    /// Whether the original puts it back to its distance from the parent where it enforces that, which is not when it
    /// samples an animation.
    pub is_position_locked: bool,
}

/// A number that animations can change beside the bones. What the game does with it is not known yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// What it is called.
    pub name: Name,
    /// Its value if nothing changes it.
    pub rest: f32,
}

impl Skeleton {
    /// Reads a `hkaSkeleton`. Meshes with a ragdoll have one too.
    ///
    /// # Errors
    ///
    /// If its lists do not fit together, or if a bone comes before its parent.
    pub fn read(object: Object) -> Result<Self> {
        let members = Members(object);
        let bones = members.objects("bones")?;
        let parents = members.integers("parentIndices")?;
        let rest = members.list("referencePose")?;
        if bones.len() != parents.len() || bones.len() != rest.len() {
            return Err(members.invalid("a skeleton needs a parent and a place for each bone"));
        }
        let bones = bones.into_iter().zip(parents).zip(rest.iter()).enumerate();
        let bones = bones.map(|(index, ((bone, parent), rest))| {
            let parent = usize::try_from(parent).ok();
            if parent.is_some_and(|parent| parent >= index) {
                return Err(members.invalid(format!("bone {index} comes before its parent")));
            }
            let Value::Pose { translation, rotation, scale } = rest else {
                return Err(members.invalid("the places of bones are of another kind"));
            };
            let bone = Members(bone);
            Ok(Bone {
                name: Name::new(&bone.text("name")?),
                parent,
                rest: Placement { translation, rotation, scale },
                is_position_locked: bone.flag("lockTranslation")?,
            })
        });
        let bones = bones.collect::<Result<_>>()?;

        let slots = members.texts("floatSlots")?;
        let rest = members.reals("referenceFloats")?;
        if slots.len() != rest.len() {
            return Err(members.invalid("a skeleton needs a value for each of its numbers"));
        }
        let slots = slots.iter().zip(rest).map(|(name, rest)| Slot { name: Name::new(name), rest }).collect();
        Ok(Self { name: Name::new(&members.text("name")?), bones, slots })
    }

    /// A skeleton of these bones, without a name of its own.
    #[cfg(test)]
    pub(crate) fn of(bones: Vec<Bone>) -> Self {
        Self { name: Name::new(""), bones, slots: vec![] }
    }

    /// Moves all bones farther apart.
    pub(crate) fn scale(&mut self, factor: f32) {
        self.bones.iter_mut().for_each(|bone| bone.rest.translation *= factor);
    }

    /// The bones. Each comes after its parent.
    pub fn bones(&self) -> &[Bone] {
        &self.bones
    }

    /// Which bone has this name.
    pub fn find(&self, name: Name) -> Option<usize> {
        self.bones.iter().position(|bone| bone.name == name)
    }

    /// The pose if nothing moves it.
    pub fn rest_pose(&self) -> Pose {
        Pose { bones: self.bones.iter().map(|bone| bone.rest).collect() }
    }
}
