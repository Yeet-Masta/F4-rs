//! Where the bones of a skeleton are at one moment, and how poses are mixed.

use std::ops::Mul;

use f4_core::maths::Transform;
use glam::{Mat3, Quat, Vec3};

use crate::{animation::Layer, skeleton::Skeleton};

/// Where something is in the space of something else, mostly a bone in that of its parent.
///
/// This is what animations move. [`Transform`] is what scenes are made of, see [`Placement::transform`].
///
/// `parent * child` is where the child of something is in the space around it. **The size of the parent does not change
/// how far away the child is**, unlike in a scene. The original's animation has it like this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Its place.
    pub translation: Vec3,
    /// How it is turned. Between two keys of an animation this is not quite as long as 1.
    pub rotation: Quat,
    /// Its size along each axis.
    pub scale: Vec3,
}

/// A placement for each bone of a [`Skeleton`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose {
    /// The bones in the order of the skeleton, each in the space of its parent unless something else is said.
    pub bones: Vec<Placement>,
}

impl Placement {
    /// Leaves everything where it is.
    pub const IDENTITY: Self = Self { translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };

    /// This as a scene has it, with one size for all directions: that along x, as in the original.
    pub fn transform(&self) -> Transform {
        Transform {
            rotation: Mat3::from_quat(self.rotation.normalize()),
            translation: self.translation,
            scale: self.scale.x,
        }
    }

    /// The placement back.
    #[must_use]
    pub fn inverse(&self) -> Self {
        let rotation = self.rotation.conjugate();
        Self { translation: turned(rotation, -self.translation), rotation, scale: self.scale.recip() }
    }

    /// What is between this and another one: this for a weight of 0, the other for 1.
    ///
    /// Rotations take the shorter way. They go along a straight line, so the speed is not quite even.
    #[must_use]
    pub fn blend(&self, other: &Self, weight: f32) -> Self {
        let end = if self.rotation.dot(other.rotation) < 0.0 { -other.rotation } else { other.rotation };
        let rotation = self.rotation * (1.0 - weight) + end * weight;
        // Opposite rotations of different lengths can cancel out.
        let rotation = if rotation.length_squared() < f32::EPSILON { Quat::IDENTITY } else { rotation.normalize() };
        Self {
            translation: self.translation.lerp(other.translation, weight),
            rotation,
            scale: self.scale.lerp(other.scale, weight),
        }
    }
}

impl Default for Placement {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mul for Placement {
    type Output = Self;

    fn mul(self, child: Self) -> Self {
        Self {
            translation: self.translation + turned(self.rotation, child.translation),
            rotation: self.rotation * child.rotation,
            scale: self.scale * child.scale,
        }
    }
}

/// Turns a vector by a rotation that need not be quite as long as 1, in the same way as the original.
pub(crate) fn turned(rotation: Quat, vector: Vec3) -> Vec3 {
    let (axis, real) = (rotation.xyz(), rotation.w);
    2.0 * (vector * (real * real - 0.5) + axis * axis.dot(vector) + axis.cross(vector) * real)
}

impl Pose {
    /// Puts another pose of the same skeleton over this one.
    ///
    /// With a weight of 0 nothing happens, and with 1 the other pose counts in full.
    pub fn apply(&mut self, other: &Self, layer: Layer, weight: f32) {
        for (bone, other) in self.bones.iter_mut().zip(&other.bones) {
            *bone = layer.apply(bone, other, weight);
        }
    }

    /// The same with a weight for each bone. Bones without one stay as they are.
    pub fn apply_to_bones(&mut self, other: &Self, layer: Layer, weights: &[f32]) {
        for ((bone, other), &weight) in self.bones.iter_mut().zip(&other.bones).zip(weights) {
            *bone = layer.apply(bone, other, weight);
        }
    }

    /// Where the bones are in the space of the whole model, for those that are in the space of their parents.
    ///
    /// This is what the original uses to let feet find the ground, for example. It is not where a scene shows the bones
    /// if some of them have another size, see [`Placement`].
    #[must_use]
    pub fn in_model(&self, skeleton: &Skeleton) -> Self {
        let mut model = Vec::with_capacity(self.bones.len());
        for (place, bone) in self.bones.iter().zip(skeleton.bones()) {
            // Parents come first.
            let parent = bone.parent.and_then(|parent| model.get(parent)).copied();
            model.push(parent.map_or(*place, |parent: Placement| parent * *place));
        }
        Self { bones: model }
    }

    /// The bones as a scene has them, in the same order.
    pub fn transforms(&self) -> impl ExactSizeIterator<Item = Transform> {
        self.bones.iter().map(Placement::transform)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use f4_core::name::Name;
    use glam::{Quat, Vec3};

    use super::{Placement, Pose};
    use crate::{
        animation::Layer,
        skeleton::{Bone, Skeleton},
    };

    /// At (1, 2, 3), turned to the left by a quarter, and of twice the size.
    fn turned() -> Placement {
        Placement {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::from_rotation_z(FRAC_PI_2),
            scale: Vec3::splat(2.0),
        }
    }

    fn is_near(one: &Placement, other: &Placement) -> bool {
        one.translation.abs_diff_eq(other.translation, 1e-6)
            && one.rotation.abs_diff_eq(other.rotation, 1e-6)
            && one.scale.abs_diff_eq(other.scale, 1e-6)
    }

    #[test]
    fn the_size_of_a_parent_does_not_move_its_child() {
        let child = Placement { translation: Vec3::X, ..Placement::IDENTITY };
        assert!((turned() * child).translation.abs_diff_eq(Vec3::new(1.0, 3.0, 3.0), 1e-6));
        assert!(turned().transform().point(Vec3::X).abs_diff_eq(Vec3::new(1.0, 4.0, 3.0), 1e-6));
    }

    #[test]
    fn bones_in_the_model_follow_their_parents() {
        let bone = |parent, rest| Bone { name: Name::new("bone"), parent, rest, is_position_locked: false };
        let step = Placement { translation: Vec3::X, ..Placement::IDENTITY };
        let bones = vec![bone(None, turned()), bone(Some(0), step), bone(Some(1), step), bone(Some(0), step)];
        let skeleton = Skeleton::of(bones);
        let model = skeleton.rest_pose().in_model(&skeleton);
        let places: Vec<_> = model.bones.iter().map(|bone| bone.translation.round()).collect();
        assert_eq!(places, [[1.0, 2.0, 3.0], [1.0, 3.0, 3.0], [1.0, 4.0, 3.0], [1.0, 3.0, 3.0]].map(Vec3::from));
    }

    #[test]
    fn a_scene_has_one_size_and_whole_rotations() {
        let bone = Placement { rotation: turned().rotation * 0.9, scale: Vec3::new(2.0, 3.0, 4.0), ..turned() };
        let transform = bone.transform();
        assert_eq!(transform.scale, 2.0);
        assert!(transform.rotation.abs_diff_eq(turned().transform().rotation, 1e-6));
    }

    #[test]
    fn inverses_undo() {
        assert!(is_near(&(turned().inverse() * turned()), &Placement::IDENTITY));
    }

    #[test]
    fn rotations_take_the_shorter_way() {
        let other = Placement { rotation: -turned().rotation, ..Placement::IDENTITY };
        let between = Placement::IDENTITY.blend(&other, 0.5);
        let angle = between.rotation.angle_between(Quat::from_rotation_z(FRAC_PI_2 / 2.0));
        assert!(angle < 1e-3, "{between:?} is off by {angle}");
    }

    #[test]
    fn rotations_that_cancel_out_give_none() {
        let none = Placement { rotation: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), ..Placement::IDENTITY };
        assert_eq!(none.blend(&none, 0.5).rotation, Quat::IDENTITY);
    }

    #[test]
    fn additions_are_in_the_space_of_the_bone_or_its_parent() {
        let step = Placement { translation: Vec3::X, ..Placement::IDENTITY };
        let after = |layer, weight| {
            let mut pose = Pose { bones: vec![turned()] };
            pose.apply(&Pose { bones: vec![step] }, layer, weight);
            pose.bones[0].translation
        };
        // The bone's own x axis points along y of its parent.
        assert!(after(Layer::AddsToBone, 1.0).abs_diff_eq(Vec3::new(1.0, 3.0, 3.0), 1e-6));
        assert!(after(Layer::AddsToParent, 1.0).abs_diff_eq(Vec3::new(2.0, 2.0, 3.0), 1e-6));
        assert!(after(Layer::AddsToParent, 0.5).abs_diff_eq(Vec3::new(1.5, 2.0, 3.0), 1e-6));
        assert!(after(Layer::Replaces, 1.0).abs_diff_eq(Vec3::X, 1e-6));
    }

    #[test]
    fn bones_without_a_weight_stay() {
        let mut pose = Pose { bones: vec![turned(); 2] };
        pose.apply_to_bones(&Pose { bones: vec![Placement::IDENTITY; 2] }, Layer::Replaces, &[1.0]);
        assert_eq!(pose.bones, [Placement::IDENTITY, turned()]);
    }
}
