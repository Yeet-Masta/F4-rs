//! Twisting bones by an angle that variables give.

use std::f32::consts::PI;

use f4_formats::{Result, hkx::Value};
use glam::{Quat, Vec3, Vec4, Vec4Swizzles};

use super::{about, bone, rotation};
use crate::{
    graph::{
        blend::Output,
        variables::{Slot, limit},
    },
    members::Members,
    pose::{Placement, turned},
    skeleton::Skeleton,
};

/// Turns each bone of a chain by a part of an angle, such as a spine that leans into a curve.
#[derive(Clone, Debug)]
pub(in super::super) struct Twist {
    axis: Vec3,
    /// In degrees.
    angle: f32,
    /// The ends of the chain, in any order.
    ends: [i16; 2],
    /// Whether bones turn less the farther they are along the chain.
    is_ramped: bool,
    space: Space,
    /// Whether the turn is added to what plays, and does not replace it.
    is_added: bool,
    chain: Vec<usize>,
}

/// What the axis of a twist belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Space {
    Model,
    Parent,
    Bone,
}

/// Turns the whole body and the way that it moves.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct RootTwist {
    pub(super) angle: f32,
    /// Whether the angle is in whole turns to the other side, and not in degrees.
    is_in_turns: bool,
}

/// Turns a spine from below while the upper part of the body stays where it is, as a dog does in a curve.
#[derive(Clone, Debug)]
pub(in super::super) struct SpineTwist {
    /// The bone that the whole body hangs from.
    root: i16,
    /// Three bones along the spine. The last one and what hangs from it stay.
    spine: [i16; 3],
    /// How the root turns about the second bone, and then about the third one.
    joints: [Joint; 2],
    walk: Limits,
    run: Limits,
    speed: f32,
    spring: Spring,
}

/// A turn about a bone, with axes that are those of the model.
#[derive(Clone, Copy, Debug)]
struct Joint {
    place: Vec4,
    /// Kept as four numbers, as variables can give it.
    rotation: Vec4,
}

/// How far a [`SpineTwist`] goes at a speed.
#[derive(Clone, Copy, Debug)]
struct Limits {
    speed: f32,
    /// In degrees, and for how sharp a curve it is so much.
    degrees: f32,
    turn: f32,
}

/// Follows a number smoothly, and never goes beyond it.
#[derive(Clone, Copy, Debug)]
struct Spring {
    stiffness: f32,
    input: f32,
    now: f32,
    speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Setting {
    Angle,
    First,
    Last,
    Speed(Pace),
    MostDegrees(Pace),
    MostTurn(Pace),
    CurrentSpeed,
    Turn,
    Stiffness,
    /// The turn of a [`Joint`] by its number.
    Place(usize),
    Rotation(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Pace {
    Walk,
    Run,
}

impl Setting {
    pub(super) fn find(path: &str) -> Option<Self> {
        Some(match path {
            "twistAngle" | "rootTwistAngle" => Self::Angle,
            "startBoneIndex" => Self::First,
            "endBoneIndex" => Self::Last,
            "RunSpeed" => Self::Speed(Pace::Run),
            "WalkSpeed" => Self::Speed(Pace::Walk),
            "MaxZRotationRun" => Self::MostDegrees(Pace::Run),
            "MaxZRotationWalk" => Self::MostDegrees(Pace::Walk),
            "MaxTurnDeltaRun" => Self::MostTurn(Pace::Run),
            "MaxTurnDeltaWalk" => Self::MostTurn(Pace::Walk),
            "IN_Speed" => Self::CurrentSpeed,
            "SpringZ/IN_ValueToSmooth" => Self::Turn,
            "SpringZ/SpringConstant" => Self::Stiffness,
            "Bone0Translate" => Self::Place(0),
            "Bone1Translate" => Self::Place(1),
            "Bone0Rotate" => Self::Rotation(0),
            "Bone1Rotate" => Self::Rotation(1),
            _ => return None,
        })
    }
}

fn bone_number(members: Members, name: &str) -> Result<i16> {
    let number = members.integer(name)?;
    number.try_into().map_err(|_| members.invalid(format!("no bone {number}")))
}

impl Twist {
    pub(super) fn read(members: Members) -> Result<Self> {
        Ok(Self {
            axis: members.vector("axisOfRotation")?.xyz(),
            angle: members.real("twistAngle")?,
            ends: [bone_number(members, "startBoneIndex")?, bone_number(members, "endBoneIndex")?],
            is_ramped: members.integer("setAngleMethod")? == 1,
            space: match members.integer("rotationAxisCoordinates")? {
                0 => Space::Model,
                1 => Space::Parent,
                _ => Space::Bone,
            },
            is_added: members.flag("isAdditive")?,
            chain: Vec::new(),
        })
    }

    pub(super) fn slot(&mut self, setting: Setting) -> Option<Slot<'_>> {
        match setting {
            Setting::Angle => Some(Slot::Real(&mut self.angle)),
            Setting::First => Some(Slot::Short(&mut self.ends[0])),
            Setting::Last => Some(Slot::Short(&mut self.ends[1])),
            _ => None,
        }
    }

    /// Finds the chain, which then stays the same.
    pub(super) fn activate(&mut self, skeleton: &Skeleton) {
        let [one, other] = self.ends.map(bone);
        let chain = one.zip(other).and_then(|(one, other)| skeleton.chain(one.min(other), one.max(other)));
        self.chain = chain.unwrap_or_default();
    }

    pub(super) fn modify(&self, output: &mut Output, skeleton: &Skeleton) {
        let Some(&first) = self.chain.first() else { return };
        output.complete(skeleton);
        let bones = &mut output.pose.bones;
        let mut around = Quat::IDENTITY;
        if self.space == Space::Model {
            for parent in skeleton.ancestors(first) {
                around = bones[parent].rotation * around;
            }
        }
        for (&bone, angle) in self.chain.iter().zip(self.angles()) {
            let axis = if self.space == Space::Model { turned(around.conjugate(), self.axis) } else { self.axis };
            let turn = about(axis.normalize_or_zero(), angle);
            let rotation = &mut bones[bone].rotation;
            *rotation = match self.space {
                _ if !self.is_added => turn,
                Space::Bone => *rotation * turn,
                Space::Model | Space::Parent => turn * *rotation,
            };
            around *= *rotation;
        }
    }

    /// How far each bone of the chain turns, in radians.
    fn angles(&self) -> impl Iterator<Item = f32> {
        let part = 1.0 / self.chain.len() as f32; // skeletons are small
        let mut angle = self.angle.to_radians() * part;
        if self.is_ramped {
            angle *= part * 2.0;
        }
        (0..self.chain.len()).map(move |place| {
            if self.is_ramped {
                // The original divides what is left by the one before. So the angles of more than two bones do not add up to
                // that of the file.
                angle /= place as f32 + 0.5;
            }
            angle
        })
    }
}

impl RootTwist {
    pub(super) fn read(members: Members) -> Result<Self> {
        Ok(Self { angle: members.real("rootTwistAngle")?, is_in_turns: members.integer("twistType")? != 0 })
    }

    pub(super) fn modify(&self, output: &mut Output) {
        let radians = if self.is_in_turns { self.angle * -2.0 * PI } else { self.angle.to_radians() };
        let twist = Quat::from_rotation_z(radians);
        output.motion.translation = turned(twist, output.motion.translation);
        if let Some(root) = output.pose.bones.first_mut() {
            root.rotation *= twist;
        }
    }
}

impl SpineTwist {
    pub(super) fn read(members: Members) -> Result<Self> {
        let Some(Value::Struct(spring)) = members.0.get("SpringZ") else {
            return Err(members.invalid("no usable SpringZ"));
        };
        let spring = Members(spring);
        let joint = |bone: usize| -> Result<Joint> {
            Ok(Joint {
                place: members.vector(&format!("Bone{bone}Translate"))?,
                rotation: rotation(members, &format!("Bone{bone}Rotate"))?.into(),
            })
        };
        let limits = |pace: &str| -> Result<Limits> {
            Ok(Limits {
                speed: members.real(&format!("{pace}Speed"))?,
                degrees: members.real(&format!("MaxZRotation{pace}"))?,
                turn: members.real(&format!("MaxTurnDelta{pace}"))?,
            })
        };
        Ok(Self {
            root: bone_number(members, "COMIndex")?,
            spine: [
                bone_number(members, "Bone0Index")?,
                bone_number(members, "Bone1Index")?,
                bone_number(members, "Bone2Index")?,
            ],
            joints: [joint(0)?, joint(1)?],
            walk: limits("Walk")?,
            run: limits("Run")?,
            speed: members.real("IN_Speed")?,
            spring: Spring {
                stiffness: spring.real("SpringConstant")?,
                input: spring.real("IN_ValueToSmooth")?,
                now: 0.0,
                speed: 0.0,
            },
        })
    }

    pub(super) fn slot(&mut self, setting: Setting) -> Option<Slot<'_>> {
        Some(match setting {
            Setting::Speed(pace) => Slot::Real(&mut self.limits_mut(pace).speed),
            Setting::MostDegrees(pace) => Slot::Real(&mut self.limits_mut(pace).degrees),
            Setting::MostTurn(pace) => Slot::Real(&mut self.limits_mut(pace).turn),
            Setting::CurrentSpeed => Slot::Real(&mut self.speed),
            Setting::Turn => Slot::Real(&mut self.spring.input),
            Setting::Stiffness => Slot::Real(&mut self.spring.stiffness),
            Setting::Place(joint) => Slot::Vector(&mut self.joints.get_mut(joint)?.place),
            Setting::Rotation(joint) => Slot::Vector(&mut self.joints.get_mut(joint)?.rotation),
            Setting::Angle | Setting::First | Setting::Last => return None,
        })
    }

    fn limits_mut(&mut self, pace: Pace) -> &mut Limits {
        match pace {
            Pace::Walk => &mut self.walk,
            Pace::Run => &mut self.run,
        }
    }

    pub(super) fn update(&mut self, seconds: f32) {
        let Self { walk, run, .. } = *self;
        let range = run.speed - walk.speed;
        if range <= 0.0 {
            return;
        }
        let part = (limit(self.speed, walk.speed, run.speed) - walk.speed) / range;
        // The faster, the less, also if the file has more for running than for walking.
        let between = |walk: f32, run: f32| walk - (run - walk).abs() * part;
        self.spring.update(seconds, between(walk.degrees, run.degrees), between(walk.turn, run.turn));
    }

    pub(super) fn modify(&self, output: &mut Output, skeleton: &Skeleton) {
        let count = skeleton.bones().len();
        let find = |number| bone(number).filter(|bone| *bone < count);
        let (Some(root), [Some(lower), Some(middle), Some(upper)]) = (find(self.root), self.spine.map(find)) else {
            return;
        };
        output.complete(skeleton);
        let bones = &mut output.pose.bones;
        // Rotations between two keys of an animation are not quite as long as 1, and then another order of these products
        // gives other places.
        let below = skeleton.ancestors(lower).take_while(|parent| *parent != root);
        let between = below.fold(Placement::IDENTITY, |place, parent| bones[parent] * place);
        let lower_place = bones[root] * between * bones[lower];
        let middle_place = lower_place * bones[middle];
        let upper_place = middle_place * bones[upper];

        let [by_middle, by_upper] = self.joints;
        let bend = Quat::from_rotation_z(self.spring.now.to_radians());
        let center = Placement { translation: upper_place.translation, ..Placement::IDENTITY };
        let upper_to_middle = upper_place.inverse() * center * by_upper.turn(bend) * center.inverse() * middle_place;
        // The middle bone has turned about the upper one by now, and the axes of its own turn with it.
        let center = Placement { translation: middle_place.translation, ..Placement::IDENTITY };
        let center = upper_place * upper_to_middle * (middle_place.inverse() * center);
        let turn = by_middle.turn(Quat::from_vec4(by_middle.rotation));
        let middle_to_lower = middle_place.inverse() * center * turn * center.inverse() * lower_place;

        bones[root] = upper_place * upper_to_middle * middle_to_lower * bones[lower].inverse() * between.inverse();
        bones[middle] = middle_to_lower.inverse();
        bones[upper] = upper_to_middle.inverse();
    }
}

impl Joint {
    /// The change of places that a rotation here is.
    fn turn(self, rotation: Quat) -> Placement {
        Placement { translation: self.place.xyz(), rotation, ..Placement::IDENTITY }
    }
}

impl Spring {
    /// Goes on toward its input, of which at most `most_input` counts, for `most` in the end.
    fn update(&mut self, seconds: f32, most: f32, most_input: f32) {
        const ARRIVED: f32 = 1e-4;
        let goal = limit(-self.input, -most_input, most_input) * (most / most_input);
        let offset = self.now - goal;
        if offset.abs() <= ARRIVED {
            return;
        }
        let frequency = self.stiffness.sqrt();
        let decay = (-(frequency * seconds)).exp();
        let push = frequency * offset + self.speed;
        let left = (push * seconds + offset) * decay;
        self.now = goal + left;
        self.speed = push * decay - left * frequency;
    }
}
