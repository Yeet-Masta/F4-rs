//! Poses with left and right swapped.

use std::f32::consts::FRAC_1_SQRT_2;

use f4_formats::{Result, hkx::Object};
use glam::Quat;

use crate::{
    members::Members,
    pose::{Placement, Pose, turned},
    skeleton::Skeleton,
};

/// What it takes to mirror the poses of a skeleton: which bone is the other side of which, and how their axes differ.
///
/// With it, an animation for the right hand can be played with the left one.
#[derive(Clone, Debug, PartialEq)]
pub struct Mirror {
    /// Half a turn about the axis along which the model is mirrored. Together with turning all places inside out, this
    /// is a mirror.
    axis: Quat,
    bones: Vec<MirroredBone>,
}

/// What a [`Mirror`] knows about one bone.
#[derive(Clone, Copy, Debug, PartialEq)]
struct MirroredBone {
    parent: Option<usize>,
    /// The bone on the other side. A bone in the middle is its own.
    partner: usize,
    /// What the mirror's half turn is in the space of this bone at rest.
    half_turn: Quat,
}

/// Which kind of pose is mirrored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mirrored {
    /// Places of bones.
    Places,
    /// What is added to another pose.
    Additions,
}

impl Mirror {
    /// Reads the `hkbMirroredSkeletonInfo` of a character whose skeleton is `skeleton`.
    ///
    /// # Errors
    ///
    /// If it names a bone that the skeleton does not have.
    pub fn read(object: Object, skeleton: &Skeleton) -> Result<Self> {
        let members = Members(object);
        let partners = members.counts("bonePairMap")?;
        if partners.len() > skeleton.bones().len() || partners.iter().any(|&bone| bone >= skeleton.bones().len()) {
            return Err(members.invalid("a skeleton is mirrored with bones that it does not have"));
        }
        Ok(Self::new(skeleton, &partners, Quat::from_vec4(members.vector("mirrorAxis")?)))
    }

    /// A mirror for a skeleton that looks the same from both sides at rest.
    ///
    /// `partners` has the bone on the other side for each bone. Bones without an entry, or whose entry is no bone of the
    /// skeleton, are their own. `axis` is half a turn about the axis along which the model is mirrored.
    pub fn new(skeleton: &Skeleton, partners: &[usize], axis: Quat) -> Self {
        let rest = skeleton.rest_pose().in_model(skeleton).bones;
        let bones = skeleton.bones().iter().enumerate().map(|(index, bone)| {
            let partner = partners.get(index).copied().filter(|&partner| partner < rest.len()).unwrap_or(index);
            let half_turn = rest[index].rotation.conjugate() * axis * rest[partner].rotation;
            MirroredBone { parent: bone.parent, partner, half_turn: straightened(half_turn.normalize()) }
        });
        Self { axis, bones: bones.collect() }
    }

    /// The bone on the other side of one, which can be the same.
    pub fn partner(&self, bone: usize) -> Option<usize> {
        self.bones.get(bone).map(|bone| bone.partner)
    }

    /// The pose with both sides swapped. Bones are in the space of their parents, before and after.
    ///
    /// Bones that are on the other side of none stay as they are.
    #[must_use]
    pub fn pose(&self, pose: &Pose, kind: Mirrored) -> Pose {
        let mut mirrored = pose.clone();
        for (place, bone) in pose.bones.iter().zip(&self.bones) {
            if let Some(target) = mirrored.bones.get_mut(bone.partner) {
                *target = self.place(place, bone.partner, kind);
            }
        }
        mirrored
    }

    /// The bone on the other side of one, and where it has to be if this one is at `place`.
    pub(crate) fn bone(&self, bone: usize, place: &Placement, kind: Mirrored) -> Option<(usize, Placement)> {
        let partner = self.partner(bone)?;
        Some((partner, self.place(place, partner, kind)))
    }

    /// The way that the whole actor moves, mirrored.
    #[must_use]
    pub fn motion(&self, motion: &Placement) -> Placement {
        mirrored(motion, self.axis, self.axis)
    }

    /// Where `bone` has to be if its partner is at `place`, both in the space of their parents.
    ///
    /// `bone` has to be one of the skeleton.
    pub(crate) fn place(&self, place: &Placement, bone: usize, kind: Mirrored) -> Placement {
        let MirroredBone { parent, half_turn, .. } = self.bones[bone];
        let around = parent.map_or(self.axis, |parent| self.bones[parent].half_turn);
        mirrored(
            place,
            around,
            match kind {
                Mirrored::Places => half_turn,
                Mirrored::Additions => around,
            },
        )
    }
}

/// Mirrors a placement: `around` is the half turn of the mirror in the space around it, and `inside` that in its own.
fn mirrored(place: &Placement, around: Quat, inside: Quat) -> Placement {
    Placement {
        translation: -turned(around, place.translation),
        rotation: around * (place.rotation * inside.conjugate()),
        scale: place.scale,
    }
}

/// The first rotation by quarters of a turn that is near this one, or this one if there is none. So skeletons that are not
/// quite the same on both sides are mirrored as if they were.
fn straightened(rotation: Quat) -> Quat {
    /// The cosine of half the angle up to which two rotations are near, which is about 52 degrees.
    const NEAR: f32 = 1.0 - 0.1;
    const HALF: f32 = 0.5;
    const ROOT: f32 = FRAC_1_SQRT_2;
    /// All 24 that there are. Some rotations are near two of them, so their order matters.
    const QUARTERS: [[f32; 4]; 24] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
        [ROOT, ROOT, 0.0, 0.0],
        [ROOT, -ROOT, 0.0, 0.0],
        [0.0, ROOT, ROOT, 0.0],
        [0.0, ROOT, -ROOT, 0.0],
        [0.0, 0.0, ROOT, ROOT],
        [0.0, 0.0, ROOT, -ROOT],
        [ROOT, 0.0, ROOT, 0.0],
        [ROOT, 0.0, -ROOT, 0.0],
        [0.0, ROOT, 0.0, ROOT],
        [0.0, ROOT, 0.0, -ROOT],
        [ROOT, 0.0, 0.0, ROOT],
        [ROOT, 0.0, 0.0, -ROOT],
        [HALF, HALF, HALF, HALF],
        [HALF, HALF, HALF, -HALF],
        [HALF, HALF, -HALF, HALF],
        [HALF, HALF, -HALF, -HALF],
        [HALF, -HALF, HALF, HALF],
        [HALF, -HALF, HALF, -HALF],
        [HALF, -HALF, -HALF, HALF],
        [HALF, -HALF, -HALF, -HALF],
    ];
    let mut quarters = QUARTERS.into_iter().map(Quat::from_array);
    quarters.find(|quarter| quarter.dot(rotation).abs() >= NEAR).unwrap_or(rotation)
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use glam::{Quat, Vec3};

    use super::{Mirror, Mirrored, straightened};
    use crate::{
        pose::{Placement, Pose},
        skeleton::{Bone, Skeleton},
    };

    /// Half a turn about x, which is the axis from left to right.
    const ACROSS: Quat = Quat::from_xyzw(1.0, 0.0, 0.0, 0.0);

    /// A body with an arm on each side, whose axes point away from the body.
    fn skeleton() -> Skeleton {
        let bone = |parent, x: f32, rotation| Bone {
            name: Name::new("bone"),
            parent,
            rest: Placement { translation: Vec3::X * x, rotation, ..Placement::IDENTITY },
            is_position_locked: false,
        };
        let left = Quat::from_rotation_z(std::f32::consts::PI);
        Skeleton::of(vec![
            bone(None, 0.0, Quat::IDENTITY),
            bone(Some(0), 1.0, Quat::IDENTITY),
            bone(Some(0), -1.0, left),
        ])
    }

    fn is_near(one: &Placement, other: &Placement) -> bool {
        one.translation.abs_diff_eq(other.translation, 1e-6) && one.rotation.dot(other.rotation).abs() > 1.0 - 1e-6
    }

    #[test]
    fn a_raised_arm_changes_sides() {
        let skeleton = skeleton();
        let mirror = Mirror::new(&skeleton, &[0, 2, 1], ACROSS);
        let hand = Vec3::X;
        let mut pose = skeleton.rest_pose();
        // The arm on the right points up and a little forward.
        pose.bones[1].rotation = Quat::from_rotation_arc(Vec3::X, Vec3::new(0.0, 0.6, 0.8));
        let before = pose.in_model(&skeleton).bones;
        let after = mirror.pose(&pose, Mirrored::Places).in_model(&skeleton).bones;
        let place = |bones: &[Placement], bone: usize| bones[bone].translation + bones[bone].rotation * hand;
        assert!(place(&before, 1).abs_diff_eq(Vec3::new(1.0, 0.6, 0.8), 1e-6));
        assert!(place(&after, 2).abs_diff_eq(Vec3::new(-1.0, 0.6, 0.8), 1e-6), "{after:?}");
        assert!(place(&after, 1).abs_diff_eq(Vec3::new(2.0, 0.0, 0.0), 1e-6), "{after:?}");
    }

    #[test]
    fn two_mirrors_undo_each_other() {
        let skeleton = skeleton();
        let mirror = Mirror::new(&skeleton, &[0, 2, 1], ACROSS);
        let place = Placement {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::from_rotation_y(1.0),
            ..Placement::IDENTITY
        };
        let pose = Pose { bones: vec![place; 3] };
        for kind in [Mirrored::Places, Mirrored::Additions] {
            let twice = mirror.pose(&mirror.pose(&pose, kind), kind);
            assert!(twice.bones.iter().all(|twice| is_near(twice, &place)), "{kind:?}: {twice:?}");
        }
        assert!(is_near(&mirror.motion(&mirror.motion(&place)), &place));
    }

    #[test]
    fn motion_to_the_right_goes_to_the_left() {
        let mirror = Mirror::new(&skeleton(), &[], ACROSS);
        let place = Placement {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::from_rotation_z(0.5),
            ..Placement::IDENTITY
        };
        let expected =
            Placement { translation: Vec3::new(-1.0, 2.0, 3.0), rotation: Quat::from_rotation_z(-0.5), ..place };
        assert!(is_near(&mirror.motion(&place), &expected), "{:?}", mirror.motion(&place));
        assert_eq!(mirror.partner(1), Some(1));
        assert_eq!(mirror.partner(3), None);
    }

    #[test]
    fn only_rotations_near_a_quarter_are_straightened() {
        assert_eq!(straightened(Quat::from_rotation_x(0.1)), Quat::IDENTITY);
        let between = Quat::from_scaled_axis(Vec3::ONE.normalize() * 1.0);
        assert_eq!(straightened(between), between);
    }
}
