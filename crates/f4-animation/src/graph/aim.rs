//! Modifiers that turn and move bones after something has played, such as those for looking and aiming at something.

mod direct;
mod jiggle;
mod look;
mod swap;
#[cfg(test)]
mod tests;
mod travel;
mod twist;

use std::sync::Arc;

use f4_formats::{Result, hkx::Value};
use glam::{Quat, Vec3, Vec3Swizzles};

pub use self::travel::Passing;
use self::{
    direct::Direct,
    jiggle::Jiggle,
    look::Look,
    swap::{LimbCycle, Swap},
    travel::{Carry, Pass},
    twist::{RootTwist, SpineTwist, Twist},
};
use super::{
    blend::Output,
    expression::angle,
    feet::{FootControls, Gain, Grip, HandControls, HandSetting},
    modifier::gain_in,
    names::LocalEvent,
    node::Signal,
    project::Body,
    read,
    variables::Slot,
};
use crate::{
    members::Members,
    mirror::Mirror,
    pose::{Placement, turned},
    skeleton::Skeleton,
};

/// What is around a character, in the world. Modifiers look and aim at it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Around {
    /// Where the character is, and how it is turned.
    pub place: Placement,
    /// What the head looks at, or nothing if it looks ahead.
    pub look: Option<Vec3>,
    /// What a weapon points at, or nothing if the character does not aim.
    pub aim: Option<Vec3>,
    /// The weapon of whomever the head follows. Something can point at that in place of [`aim`](Self::aim).
    pub watched_weapon: Option<Vec3>,
    /// What the character was told to point at if it does not aim, as a spotlight is in its cell.
    pub appointed: Option<Vec3>,
    /// What the character flies past, if it can. For a vertibird this is the camera, unless the player is in it.
    pub passing: Option<Passing>,
}

/// What a modifier can use while it works.
#[derive(Clone, Copy, Debug)]
pub(super) struct Surroundings<'a> {
    pub skeleton: &'a Skeleton,
    /// What swaps left and right, if the character has it.
    pub mirror: Option<&'a Mirror>,
    pub around: &'a Around,
    /// Whether the modifier is turned on.
    pub is_enabled: bool,
    /// How long that what the modifier changes plays, in seconds, or 0 if that is not known.
    pub played: f32,
}

impl<'a> Surroundings<'a> {
    pub fn new(body: &'a Body, around: &'a Around, is_enabled: bool) -> Self {
        Self { skeleton: &body.skeleton, mirror: body.mirror.as_ref(), around, is_enabled, played: 0.0 }
    }
}

/// A modifier that changes bones, with what it remembers.
#[derive(Clone, Debug)]
pub(super) enum BoneModifier {
    Look(Box<Look>),
    Direct(Box<Direct>),
    /// Keeps the pose for one of the two above, which then starts from it.
    Capture(Capture),
    Twist(Twist),
    RootTwist(RootTwist),
    SpineTwist(Box<SpineTwist>),
    Jiggle(Jiggle),
    Swap(Swap),
    LimbCycle(LimbCycle),
    Carry(Box<Carry>),
    Pass(Pass),
    /// Says how the feet stand on the ground, which happens after everything has played.
    Feet(Box<FootControls>),
    /// Says what the hands hold, in the same way.
    Hands(Box<[HandControls]>),
    /// Tells a variable which bone a hand can hold.
    Grip {
        bone: i16,
        grip: Grip,
    },
}

/// See [`BoneModifier::Capture`].
#[derive(Clone, Copy, Debug)]
pub(super) struct Capture {
    wanted: Option<LocalEvent>,
    is_at_start: bool,
    is_for: CaptureFor,
    is_due: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureFor {
    Look,
    Direct,
}

/// A number in such a modifier that a variable can be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Look(look::Setting),
    Direct(direct::Setting),
    Twist(twist::Setting),
    Carry(travel::Setting),
    /// Something about a group of bones that jiggles, by the number of the group.
    Jiggled(usize, jiggle::Setting),
    Limbs,
    Feet(Gain),
    /// Something about one of the hands.
    Hand(usize, HandSetting),
    GripBone,
    Grip,
}

/// How far something is turned to the left and upward, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Angles {
    heading: f32,
    pitch: f32,
}

/// An angle for each side.
#[derive(Clone, Copy, Debug, Default)]
struct Sides {
    left: f32,
    right: f32,
    up: f32,
    down: f32,
}

/// How much of the way to a goal goes by in a thirtieth of a second.
#[derive(Clone, Copy, Debug)]
struct Gains {
    gain: f32,
    /// How much of the way to this gain goes by, as it begins slowly.
    lead_in: f32,
}

impl Gains {
    fn read(members: Members, gain: &str, lead_in: &str) -> Result<Self> {
        Ok(Self { gain: members.real(gain)?, lead_in: members.real(lead_in)? })
    }

    /// The gain of the next step, if that of the last one was `current`.
    fn follow(self, current: f32, seconds: f32) -> f32 {
        current + (gain_in(self.gain, seconds) - current) * gain_in(self.lead_in, seconds)
    }
}

impl Sides {
    fn read(members: Members, [left, right, up, down]: [&str; 4]) -> Result<Self> {
        Ok(Self {
            left: members.real(left)?,
            right: members.real(right)?,
            up: members.real(up)?,
            down: members.real(down)?,
        })
    }
}

impl Setting {
    /// The setting that a path in a file means, for classes of these modifiers.
    pub fn find(class: &str, path: &str) -> Option<Self> {
        match class {
            "BSLookAtModifier" => look::Setting::find(path).map(Self::Look),
            "BSDirectAtModifier" => direct::Setting::find(path).map(Self::Direct),
            "hkbTwistModifier" | "BSRootTwistModifier" | "BSReverseSpineTwistModifier" => {
                twist::Setting::find(path).map(Self::Twist)
            }
            "hkbFootIkControlsModifier" => Gain::find(path).map(Self::Feet),
            "hkbHandIkControlsModifier" => HandSetting::find(path).map(|(hand, setting)| Self::Hand(hand, setting)),
            "hkbGetHandleOnBoneModifier" => match path {
                "animationBoneIndex" => Some(Self::GripBone),
                "handleOut" => Some(Self::Grip),
                _ => None,
            },
            "BSTweenerModifier" => travel::Setting::find(path).map(Self::Carry),
            "BSLimbCycleModifier" => (path == "limbBoneIndexA").then_some(Self::Limbs),
            _ => None,
        }
    }

    /// The same for a group of bones that jiggles, which has settings of its own.
    pub fn find_jiggled(group: usize, path: &str) -> Option<Self> {
        jiggle::Setting::find(path).map(|setting| Self::Jiggled(group, setting))
    }

    /// Whether variables follow it, and not the other way round.
    pub fn is_output(self) -> bool {
        match self {
            Self::Look(setting) => setting == look::Setting::IsOutside,
            Self::Direct(setting) => setting.is_output(),
            Self::Grip => true,
            Self::Twist(_)
            | Self::Carry(_)
            | Self::Jiggled(..)
            | Self::Limbs
            | Self::Feet(_)
            | Self::Hand(..)
            | Self::GripBone => false,
        }
    }
}

impl BoneModifier {
    /// Reads a modifier. There is none if it is of another kind. `event` gives the event of a member, and `sent` is what
    /// the modifier sends.
    pub fn read(
        members: Members,
        event: impl Fn(&str) -> Result<Option<LocalEvent>>,
        sent: Signal,
    ) -> Result<Option<Self>> {
        Ok(Some(match members.0.class_name() {
            "BSLookAtModifier" => Self::Look(Box::new(Look::read(members, event, sent)?)),
            "BSDirectAtModifier" => Self::Direct(Box::new(Direct::read(members, event)?)),
            "BSLookAtCapturePoseModifier" => Self::Capture(Capture::read(members, event, CaptureFor::Look)?),
            "BSDirectAtCapturePoseModifier" => Self::Capture(Capture::read(members, event, CaptureFor::Direct)?),
            "hkbTwistModifier" => Self::Twist(Twist::read(members)?),
            "BSRootTwistModifier" => Self::RootTwist(RootTwist::read(members)?),
            "BSReverseSpineTwistModifier" => Self::SpineTwist(Box::new(SpineTwist::read(members)?)),
            "hkbJigglerModifier" => Self::Jiggle(Jiggle::read(members)?),
            "hkbMirrorModifier" => Self::Swap(Swap::read(members)?),
            "BSLimbCycleModifier" => Self::LimbCycle(LimbCycle::read(members, event)?),
            "BSTweenerModifier" => Self::Carry(Box::new(Carry::read(members.0)?)),
            "BSPassByTargetTriggerModifier" => Self::Pass(Pass::read(members, sent)?),
            "hkbFootIkControlsModifier" => Self::Feet(Box::new(FootControls::read(members)?)),
            "hkbHandIkControlsModifier" => Self::Hands(HandControls::read_all(members)?),
            "hkbGetHandleOnBoneModifier" => {
                let number = members.integer("animationBoneIndex")?;
                let bone = number.try_into().map_err(|_| members.invalid(format!("no bone {number}")))?;
                Self::Grip { bone, grip: Grip::default() }
            }
            _ => return Ok(None),
        }))
    }

    /// A number that a variable is bound to.
    pub fn slot(&mut self, setting: Setting) -> Option<Slot<'_>> {
        match (self, setting) {
            (Self::Look(look), Setting::Look(setting)) => look.slot(setting),
            (Self::Direct(direct), Setting::Direct(setting)) => Some(direct.slot(setting)),
            (Self::Twist(twist), Setting::Twist(setting)) => twist.slot(setting),
            (Self::RootTwist(twist), Setting::Twist(twist::Setting::Angle)) => Some(Slot::Real(&mut twist.angle)),
            (Self::SpineTwist(twist), Setting::Twist(setting)) => twist.slot(setting),
            (Self::Carry(carry), Setting::Carry(setting)) => Some(carry.slot(setting)),
            (Self::Jiggle(jiggle), Setting::Jiggled(group, setting)) => jiggle.slot(group, setting),
            (Self::Feet(feet), Setting::Feet(gain)) => Some(feet.slot(gain)),
            (Self::Hands(hands), Setting::Hand(hand, setting)) => hands.get_mut(hand).map(|hand| hand.slot(setting)),
            (Self::Grip { bone, .. }, Setting::GripBone) => Some(Slot::Short(bone)),
            (Self::Grip { grip, .. }, Setting::Grip) => Some(Slot::Grip(grip)),
            (Self::LimbCycle(cycle), Setting::Limbs) => Some(Slot::Bones(&mut cycle.limbs)),
            _ => None,
        }
    }

    pub fn activate(&mut self, surroundings: &Surroundings) {
        match self {
            Self::Look(look) => look.activate(surroundings.skeleton),
            Self::Direct(direct) => direct.activate(surroundings.is_enabled),
            Self::Capture(capture) => capture.is_due = capture.is_at_start,
            Self::Twist(twist) => twist.activate(surroundings.skeleton),
            Self::Jiggle(jiggle) => jiggle.activate(),
            Self::LimbCycle(cycle) => cycle.activate(surroundings.skeleton),
            Self::Carry(carry) => carry.activate(),
            Self::Pass(pass) => pass.activate(),
            Self::Grip { bone, grip } => *grip = Grip::on(*bone),
            Self::RootTwist(_) | Self::SpineTwist(_) | Self::Swap(_) | Self::Feet(_) | Self::Hands(_) => {}
        }
    }

    pub fn deactivate(&mut self) {
        match self {
            Self::Look(look) => look.deactivate(),
            Self::Direct(direct) => direct.deactivate(),
            Self::Capture(_)
            | Self::Twist(_)
            | Self::RootTwist(_)
            | Self::SpineTwist(_)
            | Self::Jiggle(_)
            | Self::Swap(_)
            | Self::LimbCycle(_)
            | Self::Carry(_)
            | Self::Pass(_)
            | Self::Feet(_)
            | Self::Hands(_)
            | Self::Grip { .. } => {}
        }
    }

    /// Hears an event, and says whether that changed something that counts at once.
    pub fn hear(&mut self, event: LocalEvent) -> bool {
        match self {
            Self::Look(look) => look.hear(event),
            Self::Direct(direct) => direct.hear(event),
            Self::Capture(capture) => {
                let is_wanted = capture.wanted == Some(event);
                capture.is_due |= is_wanted;
                is_wanted
            }
            Self::LimbCycle(cycle) => cycle.hear(event),
            Self::Twist(_)
            | Self::RootTwist(_)
            | Self::SpineTwist(_)
            | Self::Jiggle(_)
            | Self::Swap(_)
            | Self::Carry(_)
            | Self::Pass(_)
            | Self::Feet(_)
            | Self::Hands(_)
            | Self::Grip { .. } => false,
        }
    }

    pub fn update(&mut self, seconds: f32, surroundings: &Surroundings) {
        match self {
            Self::Look(look) => look.update(seconds, surroundings.around),
            Self::Direct(direct) => direct.update(seconds, surroundings),
            Self::SpineTwist(twist) => twist.update(seconds),
            Self::Jiggle(jiggle) => jiggle.update(seconds),
            Self::Carry(carry) => carry.update(seconds, surroundings.around),
            Self::Capture(_)
            | Self::Twist(_)
            | Self::RootTwist(_)
            | Self::Swap(_)
            | Self::LimbCycle(_)
            | Self::Pass(_)
            | Self::Feet(_)
            | Self::Hands(_)
            | Self::Grip { .. } => {}
        }
    }

    /// Changes what was played, if somebody wants to know that, and gives the event that comes of it.
    pub fn modify(&mut self, output: Option<&mut Output>, surroundings: &Surroundings) -> Option<Signal> {
        if let Self::Pass(pass) = self {
            return pass.modify(surroundings.around);
        }
        let output = output?;
        let skeleton = surroundings.skeleton;
        match self {
            Self::Look(look) => return look.modify(output, skeleton),
            Self::Direct(direct) => direct.modify(output, surroundings),
            Self::Capture(capture) => capture.modify(output, skeleton),
            Self::Twist(twist) => twist.modify(output, skeleton),
            Self::RootTwist(twist) => twist.modify(output),
            Self::SpineTwist(twist) => twist.modify(output, skeleton),
            Self::Jiggle(jiggle) => jiggle.modify(output, surroundings),
            Self::Swap(swap) => swap.modify(output, surroundings),
            Self::LimbCycle(cycle) => cycle.modify(output),
            Self::Carry(carry) => carry.modify(output, surroundings),
            Self::Feet(feet) => output.controls.take_feet(**feet),
            Self::Hands(hands) => output.controls.take_hands(hands),
            Self::Pass(_) | Self::Grip { .. } => {}
        }
        None
    }
}

impl Capture {
    fn read(members: Members, event: impl Fn(&str) -> Result<Option<LocalEvent>>, is_for: CaptureFor) -> Result<Self> {
        let is_at_start = members.flag("capturePoseOnActivate")?;
        Ok(Self { wanted: event("capturePoseEventId")?, is_at_start, is_for, is_due: false })
    }

    fn modify(&mut self, output: &mut Output, skeleton: &Skeleton) {
        if !std::mem::take(&mut self.is_due) {
            return;
        }
        let pose = output.moving(skeleton).into_pose().into();
        match self.is_for {
            CaptureFor::Look => output.captured.look = Some(pose),
            CaptureFor::Direct => output.captured.direct = Some(pose),
        }
    }
}

impl Around {
    /// Something in the world as the character sees it, whose place in this step is `moved` away from where it was.
    fn seen(&self, target: Vec3) -> Vec3 {
        from_around(&self.place, target)
    }
}

/// Where a point around something is for that thing itself. Its size does not count.
fn from_around(place: &Placement, point: Vec3) -> Vec3 {
    turned(place.rotation.conjugate(), point - place.translation)
}

/// A direction after a turn.
fn pointing(rotation: Quat, direction: Vec3) -> Vec3 {
    turned(rotation, direction).normalize_or_zero()
}

/// A rotation about an axis of length 1, which has to be about as long only, as in the original.
fn about(axis: Vec3, radians: f32) -> Quat {
    let half = radians * 0.5;
    Quat::from_vec4((axis * angle::sine(half)).extend(angle::cosine(half)))
}

/// Keeps an angle that is less than a turn off within half a turn.
fn wrapped_once(radians: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let raised = if radians < -PI { radians + TAU } else { radians };
    if raised > PI { raised - TAU } else { raised }
}

/// How far to the left one has to turn from one direction to the other.
fn heading_between(from: Vec3, to: Vec3) -> f32 {
    let compass = |direction: Vec3| direction.x.atan2(direction.y);
    -wrapped_once(compass(to) - compass(from))
}

/// How far up one has to turn from one direction to the other. The original takes the flat length of the second one for
/// both.
fn pitch_between(from: Vec3, to: Vec3) -> f32 {
    let flat = to.xy().length();
    wrapped_once(to.z.atan2(flat) - from.z.atan2(flat))
}

/// The rotation that a file has in a member.
fn rotation(members: Members, name: &str) -> Result<Quat> {
    match members.0.get(name) {
        Some(Value::Quaternion(rotation)) => Ok(rotation),
        _ => Err(members.invalid(format!("no usable {name}"))),
    }
}

/// A list of bones by their numbers. It can be missing, as the character has it then.
fn bone_list(members: Members, name: &str) -> Result<Arc<[i16]>> {
    members.object(name)?.map_or_else(|| Ok(Arc::default()), |list| read::bone_numbers(Members(list)))
}

/// The number of a bone, which is negative for none.
fn bone(number: i16) -> Option<usize> {
    usize::try_from(number).ok()
}
