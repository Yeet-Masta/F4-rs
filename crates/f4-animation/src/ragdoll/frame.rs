//! Where somebody is who lies there like a ragdoll, and which of several poses is most like it.
//!
//! Both go by three bones, such as the hips and two others: they say how the whole is turned, however limbs lie.

use glam::{Mat3, Quat, Vec3};

use crate::pose::{Placement, Pose};

/// Three bones that say how a pose is turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marks {
    root: usize,
    others: [usize; 2],
}

/// Poses, one of which is to be found.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidates {
    marks: Marks,
    up: Vec3,
    /// How each is turned, whatever its heading.
    tilts: Vec<Quat>,
}

impl Marks {
    /// The first of three bones is the one that stays in its place. There are none if two are the same, or if a skeleton
    /// with `count` bones does not have them.
    pub fn new([root, other, another]: [usize; 3], count: usize) -> Option<Self> {
        let is_known = [root, other, another].iter().all(|bone| *bone < count);
        let differ = root != other && other != another && another != root;
        (is_known && differ).then_some(Self { root, others: [other, another] })
    }

    /// How a pose is turned, all of whose bones are in one space.
    fn rotation(&self, pose: &Pose) -> Quat {
        let root = pose.bones[self.root].translation;
        let [axis, side] = self.others.map(|bone| (pose.bones[bone].translation - root).normalize_or_zero());
        let normal = side.cross(axis).normalize_or_zero();
        let side = normal.cross(axis).normalize_or_zero();
        rotation_of([side, axis.cross(side), axis])
    }

    /// Where a character is whose pose in its own space would have these bones where `world` has them.
    pub fn place(&self, model: &Pose, world: &Pose) -> Placement {
        let rotation = (self.rotation(world) * self.rotation(model).conjugate()).normalize();
        let root = model.bones[self.root].translation;
        let translation = world.bones[self.root].translation - rotation * root;
        Placement { translation, rotation, scale: Vec3::ONE }
    }

    /// How a pose is turned apart from its heading.
    fn tilt(&self, pose: &Pose, up: Vec3) -> Quat {
        let rotation = self.rotation(pose);
        // An axis that is not the one that points up most. Which one is part of the result.
        let largest = up.abs().max_element();
        let highest = up.abs().to_array().iter().position(|part| *part >= largest).unwrap_or_default();
        let axis = [Vec3::Y, Vec3::Z, Vec3::X][highest];
        let side = (rotation * axis).cross(up).normalize_or_zero();
        let heading = rotation_of([up.cross(side), up, side]);
        heading.conjugate() * rotation
    }
}

impl Candidates {
    /// Poses to choose from, all of whose bones are in the space of the model.
    pub fn new<'a>(marks: Marks, up: Vec3, poses: impl Iterator<Item = &'a Pose>) -> Self {
        Self { marks, up, tilts: poses.map(|pose| marks.tilt(pose, up)).collect() }
    }

    /// The pose that is most like another one, and how much it differs, from 0 to 1. There is none without any pose.
    pub fn find(&self, pose: &Pose) -> Option<(usize, f32)> {
        let tilt = self.marks.tilt(pose, self.up);
        let errors = self.tilts.iter().map(|other| 1.0 - other.dot(tilt).abs()).enumerate();
        errors.fold(None, |best, (index, error)| match best {
            Some((_, least)) if error >= least => best,
            _ => Some((index, error)),
        })
    }
}

fn rotation_of([x, y, z]: [Vec3; 3]) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(x, y, z))
}

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};

    use super::{Candidates, Marks};
    use crate::{
        pose::{Placement, Pose},
        ragdoll::Ragdoll,
    };

    #[test]
    fn three_bones_have_to_be_different_and_there() {
        assert!(Marks::new([0, 1, 2], 3).is_some());
        assert!([[0, 1, 1], [0, 0, 2], [2, 1, 2], [0, 1, 3]].iter().all(|marks| Marks::new(*marks, 3).is_none()));
    }

    fn turned(pose: &Pose, rotation: Quat) -> Pose {
        let place = Placement { rotation, ..Placement::IDENTITY };
        Pose { bones: pose.bones.iter().map(|bone| place * *bone).collect() }
    }

    #[test]
    fn who_lies_on_the_back_is_found_whatever_the_heading() {
        let ragdoll = Ragdoll::standing(vec![0, 1, 2]);
        let upright = ragdoll.skeleton().rest_pose().in_model(ragdoll.skeleton());
        let quarter = std::f32::consts::FRAC_PI_2;
        let poses = [0.0, -quarter, quarter].map(|angle| turned(&upright, Quat::from_rotation_x(angle)));
        let marks = ragdoll.marks([0, 1, 2]).unwrap();
        let candidates = Candidates::new(marks, Vec3::Z, poses.iter());
        for (index, pose) in poses.iter().enumerate() {
            for heading in [0.0, 1.0, 3.0] {
                let nearly = turned(pose, Quat::from_rotation_z(heading) * Quat::from_rotation_x(0.1));
                let (found, error) = candidates.find(&nearly).unwrap();
                assert!(found == index && error < 0.1, "{found} for {index}, {error}");
            }
        }
        assert_eq!(Candidates::new(marks, Vec3::Z, [].iter()).find(&upright), None);
    }
}
