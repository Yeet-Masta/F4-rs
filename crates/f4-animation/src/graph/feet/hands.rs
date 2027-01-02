//! Hands that hold on to something, such as the left one to a rifle that the right one carries.

use f4_formats::Result;
use glam::Vec4Swizzles;

use super::controls::{Grip, HandControls};
use crate::{
    graph::{Played, Project, curve::Curve},
    members::Members,
    pose::Placement,
    reach::{Goal, Limb, MovingPose, Strength},
    skeleton::Skeleton,
};

/// The arms of a character that can reach for something.
#[derive(Clone, Debug)]
pub struct HandsInfo {
    curve: Curve,
    arms: Box<[Arm]>,
}

#[derive(Clone, Copy, Debug)]
struct Arm {
    limb: Limb,
    /// Whether the place and the rotation of what it holds count.
    takes_place: bool,
    takes_rotation: bool,
}

/// The hands of a character. [`Hands::hold`] lets them hold on to what its graph says.
#[derive(Clone, Debug)]
pub struct Hands {
    info: HandsInfo,
    skeleton: Skeleton,
    states: Vec<Hand>,
}

/// What a hand remembers.
#[derive(Clone, Copy, Debug)]
struct Hand {
    /// Where the hand goes, in the space of the model.
    goal: Placement,
    /// How much of the way there it is, and how long the whole way takes there and back.
    part: f32,
    fade_in: f32,
    fade_out: f32,
    /// How much the graph meant it before.
    last: f32,
}

impl Hand {
    const FREE: Self = Self { goal: Placement::IDENTITY, part: 0.0, fade_in: 0.0, fade_out: 0.0, last: 0.0 };

    fn fade(&mut self, goal: f32, seconds: f32) {
        let step = |whole: f32| if whole == 0.0 { f32::INFINITY } else { seconds / whole };
        self.part = if goal > self.part {
            (self.part + step(self.fade_in)).min(goal)
        } else {
            (self.part - step(self.fade_out)).max(goal)
        };
    }
}

impl HandsInfo {
    /// Reads a `hkbHandIkDriverInfo`.
    pub fn read(members: Members, skeleton: &Skeleton) -> Result<Self> {
        let arms = members.objects("hands")?.into_iter().map(Members).map(|hand| {
            let mut bones = ["shoulderIndex", "elbowIndex", "wristIndex"].map(|name| hand.count(name));
            let count = skeleton.bones().len();
            if let Some(bone) = bones.iter().flatten().find(|bone| **bone >= count) {
                return Err(hand.invalid(format!("there is no bone {bone}")));
            }
            let mut bone = |index: usize| std::mem::replace(&mut bones[index], Ok(0));
            let hinge = hand.vector("elbowAxisLS")?.xyz();
            Ok(Arm {
                limb: Limb {
                    min_angle: hand.real("minElbowAngleDegrees")?.to_radians(),
                    max_angle: hand.real("maxElbowAngleDegrees")?.to_radians(),
                    ..Limb::new(bone(0)?, bone(1)?, bone(2)?, hinge)
                },
                takes_place: hand.flag("enforceEndPosition")?,
                takes_rotation: hand.flag("enforceEndRotation")?,
            })
        });
        Ok(Self { curve: Curve::from_number(members.integer("fadeInOutCurve")?), arms: arms.collect::<Result<_>>()? })
    }
}

impl Hands {
    /// The hands of a character of a project, if they can hold something.
    #[must_use]
    pub fn new(project: &Project) -> Option<Self> {
        let info = project.body.hands.clone()?;
        let states = vec![Hand::FREE; info.arms.len()];
        Some(Self { info, skeleton: project.body.skeleton.clone(), states })
    }

    /// Moves the hands to what they hold. Call it after each step of the graph, and after the feet.
    pub fn hold(&mut self, played: &mut Played, seconds: f32) {
        let mut pose = MovingPose::new(&self.skeleton, &played.pose);
        let count = self.skeleton.bones().len();
        for (index, (arm, state)) in self.info.arms.iter().zip(&mut self.states).enumerate() {
            let mut part = 0.0;
            if let Some((weight, control)) = played.controls.hands.get(index).copied().flatten() {
                // While something else takes over, a hand stays where it was.
                if state.last <= weight {
                    let HandControls { fade_in, fade_out, .. } = control;
                    (state.fade_in, state.fade_out) = (fade_in, fade_out);
                    let held = match control.target {
                        Grip::Nothing => None,
                        Grip::Character => Some(Placement::IDENTITY),
                        Grip::Bone(bone) => (bone < count).then(|| pose.in_model(bone)),
                    };
                    if let Some(held) = held {
                        (state.goal, part) = (held, control.part);
                    }
                }
                state.last = weight;
            }
            state.fade(part, seconds);
            if state.part <= 0.0 {
                *state = Hand::FREE;
                continue;
            }
            let goal = Goal {
                place: arm.takes_place.then_some(state.goal.translation),
                rotation: arm.takes_rotation.then(|| state.goal.rotation.normalize()),
            };
            arm.limb.reach(&goal, Strength::of(self.info.curve.at(state.part)), &mut pose);
        }
        played.pose = pose.into_pose();
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use glam::{Quat, Vec3};

    use super::*;
    use crate::{graph::feet::Controls, skeleton::Bone};

    /// An arm that is bent a little, with a hand that reaches 2 at most, and a weapon.
    fn hands() -> Hands {
        let bone = |parent, place| Bone {
            name: Name::new("bone"),
            parent,
            rest: Placement { translation: place, ..Placement::IDENTITY },
            is_position_locked: false,
        };
        let skeleton = Skeleton::of(vec![
            bone(None, Vec3::ZERO),
            bone(Some(0), Vec3::new(0.6, 0.8, 0.0)),
            bone(Some(1), Vec3::new(-0.6, 0.8, 0.0)),
            bone(None, Vec3::new(1.0, 1.0, 0.0)),
        ]);
        let limb = Limb { max_angle: std::f32::consts::PI, ..Limb::new(0, 1, 2, -Vec3::Z) };
        let arm = Arm { limb, takes_place: true, takes_rotation: true };
        Hands { info: HandsInfo { curve: Curve::Linear, arms: Box::new([arm]) }, skeleton, states: vec![Hand::FREE] }
    }

    /// Where the hand is after a step in which the graph lets it hold something with a weight.
    fn step(hands: &mut Hands, held: Option<(f32, Grip)>, seconds: f32) -> Placement {
        let mut controls = Controls::default();
        controls.hands[0] = held.map(|(weight, target)| {
            (weight, HandControls { hand: 0, is_on: true, target, part: 1.0, fade_in: 1.0, fade_out: 0.5 })
        });
        let mut pose = hands.skeleton.rest_pose();
        pose.bones[3].rotation = Quat::from_rotation_z(0.5);
        let mut played = Played { events: Vec::new(), motion: Placement::IDENTITY, pose, controls };
        hands.hold(&mut played, seconds);
        played.pose.in_model(&hands.skeleton).bones[2]
    }

    #[test]
    fn a_hand_comes_to_what_it_holds_and_lets_go() {
        let mut hands = hands();
        let (free, weapon) = (Vec3::Y * 1.6, Vec3::new(1.0, 1.0, 0.0));
        let far: Vec<f32> =
            (0..4).map(|_| step(&mut hands, Some((1.0, Grip::Bone(3))), 0.25).translation.distance(weapon)).collect();
        assert!(far.is_sorted_by(|one, next| one > next) && far[3] < 1e-3, "{far:?}");
        let held = step(&mut hands, Some((1.0, Grip::Bone(3))), 0.25);
        assert!(held.rotation.abs_diff_eq(Quat::from_rotation_z(0.5), 1e-3), "{held:?}");
        // Back is twice as fast.
        assert!(step(&mut hands, None, 0.25).translation.distance(free) > 0.1);
        assert!(step(&mut hands, None, 0.25).translation.abs_diff_eq(free, 1e-5));
    }

    #[test]
    fn a_hand_that_holds_nothing_stays_free() {
        let mut hands = hands();
        for held in [None, Some((1.0, Grip::Nothing)), Some((1.0, Grip::Bone(99)))] {
            assert!(step(&mut hands, held, 1.0).translation.abs_diff_eq(Vec3::Y * 1.6, 1e-6), "{held:?}");
        }
    }

    #[test]
    fn a_hand_begins_to_let_go_while_something_else_takes_over() {
        let mut hands = hands();
        let (weapon, held) = (Vec3::new(1.0, 1.0, 0.0), Grip::Bone(3));
        assert!(step(&mut hands, Some((0.5, held)), 1.0).translation.abs_diff_eq(weapon, 1e-3));
        // More of it is as good, and less is not.
        assert!(step(&mut hands, Some((1.0, held)), 0.25).translation.abs_diff_eq(weapon, 1e-3));
        assert!(step(&mut hands, Some((0.75, held)), 0.25).translation.distance(weapon) > 0.1);
    }
}
