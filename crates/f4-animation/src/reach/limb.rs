//! Arms and legs: two bones with a hinge between them, and what is at their end.

use std::f32::consts::PI;

use glam::{Quat, Vec3};

use crate::{
    pose::{Placement, turned},
    reach::{Children, MovingPose, turn},
};

/// An arm or a leg.
///
/// The upper bone turns in any direction, and the lower one only about the hinge, as at an elbow or a knee.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    /// The bone at the shoulder or hip.
    pub upper: usize,
    /// The bone at the elbow or knee. It hangs from the upper one.
    pub lower: usize,
    /// The hand or foot. It hangs from the lower bone.
    pub end: usize,
    /// A bone that keeps its place beside the upper one, if there is one.
    pub upper_twist: Option<usize>,
    /// A bone that keeps its place beside the lower one, if there is one.
    pub lower_twist: Option<usize>,
    /// The axis of the hinge in the space of the lower bone, with a length of 1.
    pub hinge: Vec3,
    /// The smallest angle between the two bones: 0 if the limb can fold completely.
    pub min_angle: f32,
    /// The largest angle between the two bones: half a turn if the limb can be straight.
    pub max_angle: f32,
    /// By how much the angle of the hinge may change at once, if that is limited.
    pub max_bend: Option<f32>,
    /// The point that is to reach the goal, and how it is turned, in the space of the end. This is for example the palm
    /// of a hand. Its size does not matter.
    pub grip: Placement,
}

/// What the end of a [`Limb`] is to reach, in the space of the model.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Goal {
    /// Where it is to be, if that matters.
    pub place: Option<Vec3>,
    /// How it is to be turned, if that matters.
    pub rotation: Option<Quat>,
}

/// How much of the way to the goal each bone goes: 0 if it stays as it is, and 1 for all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength {
    /// The upper bone.
    pub upper: f32,
    /// The lower bone.
    pub lower: f32,
    /// The end.
    pub end: f32,
}

impl Strength {
    /// The same for all three.
    pub fn of(all: f32) -> Self {
        Self { upper: all, lower: all, end: all }
    }
}

impl Limb {
    /// A limb of these bones that can be bent and stretched as far as possible, whose end itself reaches the goal.
    pub fn new(upper: usize, lower: usize, end: usize, hinge: Vec3) -> Self {
        Self {
            upper,
            lower,
            end,
            upper_twist: None,
            lower_twist: None,
            hinge,
            min_angle: 0.0,
            max_angle: PI,
            max_bend: None,
            grip: Placement::IDENTITY,
        }
    }

    /// Moves the limb so that its end comes as near to the goal as it can.
    ///
    /// First the hinge bends until the end is as far from the upper bone as the goal is. Then the upper bone turns toward
    /// the goal. A goal that is too far away is pointed at with a stretched limb.
    ///
    /// # Panics
    ///
    /// If the skeleton does not have one of the bones, see [`MovingPose::has`].
    pub fn reach(&self, goal: &Goal, strength: Strength, pose: &mut MovingPose) {
        if goal.place.is_none() && goal.rotation.is_none() {
            return;
        }
        let twists = [(self.upper, self.upper_twist), (self.lower, self.lower_twist)];
        let twists = twists.map(|(bone, twist)| {
            twist.map(|twist| (bone, twist, pose.in_model(bone).inverse() * pose.in_model(twist)))
        });

        let end_rotation = goal.rotation.map(|rotation| rotation * self.grip.rotation.conjugate());
        if let Some(place) = goal.place {
            // If the rotation of the end is known, so is where the end itself has to be.
            let (target, tip) = match end_rotation {
                Some(rotation) => (place - turned(rotation, self.grip.translation), Vec3::ZERO),
                None => (place, self.grip.translation),
            };
            self.bend(target, tip, strength.lower, pose);
            self.point(target, tip, strength.upper, pose);
        }
        if let Some(rotation) = end_rotation {
            let end = pose.in_model(self.end);
            let rotation = end.rotation.slerp(rotation, strength.end).normalize();
            pose.set_in_model(self.end, Placement { rotation, ..end }, Children::Follow);
        }

        for (bone, twist, beside) in twists.into_iter().flatten() {
            let place = pose.in_model(bone) * beside;
            pose.set_in_model(twist, place, Children::Follow);
        }
    }

    /// Bends the hinge until `tip`, a point in the space of the end, is as far from the upper bone as the target is.
    fn bend(&self, target: Vec3, tip: Vec3, strength: f32, pose: &mut MovingPose) {
        let start = pose.in_model(self.upper).translation;
        let lower = pose.in_model(self.lower);
        let tip = pose.in_model(self.end).point(tip);
        let rotation = lower.rotation.normalize();
        let hinge = turned(rotation, self.hinge);

        // The hinge moves the tip in a plane. What is along the axis stays as it is. The original takes the difference of
        // the two parts along it and not their sum, so that it misses the distance a little if neither is 0.
        let (upper, along_upper) = split(lower.translation - start, hinge);
        let (fore, along_fore) = split(tip - lower.translation, hinge);
        let in_plane = start.distance_squared(target) - (along_upper - along_fore).length_squared();

        let product = 2.0 * upper.length() * fore.length();
        let cosine = (upper.length_squared() + fore.length_squared() - in_plane) / product;
        if !cosine.is_finite() {
            // One of the two has no length, so that bending changes nothing.
            return;
        }
        let wanted = cosine.clamp(-1.0, 1.0).acos().max(self.min_angle).min(self.max_angle);
        let current = (-upper.normalize()).dot(fore.normalize()).clamp(-1.0, 1.0).acos();
        let change = wanted - current;
        let change = self.max_bend.map_or(change, |max| change.max(-max).min(max));

        let bend = Quat::from_axis_angle(hinge.normalize_or_zero(), change * strength);
        let rotation = (bend * rotation).normalize();
        pose.set_in_model(self.lower, Placement { rotation, ..lower }, Children::Follow);
    }

    /// Turns the upper bone so that `tip`, a point in the space of the end, is in the direction of the target.
    fn point(&self, target: Vec3, tip: Vec3, strength: f32, pose: &mut MovingPose) {
        let upper = pose.in_model(self.upper);
        let tip = pose.in_model(self.end).point(tip);
        let [current, wanted] = [tip, target].map(|place| (place - upper.translation).normalize_or_zero());
        let rotation = (turn::part(current, wanted, strength) * upper.rotation).normalize();
        pose.set_in_model(self.upper, Placement { rotation, ..upper }, Children::Follow);
    }
}

/// What is at a right angle to an axis, and what is along it.
fn split(vector: Vec3, axis: Vec3) -> (Vec3, Vec3) {
    let along = axis * vector.dot(axis);
    (vector - along, along)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use f4_core::name::Name;
    use glam::{Quat, Vec3};

    use super::{Goal, Limb, Strength};
    use crate::{
        pose::Placement,
        reach::MovingPose,
        skeleton::{Bone, Skeleton},
    };

    /// A shoulder at (0, 0, 10), then elbow and hand, each 3 further along x, and a bone beside the upper arm.
    fn skeleton() -> Skeleton {
        let bone = |parent, place: [f32; 3]| Bone {
            name: Name::new("bone"),
            parent,
            rest: Placement { translation: place.into(), ..Placement::IDENTITY },
            is_position_locked: false,
        };
        let along = [3.0, 0.0, 0.0];
        Skeleton::of(vec![
            bone(None, [0.0, 0.0, 10.0]),
            bone(Some(0), along),
            bone(Some(1), along),
            bone(None, [1.0; 3]),
        ])
    }

    /// An arm whose elbow bends about z.
    fn arm() -> Limb {
        Limb::new(0, 1, 2, Vec3::Z)
    }

    fn reached(limb: &Limb, goal: &Goal, strength: f32) -> Vec<Placement> {
        let skeleton = skeleton();
        let mut pose = MovingPose::new(&skeleton, &skeleton.rest_pose());
        limb.reach(goal, Strength::of(strength), &mut pose);
        pose.into_model().bones
    }

    fn place(x: f32, y: f32, z: f32) -> Goal {
        Goal { place: Some(Vec3::new(x, y, z)), rotation: None }
    }

    #[test]
    fn a_hand_reaches_what_is_near() {
        for goal in [Vec3::new(1.0, 2.0, 12.0), Vec3::new(-4.0, 0.0, 9.0), Vec3::new(0.0, -5.0, 10.0)] {
            let bones = reached(&arm(), &Goal { place: Some(goal), rotation: None }, 1.0);
            assert!(bones[2].translation.abs_diff_eq(goal, 1e-3), "{goal}: {bones:?}");
            assert!((bones[1].translation.distance(bones[0].translation) - 3.0).abs() < 1e-4);
        }
    }

    #[test]
    fn a_hand_points_at_what_is_too_far() {
        let bones = reached(&arm(), &place(0.0, 20.0, 10.0), 1.0);
        assert!(bones[2].translation.abs_diff_eq(Vec3::new(0.0, 6.0, 10.0), 1e-2), "{bones:?}");
    }

    #[test]
    fn a_hinge_keeps_its_limits() {
        let goal = place(0.0, 3.0, 10.0);
        let distance = |limb: &Limb| {
            let bones = reached(limb, &goal, 1.0);
            bones[2].translation.distance(bones[0].translation)
        };
        // At a right angle, the hand is as far away as the diagonal of a square.
        let diagonal = 3.0 * 2.0_f32.sqrt();
        assert!((distance(&arm()) - 3.0).abs() < 1e-3);
        assert!((distance(&Limb { min_angle: FRAC_PI_2, ..arm() }) - diagonal).abs() < 1e-3);
        assert!((distance(&Limb { max_bend: Some(FRAC_PI_2), ..arm() }) - diagonal).abs() < 1e-3);
        let far = Limb { max_angle: FRAC_PI_2, ..arm() };
        let bones = reached(&far, &place(0.0, 20.0, 10.0), 1.0);
        assert!((bones[2].translation.distance(bones[0].translation) - diagonal).abs() < 1e-3);
    }

    #[test]
    fn a_grip_reaches_the_goal_and_not_the_hand() {
        let grip = Placement {
            translation: Vec3::new(0.5, 0.0, -1.0),
            rotation: Quat::from_rotation_x(1.0),
            ..Placement::IDENTITY
        };
        let goal = Goal { rotation: Some(Quat::from_rotation_y(0.7)), ..place(2.0, 2.0, 11.0) };
        let hand = reached(&Limb { grip, ..arm() }, &goal, 1.0)[2];
        let held = hand * grip;
        assert!(held.translation.abs_diff_eq(Vec3::new(2.0, 2.0, 11.0), 1e-3), "{held:?}");
        assert!(held.rotation.dot(Quat::from_rotation_y(0.7)).abs() > 1.0 - 1e-5, "{held:?}");
        // Without a rotation, the hand turns with the arm.
        let hand = reached(&Limb { grip, ..arm() }, &place(2.0, 2.0, 11.0), 1.0)[2];
        assert!((hand * grip).translation.abs_diff_eq(Vec3::new(2.0, 2.0, 11.0), 1e-2), "{hand:?}");
    }

    #[test]
    fn twist_bones_keep_their_place_beside_the_limb() {
        let limb = Limb { upper_twist: Some(3), ..arm() };
        let rest = skeleton().rest_pose().bones;
        let bones = reached(&limb, &place(0.0, 5.0, 10.0), 1.0);
        let [before, after] = [rest[0].inverse() * rest[3], bones[0].inverse() * bones[3]];
        assert!(before.translation.abs_diff_eq(after.translation, 1e-4), "{before:?}, then {after:?}");
        assert!(bones[3].translation.distance(rest[3].translation) > 1.0);
    }

    #[test]
    fn without_strength_or_goal_nothing_moves() {
        let rest = reached(&arm(), &Goal::default(), 1.0);
        let weak = reached(&arm(), &place(0.0, 5.0, 10.0), 0.0);
        assert!(rest.iter().zip(&weak).all(|(a, b)| a.translation.abs_diff_eq(b.translation, 1e-5)), "{weak:?}");
    }

    #[test]
    fn a_limb_without_length_only_points() {
        let limb = Limb { lower: 0, ..arm() };
        let bones = reached(&limb, &place(0.0, 20.0, 10.0), 1.0);
        assert!(bones[2].translation.abs_diff_eq(Vec3::new(0.0, 6.0, 10.0), 1e-2), "{bones:?}");
        assert!((bones[0].rotation.angle_between(Quat::IDENTITY) - PI / 2.0).abs() < 1e-3);
    }
}
