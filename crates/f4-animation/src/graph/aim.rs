//! Modifiers that turn and move bones after something has played, such as those for looking and aiming at something.

mod direct;
mod look;
mod twist;

use f4_formats::{Result, hkx::Value};
use glam::{Quat, Vec3, Vec3Swizzles};

use self::{
    direct::Direct,
    look::Look,
    twist::{RootTwist, SpineTwist, Twist},
};
use super::{blend::Output, expression::angle, modifier::gain_in, names::LocalEvent, node::Signal, variables::Slot};
use crate::{
    members::Members,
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
}

/// What a modifier can use while it works.
#[derive(Clone, Copy, Debug)]
pub(super) struct Surroundings<'a> {
    pub skeleton: &'a Skeleton,
    pub around: &'a Around,
    /// Whether the modifier is turned on.
    pub is_enabled: bool,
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
            _ => None,
        }
    }

    /// Whether variables follow it, and not the other way round.
    pub fn is_output(self) -> bool {
        match self {
            Self::Look(setting) => setting == look::Setting::IsOutside,
            Self::Direct(setting) => setting.is_output(),
            Self::Twist(_) => false,
        }
    }
}

impl BoneModifier {
    /// Reads a modifier. There is none if it is of another kind. `event` gives the event of a member.
    pub fn read(
        members: Members,
        event: impl Fn(&str) -> Result<Option<LocalEvent>>,
        out_of_reach: Signal,
    ) -> Result<Option<Self>> {
        Ok(Some(match members.0.class_name() {
            "BSLookAtModifier" => Self::Look(Box::new(Look::read(members, event, out_of_reach)?)),
            "BSDirectAtModifier" => Self::Direct(Box::new(Direct::read(members, event)?)),
            "BSLookAtCapturePoseModifier" => Self::Capture(Capture::read(members, event, CaptureFor::Look)?),
            "BSDirectAtCapturePoseModifier" => Self::Capture(Capture::read(members, event, CaptureFor::Direct)?),
            "hkbTwistModifier" => Self::Twist(Twist::read(members)?),
            "BSRootTwistModifier" => Self::RootTwist(RootTwist::read(members)?),
            "BSReverseSpineTwistModifier" => Self::SpineTwist(Box::new(SpineTwist::read(members)?)),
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
            _ => None,
        }
    }

    pub fn activate(&mut self, surroundings: &Surroundings) {
        match self {
            Self::Look(look) => look.activate(surroundings.skeleton),
            Self::Direct(direct) => direct.activate(surroundings.is_enabled),
            Self::Capture(capture) => capture.is_due = capture.is_at_start,
            Self::Twist(twist) => twist.activate(surroundings.skeleton),
            Self::RootTwist(_) | Self::SpineTwist(_) => {}
        }
    }

    pub fn deactivate(&mut self) {
        match self {
            Self::Look(look) => look.deactivate(),
            Self::Direct(direct) => direct.deactivate(),
            Self::Capture(_) | Self::Twist(_) | Self::RootTwist(_) | Self::SpineTwist(_) => {}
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
            Self::Twist(_) | Self::RootTwist(_) | Self::SpineTwist(_) => false,
        }
    }

    pub fn update(&mut self, seconds: f32, surroundings: &Surroundings) {
        match self {
            Self::Look(look) => look.update(seconds, surroundings.around),
            Self::Direct(direct) => direct.update(seconds, surroundings),
            Self::SpineTwist(twist) => twist.update(seconds),
            Self::Capture(_) | Self::Twist(_) | Self::RootTwist(_) => {}
        }
    }

    /// Changes what was played, and gives the event that comes of it.
    pub fn modify(&mut self, output: &mut Output, surroundings: &Surroundings) -> Option<Signal> {
        let skeleton = surroundings.skeleton;
        match self {
            Self::Look(look) => return look.modify(output, skeleton),
            Self::Direct(direct) => direct.modify(output, surroundings),
            Self::Capture(capture) => capture.modify(output, skeleton),
            Self::Twist(twist) => twist.modify(output, skeleton),
            Self::RootTwist(twist) => twist.modify(output),
            Self::SpineTwist(twist) => twist.modify(output, skeleton),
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

/// The number of a bone, which is negative for none.
fn bone(number: i16) -> Option<usize> {
    usize::try_from(number).ok()
}
