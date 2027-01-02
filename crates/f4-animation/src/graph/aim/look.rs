//! Turning several bones, such as those of the neck and the head, so that the last one looks at something.

use std::f32::consts::FRAC_PI_2;

use f4_formats::{Result, hkx::Value};
use glam::{Quat, Vec3, Vec4, Vec4Swizzles};

use super::{Angles, Around, Gains, Sides, about, bone, from_around, pitch_between, pointing};
use crate::{
    graph::{
        blend::Output,
        expression::angle::arc_cosine,
        modifier::gain_in,
        names::LocalEvent,
        node::Signal,
        variables::{Slot, limit},
    },
    members::Members,
    pose::{Placement, Pose, turned},
    reach::{Children, MovingPose},
    skeleton::Skeleton,
};

/// Turns a chain of bones so that the last one looks at something, as far as their limits allow.
#[derive(Clone, Debug)]
pub(in super::super) struct Look {
    /// Whether bones turn as if they were in the pose at rest, or in a [captured](super::Capture) one, and only the turn
    /// is added to what plays. Otherwise they look at the target whatever plays.
    is_added: bool,
    /// Whether the limits count from straight ahead, and not from where the bones are at rest.
    has_absolute_limits: bool,
    wants: Wants,
    /// Both have to be true for it to look at anything.
    is_on: [bool; 2],
    /// Whether the head stays level if that is within its limits.
    stays_level: bool,
    /// The bone that the first one hangs on, as far as limits go.
    root: LookingBone,
    bones: Box<[LookingBone]>,
    /// Bones that turn with what the others leave over.
    eyes: Box<[LookingBone]>,
    /// Whether each bone has a limit for each side. Otherwise it has a cone.
    has_sides: bool,
    /// How far beyond the limits something may be before the character gives up, in degrees.
    tolerance: f32,
    /// Whether it goes on to look as far as it can at what is out of reach.
    goes_on: bool,
    on: Gains,
    off: Gains,
    has_gains_for_bones: bool,
    rest_gain: f32,
    /// The event after which the pose at rest counts again.
    release: Option<LocalEvent>,
    out_of_reach: Signal,
    snap: Option<LocalEvent>,
    /// What [`Wants::Given`] and [`Wants::Fixed`] mean.
    given: Vec4,
    fixed: Vec3,

    /// Whether the target is out of reach, which variables follow.
    is_outside: bool,

    was_outside: bool,
    target: Option<Vec3>,
    /// Whether bones are turned, or still on their way back.
    is_moving: bool,
    seconds: f32,
    /// Whether all bones are in the skeleton.
    fits: bool,
    is_captured: bool,
    /// How much the bones have come over to another pose to start from.
    rest_part: f32,
    snaps: bool,
}

/// What something looks at, by the number in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    /// A place in the file, which variables can give.
    Given,
    /// What the character looks at.
    Seen,
    /// Another place that variables give.
    Fixed,
}

/// A bone that turns, with its limits.
#[derive(Clone, Debug)]
struct LookingBone {
    bone: i16,
    is_on: bool,
    /// Where it looks, and what is up.
    forward: Vec4,
    up: Vec4,
    /// Whether both are axes of the bone, by their numbers.
    has_axes: bool,
    axes: [usize; 2],
    /// In degrees.
    cone: f32,
    sides: Sides,
    on: Gains,
    off: Gains,
    /// Whether it turns about its own axis to the sides, and not about that of the model.
    turns_about_own_axis: bool,

    frame: Frame,
    /// Where it looks now, for a cone.
    looks: Vec3,
    /// How it is turned now, for limits on each side.
    turn: Quat,
    gain: f32,
    /// Where it is if nothing turns it: at rest, in the captured pose, and on its way from one to the other.
    rest: Start,
    captured: Start,
    start: Start,
}

/// The axes of a bone in its own space.
#[derive(Clone, Copy, Debug, Default)]
struct Frame {
    forward: Vec3,
    up: Vec3,
    side: Vec3,
}

/// A place that a bone turns from.
#[derive(Clone, Copy, Debug, Default)]
struct Start {
    in_model: Placement,
    in_parent: Placement,
    /// How far it is turned already against the bone before it.
    offset: Angles,
}

/// Where all bones look in a step. Without a goal they go back.
#[derive(Clone, Copy, Debug, Default)]
struct Aim {
    goal: Option<Vec3>,
    /// How far the last bone has to turn.
    angles: Angles,
    /// Whether each bone looks at something as high as itself.
    is_level: bool,
}

/// How far bones can turn, in radians: all together to any side, or to each side.
#[derive(Clone, Copy, Debug, Default)]
struct Reach {
    cone: f32,
    /// These are at least 0.
    sides: Sides,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Setting {
    IsAdded,
    HasAbsoluteLimits,
    IsOn(usize),
    HasSides,
    HasGainsForBones,
    GoesOn,
    Tolerance,
    OnGain,
    OffGain,
    OnLeadIn,
    OffLeadIn,
    RestGain,
    GivenPlace,
    FixedPlace(usize),
    IsOutside,
    Bone(usize, BoneSetting),
}

/// A number of one of the bones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum BoneSetting {
    Bone,
    IsOn,
    Forward,
    Up,
    HasAxes,
    Cone,
    Left,
    Right,
    Above,
    Below,
    OnGain,
    OffGain,
    OnLeadIn,
    OffLeadIn,
}

impl Setting {
    pub(super) fn find(path: &str) -> Option<Self> {
        if let Some((bone, path)) = path.strip_prefix("bones:").and_then(|rest| rest.split_once('/')) {
            return Some(Self::Bone(bone.parse().ok()?, BoneSetting::find(path)?));
        }
        Some(match path {
            "additive" => Self::IsAdded,
            "clampAdditive" => Self::HasAbsoluteLimits,
            "HeadTrackingOn1" => Self::IsOn(0),
            "HeadTrackingOn2" => Self::IsOn(1),
            "useIndividualLimitAngles" => Self::HasSides,
            "useBoneGains" => Self::HasGainsForBones,
            "continueLookOutsideOfLimit" => Self::GoesOn,
            "limitAngleThresholdDegrees" => Self::Tolerance,
            "onGain" => Self::OnGain,
            "offGain" => Self::OffGain,
            "onLeadIn" => Self::OnLeadIn,
            "offLeadIn" => Self::OffLeadIn,
            "refPoseBlendGain" => Self::RestGain,
            "targetLocation" => Self::GivenPlace,
            "lookAtCameraX" => Self::FixedPlace(0),
            "lookAtCameraY" => Self::FixedPlace(1),
            "lookAtCameraZ" => Self::FixedPlace(2),
            "targetOutsideLimits" => Self::IsOutside,
            _ => return None,
        })
    }
}

impl BoneSetting {
    fn find(path: &str) -> Option<Self> {
        Some(match path {
            "index" => Self::Bone,
            "enabled" => Self::IsOn,
            "fwdAxisLS" => Self::Forward,
            "upAxisLS" => Self::Up,
            "specifyAxesByColor" => Self::HasAxes,
            "limitAngleDegrees" => Self::Cone,
            "limitAngleDegreesLeft" => Self::Left,
            "limitAngleDegreesRight" => Self::Right,
            "limitAngleDegreesUp" => Self::Above,
            "limitAngleDegreesDown" => Self::Below,
            "onGain" => Self::OnGain,
            "offGain" => Self::OffGain,
            "onLeadIn" => Self::OnLeadIn,
            "offLeadIn" => Self::OffLeadIn,
            _ => return None,
        })
    }
}

impl LookingBone {
    fn read(members: Members) -> Result<Self> {
        let axis = |name| -> Result<usize> {
            let number = members.count(name)?;
            if number < 3 { Ok(number) } else { Err(members.invalid(format!("no axis {number}"))) }
        };
        let number = members.integer("index")?;
        let sides = ["limitAngleDegreesLeft", "limitAngleDegreesRight", "limitAngleDegreesUp", "limitAngleDegreesDown"];
        Ok(Self {
            bone: number.try_into().map_err(|_| members.invalid(format!("no bone {number}")))?,
            is_on: members.flag("enabled")?,
            forward: members.vector("fwdAxisLS")?,
            up: members.vector("upAxisLS")?,
            has_axes: members.flag("specifyAxesByColor")?,
            axes: [axis("forwardAxisColor")?, axis("upAxisColor")?],
            cone: members.real("limitAngleDegrees")?,
            sides: Sides::read(members, sides)?,
            on: Gains::read(members, "onGain", "onLeadIn")?,
            off: Gains::read(members, "offGain", "offLeadIn")?,
            turns_about_own_axis: members.flag("rotateAboutAxes")?,
            frame: Frame::default(),
            looks: Vec3::Y,
            turn: Quat::IDENTITY,
            gain: 0.0,
            rest: Start::default(),
            captured: Start::default(),
            start: Start::default(),
        })
    }

    fn slot(&mut self, setting: BoneSetting) -> Slot<'_> {
        match setting {
            BoneSetting::Bone => Slot::Short(&mut self.bone),
            BoneSetting::IsOn => Slot::Bool(&mut self.is_on),
            BoneSetting::Forward => Slot::Vector(&mut self.forward),
            BoneSetting::Up => Slot::Vector(&mut self.up),
            BoneSetting::HasAxes => Slot::Bool(&mut self.has_axes),
            BoneSetting::Cone => Slot::Real(&mut self.cone),
            BoneSetting::Left => Slot::Real(&mut self.sides.left),
            BoneSetting::Right => Slot::Real(&mut self.sides.right),
            BoneSetting::Above => Slot::Real(&mut self.sides.up),
            BoneSetting::Below => Slot::Real(&mut self.sides.down),
            BoneSetting::OnGain => Slot::Real(&mut self.on.gain),
            BoneSetting::OffGain => Slot::Real(&mut self.off.gain),
            BoneSetting::OnLeadIn => Slot::Real(&mut self.on.lead_in),
            BoneSetting::OffLeadIn => Slot::Real(&mut self.off.lead_in),
        }
    }

    /// The bone in the skeleton, if it has it.
    fn place_in(&self, count: usize) -> Option<usize> {
        bone(self.bone).filter(|bone| *bone < count)
    }

    /// Finds its axes and its place at rest, and begins to look ahead.
    fn prepare(&mut self, skeleton: &Skeleton, rest: &[Placement]) {
        let Some(bone) = self.place_in(rest.len()) else { return };
        self.rest = Start { in_model: rest[bone], in_parent: skeleton.bones()[bone].rest, offset: Angles::default() };
        (self.start, self.captured) = (self.rest, Start::default());
        let [forward, up] = if self.has_axes {
            self.axes.map(|axis| Vec3::AXES[axis])
        } else {
            [self.forward, self.up].map(|axis| axis.xyz().normalize_or_zero())
        };
        self.frame = Frame { forward, up, side: forward.cross(up).normalize_or_zero() };
        self.look_ahead();
    }

    fn look_ahead(&mut self) {
        (self.gain, self.looks, self.turn) = (0.0, self.frame.forward, Quat::IDENTITY);
    }

    fn come_over(&mut self, is_captured: bool, part: f32) {
        let goal = if is_captured { self.captured } else { self.rest };
        let between = |from: f32, to: f32| (to - from) * part + from;
        let Start { in_model, in_parent, offset } = &mut self.start;
        *in_parent = in_parent.blend(&goal.in_parent, part);
        *in_model = in_model.blend(&goal.in_model, part);
        offset.heading = between(offset.heading, goal.offset.heading);
        offset.pitch = between(offset.pitch, goal.offset.pitch);
    }

    /// The axes in the space of the model, if the bone is turned like this.
    fn frame_in_model(&self, rotation: Quat) -> Frame {
        let Frame { forward, up, side } = self.frame;
        Frame { forward: pointing(rotation, forward), up: pointing(rotation, up), side: pointing(rotation, side) }
    }

    /// How far it may turn.
    fn reach(&self, has_sides: bool, offsets: Option<[Angles; 2]>, rotation: Quat) -> Reach {
        if !has_sides {
            return Reach { cone: self.cone.to_radians(), ..Reach::default() };
        }
        let Sides { left, right, up, down } = self.sides;
        let is_upside_down = self.frame_in_model(rotation).is_upside_down();
        let sides = if is_upside_down { [right, left, down, up] } else { [left, right, up, down] };
        let [mut left, mut right, mut up, mut down] = sides.map(f32::to_radians);
        let less = |reach: &mut f32, offset: f32| *reach = (*reach - offset.abs()).max(0.0);
        if let Some([start, now]) = offsets {
            if start.heading > 0.0 {
                less(&mut left, start.heading);
            } else {
                less(&mut right, start.heading);
            }
            if start.pitch > 0.0 {
                less(&mut up, start.pitch);
            } else if start.heading <= 0.0 {
                // The original looks at the other angle here, which is surely a mistake. Where that angle is 0, as in many
                // necks, the original goes by what rounding makes of it. In the neck of people that is less than 0, so the
                // limit counts for them.
                less(&mut down, start.pitch);
            }
            less(if now.heading > 0.0 { &mut left } else { &mut right }, now.heading);
            less(if now.pitch > 0.0 { &mut up } else { &mut down }, now.pitch);
        }
        Reach { cone: 0.0, sides: Sides { left, right, up, down } }
    }

    /// How far it is turned against the bone before it.
    fn offset_from(&self, rotation: Quat, before: &Self, rotation_before: Quat) -> Angles {
        let frame = self.frame_in_model(rotation);
        let Angles { heading, pitch } = before.frame_in_model(rotation_before).angles_to(frame.forward);
        let heading = if heading.abs() < AHEAD { 0.0 } else { heading };
        if frame.is_upside_down() { Angles { heading: -heading, pitch: -pitch } } else { Angles { heading, pitch } }
    }

    /// The turn that brings it as near to a direction as `most` allows, and how far that is.
    fn turn_to(&self, rotation: Quat, direction: Vec3, most: Angles) -> (Quat, Angles) {
        let toward = |angle: f32, most: f32| limit(angle, most.min(0.0), most.max(0.0));
        let mut frame = self.frame_in_model(rotation);
        let heading = toward(frame.angles_to(direction).heading, most.heading);
        let axis = if self.turns_about_own_axis {
            frame.up
        } else {
            if frame.is_upside_down() { Vec3::NEG_Z } else { Vec3::Z }
        };
        let to_side = about(axis, heading);
        frame.side = pointing(to_side, frame.side);
        if !self.turns_about_own_axis {
            frame.up = pointing(to_side, frame.up);
        }
        let pitch = toward(frame.angles_to(direction).pitch, most.pitch);
        (about(frame.side, pitch) * to_side, Angles { heading, pitch })
    }
}

/// A heading in radians that is less than this is none. It comes from a cosine, whose last digit makes 0.0003 of it.
const AHEAD: f32 = 1e-3;
/// How far down a direction that should be level can point by rounding.
const LEVEL: f32 = 1e-4;

impl Frame {
    /// Whether what should be up points down. The neck of some animals lies on its side, so that up is exactly level. It
    /// is not upside down then. In the original, rounding decides.
    fn is_upside_down(&self) -> bool {
        self.up.z < -LEVEL
    }

    /// How far to turn to the left, and then up, to look in a direction.
    fn angles_to(&self, direction: Vec3) -> Angles {
        let flat = (direction - self.up * direction.dot(self.up)).normalize_or_zero();
        let heading = arc_cosine(self.forward.dot(flat));
        Angles {
            heading: if self.side.dot(flat) > 0.0 { -heading } else { heading },
            pitch: FRAC_PI_2 - arc_cosine(self.up.dot(direction)),
        }
    }
}

impl Reach {
    fn add(&mut self, other: &Self) {
        self.cone += other.cone;
        self.sides.left += other.sides.left;
        self.sides.right += other.sides.right;
        self.sides.up += other.sides.up;
        self.sides.down += other.sides.down;
    }

    /// How far it goes to the side that an angle is on.
    fn toward(&self, angles: Angles) -> Angles {
        let Sides { left, right, up, down } = self.sides;
        Angles {
            heading: if angles.heading > 0.0 { left } else { right },
            pitch: if angles.pitch > 0.0 { up } else { down },
        }
    }

    /// Whether something is within reach, with so much more on each side.
    fn has(&self, has_sides: bool, angles: Angles, more: f32) -> bool {
        if !has_sides {
            return angles.heading <= self.cone + more;
        }
        let most = self.toward(angles);
        angles.heading.abs() <= most.heading + more && angles.pitch.abs() <= most.pitch + more
    }

    /// The part of a turn that one bone takes, whose own reach this is, if all have `all`.
    ///
    /// What cannot turn at all keeps what it had.
    fn share(&self, has_sides: bool, angles: Angles, all: &Self, before: Angles) -> Angles {
        if !has_sides {
            let heading = if all.cone == 0.0 {
                before.heading
            } else {
                limit(self.cone / all.cone * angles.heading, 0.0, self.cone)
            };
            return Angles { heading, ..before };
        }
        let (own, all) = (self.toward(angles), all.toward(angles));
        let Sides { left, right, up, down } = self.sides;
        Angles {
            heading: if all.heading == 0.0 {
                before.heading
            } else {
                limit(own.heading / all.heading * angles.heading, -right, left)
            },
            pitch: if all.pitch == 0.0 { before.pitch } else { limit(own.pitch / all.pitch * angles.pitch, -down, up) },
        }
    }
}

/// What all bones of a [`Look`] have in common in a step.
#[derive(Clone, Copy, Debug)]
struct Manner {
    has_sides: bool,
    /// The gains of all bones, unless each has its own.
    common: Option<[Gains; 2]>,
    seconds: f32,
    snaps: bool,
}

/// What a bone did in a step.
#[derive(Clone, Copy, Debug)]
struct Turned {
    turn: Option<Quat>,
    /// How much of the way to the goal this is, for limits on each side.
    angles: Angles,
    has_arrived: bool,
}

/// Angles in radians that make no difference, which is a quarter of a degree.
const NEAR: f32 = 0.004_363_323;

impl LookingBone {
    /// Turns from a place toward a goal, or back if there is none. It may turn by `most` at most.
    fn look(&mut self, manner: &Manner, from: &Placement, goal: Option<Vec3>, most: Angles) -> Turned {
        let gains = manner.common.unwrap_or([self.on, self.off]);
        self.gain = gains[usize::from(goal.is_none())].follow(self.gain, manner.seconds);
        let part = if manner.snaps { 1.0 } else { self.gain };
        let direction = goal.filter(|_| self.is_on).map(|goal| (goal - from.translation).normalize_or_zero());
        let turned = if manner.has_sides {
            self.turn_by_sides(from.rotation, direction, most, part)
        } else {
            self.turn_in_cone(from.rotation, direction, most, part)
        };
        if turned.has_arrived {
            self.gain = 0.0;
        }
        turned
    }

    fn turn_by_sides(&mut self, rotation: Quat, direction: Option<Vec3>, most: Angles, part: f32) -> Turned {
        let (goal, angles) = match direction {
            Some(direction) => self.turn_to(rotation, direction, most),
            None => (Quat::IDENTITY, most),
        };
        self.turn = (self.turn + (goal - self.turn) * part).normalize();
        let forward = pointing(rotation, self.frame.forward);
        let off = arc_cosine(turned(self.turn, forward).dot(turned(goal, forward)));
        Turned { turn: Some(self.turn), angles, has_arrived: off < NEAR }
    }

    fn turn_in_cone(&mut self, rotation: Quat, direction: Option<Vec3>, most: Angles, part: f32) -> Turned {
        let forward = pointing(rotation, self.frame.forward);
        let mut goal = forward;
        if let Some(direction) = direction {
            let axis = forward.cross(direction).normalize_or_zero();
            if axis != Vec3::ZERO {
                let angle = limit(arc_cosine(direction.dot(forward)), 0.0, most.heading);
                goal = pointing(about(axis, angle), forward);
            }
        }
        let now = pointing(rotation, self.looks).lerp(goal, part).normalize_or_zero();
        self.looks = pointing(rotation.conjugate(), now);
        let angle = arc_cosine(now.dot(forward));
        let axis = forward.cross(now).normalize_or_zero();
        let has_arrived = angle < NEAR;
        let turn = (!has_arrived && axis != Vec3::ZERO).then(|| about(axis, angle));
        Turned { turn, angles: most, has_arrived }
    }
}

impl Look {
    pub(super) fn read(
        members: Members,
        event: impl Fn(&str) -> Result<Option<LocalEvent>>,
        out_of_reach: Signal,
    ) -> Result<Self> {
        let Some(Value::Struct(root)) = members.0.get("rootBone") else {
            return Err(members.invalid("no usable rootBone"));
        };
        let bones = |name| -> Result<Box<[_]>> {
            members.objects(name)?.into_iter().map(|bone| LookingBone::read(Members(bone))).collect()
        };
        let fixed =
            Vec3::new(members.real("lookAtCameraX")?, members.real("lookAtCameraY")?, members.real("lookAtCameraZ")?);
        Ok(Self {
            is_added: members.flag("additive")?,
            has_absolute_limits: members.flag("clampAdditive")?,
            wants: match members.integer("target")? {
                0 => Wants::Given,
                1 => Wants::Seen,
                _ => Wants::Fixed,
            },
            is_on: [members.flag("HeadTrackingOn1")?, members.flag("HeadTrackingOn2")?],
            stays_level: members.integer("characterType")? == 1,
            root: LookingBone::read(Members(root))?,
            bones: bones("bones")?,
            eyes: bones("eyeBones")?,
            has_sides: members.flag("useIndividualLimitAngles")?,
            tolerance: members.real("limitAngleThresholdDegrees")?,
            goes_on: members.flag("continueLookOutsideOfLimit")?,
            on: Gains::read(members, "onGain", "onLeadIn")?,
            off: Gains::read(members, "offGain", "offLeadIn")?,
            has_gains_for_bones: members.flag("useBoneGains")?,
            rest_gain: members.real("refPoseBlendGain")?,
            release: event("restoreDefaultRefPosEventId")?,
            out_of_reach,
            snap: event("snapToTargetEventId")?,
            given: members.vector("targetLocation")?,
            fixed,
            is_outside: members.flag("targetOutsideLimits")?,
            was_outside: false,
            target: None,
            is_moving: members.flag("modificationActive")?,
            seconds: 0.0,
            fits: false,
            is_captured: false,
            rest_part: 1.0,
            snaps: false,
        })
    }

    pub(super) fn slot(&mut self, setting: Setting) -> Option<Slot<'_>> {
        Some(match setting {
            Setting::IsAdded => Slot::Bool(&mut self.is_added),
            Setting::HasAbsoluteLimits => Slot::Bool(&mut self.has_absolute_limits),
            Setting::IsOn(number) => Slot::Bool(self.is_on.get_mut(number)?),
            Setting::HasSides => Slot::Bool(&mut self.has_sides),
            Setting::HasGainsForBones => Slot::Bool(&mut self.has_gains_for_bones),
            Setting::GoesOn => Slot::Bool(&mut self.goes_on),
            Setting::Tolerance => Slot::Real(&mut self.tolerance),
            Setting::OnGain => Slot::Real(&mut self.on.gain),
            Setting::OffGain => Slot::Real(&mut self.off.gain),
            Setting::OnLeadIn => Slot::Real(&mut self.on.lead_in),
            Setting::OffLeadIn => Slot::Real(&mut self.off.lead_in),
            Setting::RestGain => Slot::Real(&mut self.rest_gain),
            Setting::GivenPlace => Slot::Vector(&mut self.given),
            Setting::FixedPlace(axis) => Slot::Real(&mut self.fixed[axis]),
            Setting::IsOutside => Slot::Bool(&mut self.is_outside),
            Setting::Bone(number, setting) => self.bones.get_mut(number)?.slot(setting),
        })
    }

    pub(super) fn activate(&mut self, skeleton: &Skeleton) {
        (self.seconds, self.is_outside, self.was_outside) = (0.0, false, false);
        let rest = skeleton.rest_pose().in_model(skeleton).bones;
        let bones = self.bones.iter().chain(&self.eyes);
        self.fits = bones.into_iter().all(|bone| bone.place_in(rest.len()).is_some());
        for bone in self.all_bones() {
            bone.prepare(skeleton, &rest);
        }
        self.root.prepare(skeleton, &rest);
        let mut before = &self.root;
        for bone in &mut self.bones {
            if before.place_in(rest.len()).is_some() {
                let places = [&*bone, before].map(|bone| bone.rest.in_model.rotation);
                bone.rest.offset = bone.offset_from(places[0], before, places[1]);
                bone.start.offset = bone.rest.offset;
            }
            before = bone;
        }
    }

    pub(super) fn deactivate(&mut self) {
        (self.is_outside, self.was_outside, self.is_moving) = (false, false, false);
    }

    pub(super) fn hear(&mut self, event: LocalEvent) -> bool {
        if self.release == Some(event) {
            (self.is_captured, self.rest_part) = (false, 0.0);
            return true;
        }
        self.snaps |= self.snap == Some(event);
        false
    }

    fn all_bones(&mut self) -> impl Iterator<Item = &mut LookingBone> {
        self.bones.iter_mut().chain(&mut self.eyes)
    }

    fn begin_slowly(&mut self) {
        self.all_bones().for_each(|bone| bone.gain = 0.0);
    }

    pub(super) fn update(&mut self, seconds: f32, around: &Around) {
        self.seconds = seconds;
        self.was_outside = self.is_outside;
        let wanted = match self.wants {
            Wants::Given => Some(self.given.xyz()),
            Wants::Seen => around.look,
            Wants::Fixed => Some(self.fixed),
        };
        let target = wanted.filter(|_| self.is_on == [true; 2]).map(|target| around.seen(target));
        let had_target = std::mem::replace(&mut self.target, target).is_some();
        if had_target != target.is_some() {
            self.begin_slowly();
        }
        if target.is_some() && !std::mem::replace(&mut self.is_moving, true) {
            self.all_bones().for_each(LookingBone::look_ahead);
        }
        if self.is_added && self.rest_part < 1.0 {
            self.rest_part = limit(self.rest_part + gain_in(self.rest_gain, seconds), 0.0, 1.0);
            for bone in self.bones.iter_mut().chain([&mut self.root]) {
                bone.come_over(self.is_captured, self.rest_part);
            }
        }
    }

    /// Takes the captured pose as the one to start from.
    fn capture(&mut self, pose: &Pose, skeleton: &Skeleton) {
        let model = pose.in_model(skeleton).bones;
        for bone in self.bones.iter_mut().chain([&mut self.root]) {
            if let Some(place) = bone.place_in(model.len()) {
                (bone.captured.in_model, bone.captured.in_parent) = (model[place], pose.bones[place]);
            }
        }
        let mut before = &self.root;
        for bone in &mut self.bones {
            if before.place_in(model.len()).is_some() {
                let places = [&*bone, before].map(|bone| bone.captured.in_model.rotation);
                bone.captured.offset = bone.offset_from(places[0], before, places[1]);
            }
            before = bone;
        }
        (self.is_captured, self.rest_part) = (true, 0.0);
    }

    /// How far one of the bones can turn now.
    fn reach_of(&self, number: usize, pose: &mut MovingPose) -> Reach {
        let bone = &self.bones[number];
        let count = pose.skeleton().bones().len();
        let Some(place) = bone.place_in(count) else { return Reach::default() };
        let rotation = pose.in_model(place).rotation;
        let offsets = self.has_absolute_limits.then(|| {
            // Bones are told apart by their place in the skeleton, so the first one counts if two are the same.
            let first = self.bones.iter().position(|other| other.bone == bone.bone).unwrap_or(number);
            let before = first.checked_sub(1).map_or(&self.root, |before| &self.bones[before]);
            let now = before.place_in(count).map(|place| {
                let rotation_before = pose.in_model(place).rotation;
                bone.offset_from(rotation, before, rotation_before)
            });
            [bone.start.offset, now.unwrap_or_default()]
        });
        bone.reach(self.has_sides, offsets, rotation)
    }

    /// Lets the bones from one on share a turn.
    fn share(&self, angles: Angles, first: usize, shares: &mut [Angles], pose: &mut MovingPose) {
        let mut all = Reach::default();
        let reaches: Vec<_> = (first..self.bones.len())
            .filter(|number| self.bones[*number].is_on)
            .map(|number| (number, self.reach_of(number, pose)))
            .inspect(|(_, reach)| all.add(reach))
            .collect();
        for (number, reach) in reaches {
            shares[number] = reach.share(self.has_sides, angles, &all, shares[number]);
        }
    }

    pub(super) fn modify(&mut self, output: &mut Output, skeleton: &Skeleton) -> Option<Signal> {
        if !self.fits {
            return None;
        }
        if let Some(pose) = output.captured.look.clone() {
            self.capture(&pose, skeleton);
        }
        let last = self.bones.last()?.place_in(skeleton.bones().len())?;
        if !self.is_moving {
            return None;
        }
        let mut pose = output.moving(skeleton);
        let from = if self.is_added { self.bones.last()?.start.in_model } else { pose.in_model(last) };
        let target = self.target.map(|target| from_around(&output.motion, target));
        let (event, aim) = match target {
            Some(target) => self.aim_at(target, &from, &mut pose),
            None => {
                self.is_outside = false;
                (None, Aim::default())
            }
        };
        if self.is_outside != self.was_outside && !self.goes_on {
            self.begin_slowly();
        }
        let has_arrived = self.turn_all(aim, target, &mut pose);
        self.snaps = false;
        self.is_moving = self.target.is_some() || !has_arrived;
        output.take_all(pose.into_pose());
        event
    }

    /// Finds out how far to turn for a target, and whether that is out of reach.
    fn aim_at(&mut self, target: Vec3, from: &Placement, pose: &mut MovingPose) -> (Option<Signal>, Aim) {
        let mut all = Reach::default();
        for number in 0..self.bones.len() {
            if self.bones[number].is_on {
                all.add(&self.reach_of(number, pose));
            }
        }
        let way = target - from.translation;
        let direction = way.normalize_or_zero();
        let Some(last) = self.bones.last() else { return (None, Aim::default()) };
        let frame = last.frame_in_model(from.rotation);
        let mut angles = if self.has_sides {
            frame.angles_to(direction)
        } else {
            Angles { heading: arc_cosine(frame.forward.dot(direction)), pitch: 0.0 }
        };
        let was_outside = self.is_outside;
        if all.has(self.has_sides, angles, 0.0) {
            self.is_outside = false;
        } else if !all.has(self.has_sides, angles, self.tolerance.to_radians()) {
            self.is_outside = true;
        }
        let event = (self.is_outside && !was_outside).then(|| self.out_of_reach.clone());
        if self.is_outside && !self.goes_on {
            return (event, Aim::default());
        }
        let mut goal = target;
        if self.is_outside && !self.has_sides {
            // It looks level, and as far to the side as it can.
            let to_right = direction.dot(frame.forward.cross(Vec3::Z).normalize_or_zero()) >= 0.0;
            let turn = about(Vec3::Z, if to_right { -all.cone } else { all.cone });
            let ahead = frame.forward.with_z(0.0).normalize_or_zero();
            goal = pointing(turn, ahead) * way.length() + from.translation;
            angles.heading = all.cone;
        }
        let is_level = self.stays_level && !self.has_sides && {
            let pitch = pitch_between((goal - from.translation).normalize_or_zero(), frame.forward);
            pitch.abs() < last.cone.to_radians()
        };
        (event, Aim { goal: Some(goal), angles, is_level })
    }

    /// Turns all bones, and says whether each is where it should be.
    fn turn_all(&mut self, aim: Aim, target: Option<Vec3>, pose: &mut MovingPose) -> bool {
        let manner = Manner {
            has_sides: self.has_sides,
            common: (!self.has_gains_for_bones).then_some([self.on, self.off]),
            seconds: self.seconds,
            snaps: self.snaps,
        };
        let mut left = aim.angles;
        let mut shares = vec![Angles::default(); self.bones.len()];
        self.share(left, 0, &mut shares, pose);
        let mut have_arrived = true;
        // For turns that are only added, how the bones would be without what plays.
        let mut alone: Option<Placement> = None;
        for number in 0..self.bones.len() {
            let bone = &mut self.bones[number];
            let Some(place) = bone.place_in(pose.skeleton().bones().len()) else { continue };
            let Start { in_model, in_parent, .. } = bone.start;
            let mut from =
                if self.is_added { alone.map_or(in_model, |before| before * in_parent) } else { pose.in_model(place) };
            let level = |goal: Vec3| if aim.is_level { goal.with_z(from.translation.z) } else { goal };
            let turned = bone.look(&manner, &from, aim.goal.map(level), shares[number]);
            have_arrived &= turned.has_arrived;
            if let Some(turn) = turned.turn {
                from.rotation = turn * from.rotation;
                turn_in_model(pose, place, turn);
            }
            alone = Some(from);
            left.heading -= turned.angles.heading;
            left.pitch -= turned.angles.pitch;
            self.share(left, number + 1, &mut shares, pose);
        }
        for eye in &mut self.eyes {
            let Some(place) = eye.place_in(pose.skeleton().bones().len()) else { continue };
            let from = if self.is_added { eye.rest.in_model } else { pose.in_model(place) };
            let turned =
                eye.look(&manner, &from, target.filter(|_| aim.goal.is_some()), eye.most_of(left, self.has_sides));
            have_arrived &= turned.has_arrived;
            if let Some(turn) = turned.turn {
                turn_in_model(pose, place, turn);
            }
        }
        have_arrived
    }
}

impl LookingBone {
    /// How far an eye may turn, if there is so much left to turn.
    fn most_of(&self, left: Angles, has_sides: bool) -> Angles {
        let Sides { left: to_left, right, up, down } = self.sides;
        // The sides are the other way round than for other bones, as in the original.
        let heading = match (has_sides, left.heading > 0.0) {
            (false, _) => self.cone,
            (true, true) => right,
            (true, false) => to_left,
        };
        let pitch = if left.pitch > 0.0 { down } else { up };
        Angles { heading: heading.to_radians(), pitch: pitch.to_radians() }
    }
}

/// Turns a bone in the space of the model, with all that hangs from it.
fn turn_in_model(pose: &mut MovingPose, bone: usize, turn: Quat) {
    let place = pose.in_model(bone);
    pose.set_in_model(bone, Placement { rotation: turn * place.rotation, ..place }, Children::Follow);
}

#[cfg(test)]
mod tests {
    use super::{super::tests::*, *};

    const QUICK: Gains = Gains { gain: 1.0, lead_in: 1.0 };
    const OUT_OF_REACH: LocalEvent = LocalEvent(1);

    /// A bone that looks ahead, and may turn by 30 degrees to each side.
    fn looking(bone: i16) -> LookingBone {
        LookingBone {
            bone,
            is_on: true,
            forward: Vec4::Y,
            up: Vec4::Z,
            has_axes: false,
            axes: [1, 2],
            cone: 30.0,
            sides: Sides { left: 30.0, right: 30.0, up: 30.0, down: 30.0 },
            on: QUICK,
            off: QUICK,
            turns_about_own_axis: false,
            frame: Frame::default(),
            looks: Vec3::Y,
            turn: Quat::IDENTITY,
            gain: 0.0,
            rest: Start::default(),
            captured: Start::default(),
            start: Start::default(),
        }
    }

    /// The upper two bones of a spine.
    fn look(has_sides: bool) -> Look {
        let mut look = Look {
            is_added: false,
            has_absolute_limits: false,
            wants: Wants::Seen,
            is_on: [true; 2],
            stays_level: false,
            root: looking(1),
            bones: Box::new([looking(2), looking(3)]),
            eyes: Box::default(),
            has_sides,
            tolerance: 0.0,
            goes_on: false,
            on: QUICK,
            off: QUICK,
            has_gains_for_bones: false,
            rest_gain: 1.0,
            release: None,
            out_of_reach: Signal { event: Some(OUT_OF_REACH), payload: None },
            snap: None,
            given: Vec4::ZERO,
            fixed: Vec3::ZERO,
            is_outside: false,
            was_outside: false,
            target: None,
            is_moving: false,
            seconds: 0.0,
            fits: false,
            is_captured: false,
            rest_part: 1.0,
            snaps: false,
        };
        look.activate(&spine());
        look
    }

    /// The direction of the head after a step, and whether the target has just gone out of reach.
    fn step(look: &mut Look, target: Option<Vec3>) -> (Vec3, bool) {
        let skeleton = spine();
        look.update(1.0 / 30.0, &Around { look: target, ..Around::default() });
        let mut output = at_rest(&skeleton);
        let event = look.modify(&mut output, &skeleton);
        (looks(&output, &skeleton, 3), event.is_some_and(|event| event.event == Some(OUT_OF_REACH)))
    }

    /// Something so far away that the height of the head does not matter.
    fn aside(degrees: f32) -> Vec3 {
        Quat::from_rotation_z(degrees.to_radians()) * Vec3::Y * 1e5
    }

    #[test]
    fn a_head_looks_at_what_is_within_reach() {
        for has_sides in [false, true] {
            let mut look = look(has_sides);
            let (direction, _) = step(&mut look, Some(aside(50.0)));
            assert!(direction.abs_diff_eq(aside(50.0) / 1e5, 1e-3), "{has_sides}: {direction}");
            assert_eq!(step(&mut look, None).0, Vec3::Y);
        }
    }

    #[test]
    fn a_head_gives_up_what_is_behind_it() {
        for has_sides in [false, true] {
            let mut look = look(has_sides);
            step(&mut look, Some(aside(50.0)));
            let (direction, is_out_of_reach) = step(&mut look, Some(aside(70.0)));
            assert!(is_out_of_reach && direction.abs_diff_eq(Vec3::Y, 1e-3), "{has_sides}: {direction}");
            // It says so once.
            assert!(!step(&mut look, Some(aside(70.0))).1);
            // Otherwise it turns as far as it can: 30 degrees with each of the two bones.
            look.goes_on = true;
            let (direction, _) = step(&mut look, Some(aside(70.0)));
            assert!(direction.abs_diff_eq(aside(60.0) / 1e5, 1e-3), "{has_sides}: {direction}");
        }
    }

    #[test]
    fn both_switches_have_to_be_on() {
        for switches in [[true, false], [false, true]] {
            let mut look = Look { is_on: switches, ..look(true) };
            assert_eq!(step(&mut look, Some(aside(20.0))).0, Vec3::Y);
        }
    }

    #[test]
    fn a_head_turns_slowly() {
        let mut look = Look { on: Gains { gain: 0.5, lead_in: 1.0 }, ..look(true) };
        let angles: Vec<f32> =
            (0..20).map(|_| step(&mut look, Some(aside(40.0))).0.dot(Vec3::Y).acos().to_degrees()).collect();
        assert!(angles[0] > 15.0 && angles[0] < 25.0 && angles.is_sorted(), "{angles:?}");
        assert!((angles[19] - 40.0).abs() < 0.3, "{angles:?}");
    }

    #[test]
    fn a_turn_can_be_added_to_what_plays() {
        let skeleton = spine();
        let mut look = Look { is_added: true, ..look(true) };
        look.update(1.0 / 30.0, &Around { look: Some(aside(20.0)), ..Around::default() });
        let mut output = at_rest(&skeleton);
        output.pose.bones[0].rotation = Quat::from_rotation_z(0.5);
        look.modify(&mut output, &skeleton);
        let expected = Quat::from_rotation_z(0.5 + 20.0_f32.to_radians()) * Vec3::Y;
        assert!(looks(&output, &skeleton, 3).abs_diff_eq(expected, 1e-3));
    }

    /// Rounding makes the side of a neck that lies exactly on its side point up or down a little.
    #[test]
    fn a_bone_on_its_side_is_not_upside_down() {
        let is_upside_down = |z: f32| Frame { up: Vec3::new(-1.0, 0.0, z), ..Frame::default() }.is_upside_down();
        assert_eq!([6e-8, -6e-8, -5e-5, -1e-2].map(is_upside_down), [false, false, false, true]);
    }

    #[test]
    fn looking_down_has_a_limit_by_the_other_angle() {
        // The limits are 30 degrees. At rest the bone is 0.1 below the one before it.
        let down = |heading| {
            let start = Start { offset: Angles { heading, pitch: -0.1 }, ..Start::default() };
            let bone = LookingBone { start, ..looking(1) };
            bone.reach(true, Some([start.offset, Angles::default()]), Quat::IDENTITY).sides.down
        };
        let whole = 30.0_f32.to_radians();
        assert_eq!([0.2, 0.0, -0.0, -0.2].map(down), [whole, whole - 0.1, whole - 0.1, whole - 0.1]);
    }

    /// The last digit of a cosine makes 0.0003 of a bone that is in line with the one before it.
    #[test]
    fn what_is_hardly_aside_is_straight_ahead() {
        let heading = |radians: f32| {
            let mut bones = [looking(1), looking(2)];
            bones.iter_mut().for_each(|bone| bone.prepare(&spine(), &spine().rest_pose().in_model(&spine()).bones));
            bones[1].offset_from(Quat::from_rotation_z(radians), &bones[0], Quat::IDENTITY).heading
        };
        assert_eq!([3.5e-4, -3.5e-4].map(heading), [0.0; 2]);
        assert!((heading(0.01) - 0.01).abs() < 1e-4 && (heading(-0.01) + 0.01).abs() < 1e-4);
    }

    #[test]
    fn eyes_turn_by_what_is_left() {
        let eye = LookingBone { sides: Sides { left: 2.0, right: 20.0, up: 20.0, down: 20.0 }, ..looking(3) };
        let mut look = Look {
            root: looking(0),
            bones: Box::new([looking(1), looking(2)]),
            eyes: Box::new([eye]),
            goes_on: true,
            ..look(true)
        };
        look.activate(&spine());
        // The neck gets to 60 degrees. What the file says about the right counts on the left.
        let (direction, _) = step(&mut look, Some(aside(70.0)));
        assert!(direction.abs_diff_eq(aside(70.0) / 1e5, 1e-3), "{direction}");
        let (direction, _) = step(&mut look, Some(aside(100.0)));
        assert!(direction.abs_diff_eq(aside(80.0) / 1e5, 1e-3), "{direction}");
    }
}
