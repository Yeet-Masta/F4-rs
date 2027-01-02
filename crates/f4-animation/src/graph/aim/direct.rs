//! Turning a chain of bones so that one of them points at something, as a body does with a weapon.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_formats::Result;
use glam::{Quat, Vec3};

use super::{Angles, Gains, Sides, Surroundings, about, bone, heading_between, pitch_between, pointing};
use crate::{
    graph::{
        blend::Output,
        modifier::gain_in,
        names::LocalEvent,
        variables::{Slot, limit},
    },
    members::Members,
    pose::{Placement, turned},
    reach::MovingPose,
    skeleton::Skeleton,
};

/// Where characters look at rest.
const AHEAD: Vec3 = Vec3::Y;

/// Turns a chain of bones so that its source, such as the bone of a weapon, points at something.
#[derive(Clone, Debug)]
pub(in super::super) struct Direct {
    is_on: bool,
    wants: Wants,
    /// The place that [`Wants::Fixed`] means.
    fixed: Vec3,
    /// The bone that points. Without one it is the first bone of the skeleton.
    source: i16,
    /// The ends of the chain that turns.
    first: i16,
    last: i16,
    /// How far it may turn, in degrees.
    limits: Sides,
    on: Gains,
    off: Gains,
    start: Angles,
    start_gain: f32,
    /// Whether what the source points from can come from a [captured](super::Capture) pose.
    takes_captured: bool,
    captured_gain: f32,
    /// The event after which the pose that plays counts again.
    release: Option<LocalEvent>,
    /// Whether it makes up for turns of the source that it did not make itself.
    is_steady: bool,
    snap: Option<LocalEvent>,
    /// Whether the angles that it tells are those from where the character looks, and not those that it adds.
    is_from_character: bool,

    is_active: bool,
    told: Angles,
    gain: f32,

    target: Option<Vec3>,
    seconds: f32,
    /// How far the chain is turned now.
    angles: Angles,
    snaps: bool,
    from: Source,
    /// Where the source pointed in the world in the last step, if there was one.
    last_direction: Option<Vec3>,
}

/// What something points at, by the number in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    /// What the character was told to point at.
    Appointed,
    WatchedWeapon,
    Aim,
    /// A place that variables give.
    Fixed,
}

/// Where the source is before the chain turns.
#[derive(Clone, Copy, Debug)]
struct Source {
    place: Placement,
    captured: Option<Placement>,
    /// How much it has come over to a new pose, as it does not jump there.
    part: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Setting {
    IsOn,
    IsFromCharacter,
    TakesCaptured,
    Source,
    First,
    Last,
    FixedPlace(usize),
    LimitLeft,
    LimitRight,
    LimitUp,
    LimitDown,
    OnGain,
    OffGain,
    OnLeadIn,
    OffLeadIn,
    StartHeading,
    StartPitch,
    StartGain,
    IsActive,
    Heading,
    Pitch,
    Gain,
}

impl Setting {
    pub(super) fn find(path: &str) -> Option<Self> {
        Some(match path {
            "directAtOn" => Self::IsOn,
            "offsetsCharacterRelative" => Self::IsFromCharacter,
            "allowSourceBonePoseCapture" => Self::TakesCaptured,
            "sourceBoneIndex" => Self::Source,
            "startBoneIndex" => Self::First,
            "endBoneIndex" => Self::Last,
            "directAtCameraX" => Self::FixedPlace(0),
            "directAtCameraY" => Self::FixedPlace(1),
            "directAtCameraZ" => Self::FixedPlace(2),
            "limitHeadingDegreesCCW" => Self::LimitLeft,
            "limitHeadingDegreesCW" => Self::LimitRight,
            "limitPitchDegreesUp" => Self::LimitUp,
            "limitPitchDegreesDown" => Self::LimitDown,
            "onGain" => Self::OnGain,
            "offGain" => Self::OffGain,
            "onLeadIn" => Self::OnLeadIn,
            "offLeadIn" => Self::OffLeadIn,
            "initialHeadingOffset" => Self::StartHeading,
            "initialPitchOffset" => Self::StartPitch,
            "initialGain" => Self::StartGain,
            "active" => Self::IsActive,
            "currentHeadingOffset" => Self::Heading,
            "currentPitchOffset" => Self::Pitch,
            "currentGain" => Self::Gain,
            _ => return None,
        })
    }

    pub(super) fn is_output(self) -> bool {
        matches!(self, Self::IsActive | Self::Heading | Self::Pitch | Self::Gain)
    }
}

impl Source {
    /// Takes over the place of the source in this step.
    fn follow(&mut self, now: Placement, gain: f32) {
        /// So near the end, it has arrived.
        const ARRIVED: f32 = 0.99;
        let goal = self.captured.unwrap_or(now);
        if self.part >= 1.0 {
            self.place = goal;
            return;
        }
        let part = limit(self.part + gain, 0.0, 1.0);
        self.part = if part >= ARRIVED { 1.0 } else { part };
        self.place = self.place.blend(&goal, self.part);
    }
}

impl Direct {
    pub(super) fn read(members: Members, event: impl Fn(&str) -> Result<Option<LocalEvent>>) -> Result<Self> {
        const FIXED: i64 = 1;
        const WATCHED_WEAPON: i64 = 1;
        let wants = match (members.integer("target")?, members.integer("context")?) {
            (FIXED, _) => Wants::Fixed,
            (_, WATCHED_WEAPON) => Wants::WatchedWeapon,
            (_, 2..=4) => Wants::Aim,
            _ => Wants::Appointed,
        };
        let bone = |name| -> Result<i16> {
            let number = members.integer(name)?;
            number.try_into().map_err(|_| members.invalid(format!("no bone {number}")))
        };
        let limits =
            ["limitHeadingDegreesCCW", "limitHeadingDegreesCW", "limitPitchDegreesUp", "limitPitchDegreesDown"];
        Ok(Self {
            is_on: members.flag("directAtOn")?,
            wants,
            fixed: Vec3::new(
                members.real("directAtCameraX")?,
                members.real("directAtCameraY")?,
                members.real("directAtCameraZ")?,
            ),
            source: bone("sourceBoneIndex")?,
            first: bone("startBoneIndex")?,
            last: bone("endBoneIndex")?,
            limits: Sides::read(members, limits)?,
            on: Gains::read(members, "onGain", "onLeadIn")?,
            off: Gains::read(members, "offGain", "offLeadIn")?,
            start: Angles {
                heading: members.real("initialHeadingOffset")?,
                pitch: members.real("initialPitchOffset")?,
            },
            start_gain: members.real("initialGain")?,
            takes_captured: members.flag("allowSourceBonePoseCapture")?,
            captured_gain: members.real("sourceBonePoseCaptureBlendGain")?,
            release: event("useCurrentSourceBonePoseEventId")?,
            is_steady: members.flag("counteractSourceBoneWorldSpaceDelta")?,
            snap: event("snapToTargetEventId")?,
            is_from_character: members.flag("offsetsCharacterRelative")?,
            is_active: members.flag("active")?,
            told: Angles { heading: members.real("currentHeadingOffset")?, pitch: members.real("currentPitchOffset")? },
            gain: members.real("currentGain")?,
            target: None,
            seconds: 0.0,
            angles: Angles::default(),
            snaps: false,
            from: Source { place: Placement::IDENTITY, captured: None, part: 1.0 },
            last_direction: None,
        })
    }

    pub(super) fn slot(&mut self, setting: Setting) -> Slot<'_> {
        match setting {
            Setting::IsOn => Slot::Bool(&mut self.is_on),
            Setting::IsFromCharacter => Slot::Bool(&mut self.is_from_character),
            Setting::TakesCaptured => Slot::Bool(&mut self.takes_captured),
            Setting::Source => Slot::Short(&mut self.source),
            Setting::First => Slot::Short(&mut self.first),
            Setting::Last => Slot::Short(&mut self.last),
            Setting::FixedPlace(axis) => Slot::Real(&mut self.fixed[axis]),
            Setting::LimitLeft => Slot::Real(&mut self.limits.left),
            Setting::LimitRight => Slot::Real(&mut self.limits.right),
            Setting::LimitUp => Slot::Real(&mut self.limits.up),
            Setting::LimitDown => Slot::Real(&mut self.limits.down),
            Setting::OnGain => Slot::Real(&mut self.on.gain),
            Setting::OffGain => Slot::Real(&mut self.off.gain),
            Setting::OnLeadIn => Slot::Real(&mut self.on.lead_in),
            Setting::OffLeadIn => Slot::Real(&mut self.off.lead_in),
            Setting::StartHeading => Slot::Real(&mut self.start.heading),
            Setting::StartPitch => Slot::Real(&mut self.start.pitch),
            Setting::StartGain => Slot::Real(&mut self.start_gain),
            Setting::IsActive => Slot::Bool(&mut self.is_active),
            Setting::Heading => Slot::Real(&mut self.told.heading),
            Setting::Pitch => Slot::Real(&mut self.told.pitch),
            Setting::Gain => Slot::Real(&mut self.gain),
        }
    }

    pub(super) fn activate(&mut self, is_enabled: bool) {
        self.is_active = is_enabled;
        (self.angles, self.told, self.gain) = (self.start, self.start, self.start_gain);
    }

    pub(super) fn deactivate(&mut self) {
        self.is_active = false;
        (self.angles, self.told, self.gain) = (Angles::default(), Angles::default(), 0.0);
        self.seconds = 0.0;
        self.last_direction = None;
    }

    pub(super) fn hear(&mut self, event: LocalEvent) -> bool {
        if self.release == Some(event) {
            self.from.captured = None;
            self.from.part = 0.0;
            return true;
        }
        self.snaps |= self.snap == Some(event);
        false
    }

    pub(super) fn update(&mut self, seconds: f32, surroundings: &Surroundings) {
        self.is_active = surroundings.is_enabled;
        self.seconds = seconds;
        let around = surroundings.around;
        let wanted = match self.wants {
            Wants::Appointed => around.appointed,
            Wants::WatchedWeapon => around.watched_weapon.or(around.appointed),
            Wants::Aim => around.aim.or(around.appointed),
            Wants::Fixed => Some(self.fixed),
        };
        self.target = wanted.map(|target| around.seen(target));
    }

    pub(super) fn modify(&mut self, output: &mut Output, surroundings: &Surroundings) {
        let skeleton = surroundings.skeleton;
        if self.takes_captured
            && let Some(pose) = &output.captured.direct
            && let Some(source) = bone(self.source).filter(|source| *source < pose.bones.len())
        {
            self.from.captured = pose.in_model(skeleton).bones.get(source).copied();
            self.from.part = 0.0;
        }
        let count = skeleton.bones().len();
        let [Some(first), Some(last)] = [self.first, self.last].map(|number| bone(number).filter(|bone| *bone < count))
        else {
            return;
        };
        let mut pose = output.moving(skeleton);
        let source = pose.in_model(bone(self.source).filter(|source| *source < count).unwrap_or_default());
        self.from.follow(source, gain_in(self.captured_gain, self.seconds));
        let source = output.motion * self.from.place;
        let direction = pointing(source.rotation, AHEAD);

        let target = self.target.filter(|_| self.is_on);
        let wanted = target.map(|target| self.angles_to(target - source.translation, direction));
        let mut goal = wanted.unwrap_or_default();
        let is_unwrapped = self.take_the_short_way(&mut goal.heading);
        let direction_in_world = pointing(surroundings.around.place.rotation, direction);
        if target.is_some()
            && self.is_steady
            && let Some(last) = self.last_direction
        {
            self.make_up_for_turns(last, direction_in_world, goal);
        }
        self.follow(goal, target.is_some());
        if let Some(chain) = skeleton.chain(first, last)
            && self.angles != Angles::default()
        {
            turn_chain(&mut pose, skeleton, &chain, self.angles);
            output.take_all(pose.into_pose());
        }
        if is_unwrapped {
            wrap(&mut self.angles.heading, -PI, PI);
        }
        self.told = self.angles;
        if self.is_from_character {
            let ahead = pointing(output.motion.rotation, AHEAD);
            self.told.heading -= heading_between(direction, ahead);
            self.told.pitch -= pitch_between(direction, ahead);
        }
        self.last_direction = Some(direction_in_world);
    }

    /// How far to turn from where the source points to something, within the limits.
    fn angles_to(&self, way: Vec3, direction: Vec3) -> Angles {
        let way = way.normalize_or_zero();
        let Sides { left, right, up, down } = self.limits;
        let heading = heading_between(direction, way);
        Angles {
            heading: if self.has_limits() { limit(heading, -right.to_radians(), left.to_radians()) } else { heading },
            pitch: limit(pitch_between(direction, way), -down.to_radians(), up.to_radians()),
        }
    }

    fn has_limits(&self) -> bool {
        const HALF_TURN: f32 = 180.0;
        self.limits.left < HALF_TURN || self.limits.right < HALF_TURN
    }

    /// Something that can turn all the way round takes the short way to what is behind it. Then both angles count from 0
    /// to a whole turn for this step, and this says so.
    fn take_the_short_way(&mut self, goal: &mut f32) -> bool {
        let is_behind = |heading: f32| heading.abs() > FRAC_PI_2;
        if self.has_limits() || !(is_behind(*goal) || is_behind(self.angles.heading)) {
            return false;
        }
        let (mut wrapped_goal, mut wrapped) = (*goal, self.angles.heading);
        wrap(&mut wrapped_goal, 0.0, TAU);
        wrap(&mut wrapped, 0.0, TAU);
        let is_short = (wrapped_goal - wrapped).abs() < PI;
        if is_short {
            (*goal, self.angles.heading) = (wrapped_goal, wrapped);
        }
        is_short
    }

    /// Takes back what the source turned by itself since the last step, but never beyond the goal.
    fn make_up_for_turns(&mut self, last: Vec3, direction: Vec3, goal: Angles) {
        fn part(turned: f32, left: f32) -> f32 {
            if left > 0.0 { limit(turned, 0.0, left) } else { limit(turned, left, 0.0) }
        }
        let angles = &mut self.angles;
        angles.heading -= part(heading_between(last, direction), angles.heading - goal.heading);
        angles.pitch -= part(pitch_between(last, direction), angles.pitch - goal.pitch);
    }

    fn follow(&mut self, goal: Angles, has_target: bool) {
        /// Angles in radians that make no difference.
        const NEAR: f32 = 0.01;
        self.gain = if std::mem::take(&mut self.snaps) {
            1.0
        } else {
            (if has_target { self.on } else { self.off }).follow(self.gain, self.seconds)
        };
        let Angles { heading, pitch } = &mut self.angles;
        *heading += (goal.heading - *heading) * self.gain;
        *pitch += (goal.pitch - *pitch) * self.gain;
        if !has_target {
            for angle in [&mut *heading, &mut *pitch] {
                if angle.abs() < NEAR {
                    *angle = 0.0;
                }
            }
        }
        if (goal.heading - *heading).abs() < NEAR && (goal.pitch - *pitch).abs() < NEAR {
            self.gain = 0.0;
        }
    }
}

/// Turns a chain of bones, each by the same part of the angles, about axes of the model.
fn turn_chain(pose: &mut MovingPose, skeleton: &Skeleton, chain: &[usize], angles: Angles) {
    let part = 1.0 / chain.len() as f32; // skeletons are small
    let parent = chain.first().and_then(|first| skeleton.bones()[*first].parent);
    let mut around = parent.map_or(Quat::IDENTITY, |parent| pose.in_model(parent).rotation);
    for &bone in chain {
        let inverse = around.conjugate();
        let axis = |axis: Vec3| turned(inverse, axis).normalize_or_zero();
        let turn = about(axis(Vec3::Z), part * angles.heading) * about(axis(AHEAD.cross(Vec3::Z)), part * angles.pitch);
        let mut place = pose.in_parent(bone);
        place.rotation = turn * place.rotation;
        pose.set_in_parent(bone, place);
        around *= place.rotation;
    }
}

/// Brings a number between two others by adding or taking away what is between them.
fn wrap(number: &mut f32, low: f32, high: f32) {
    let rest = (*number - low) % (high - low);
    if *number > high {
        *number = rest + low;
    } else if *number < low {
        *number = rest + high;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{Around, tests::*},
        *,
    };

    const QUICK: Gains = Gains { gain: 1.0, lead_in: 1.0 };
    const RELEASE: LocalEvent = LocalEvent(5);

    /// The two bones in the middle of a spine turn, so that the top points at something.
    fn direct() -> Direct {
        Direct {
            is_on: true,
            wants: Wants::Aim,
            fixed: Vec3::ZERO,
            source: 3,
            first: 1,
            last: 2,
            limits: Sides { left: 60.0, right: 60.0, up: 45.0, down: 45.0 },
            on: QUICK,
            off: QUICK,
            start: Angles::default(),
            start_gain: 0.0,
            takes_captured: true,
            captured_gain: 1.0,
            release: Some(RELEASE),
            is_steady: false,
            snap: None,
            is_from_character: false,
            is_active: false,
            told: Angles::default(),
            gain: 0.0,
            target: None,
            seconds: 0.0,
            angles: Angles::default(),
            snaps: false,
            from: Source { place: Placement::IDENTITY, captured: None, part: 1.0 },
            last_direction: None,
        }
    }

    /// Lets time pass for something that plays with the lowest bone turned.
    fn step(direct: &mut Direct, aim: Option<Vec3>, turn: Quat, captured: Option<Quat>) -> Vec3 {
        let skeleton = spine();
        let around = Around { aim, ..Around::default() };
        let turned = |turn: Quat| {
            let mut pose = skeleton.rest_pose();
            pose.bones[0].rotation = turn;
            pose
        };
        let mut output = at_rest(&skeleton);
        output.take_all(turned(turn));
        output.captured.direct = captured.map(|turn| turned(turn).into());
        let surroundings = surroundings(&skeleton, &around);
        direct.update(1.0 / 30.0, &surroundings);
        direct.modify(&mut output, &surroundings);
        looks(&output, &skeleton, 3)
    }

    fn aside(degrees: f32) -> Vec3 {
        Quat::from_rotation_z(degrees.to_radians()) * Vec3::Y
    }

    #[test]
    fn a_weapon_points_at_its_target_within_its_limits() {
        let mut direct = direct();
        direct.activate(true);
        for (wanted, expected) in [(40.0, 40.0), (-50.0, -50.0), (100.0, 60.0)] {
            let way = step(&mut direct, Some(aside(wanted) * 1e5), Quat::IDENTITY, None);
            assert!(way.abs_diff_eq(aside(expected), 1e-3), "{wanted}: {way}");
            assert!((direct.told.heading.to_degrees() - expected).abs() < 0.1, "{:?}", direct.told);
        }
        assert_eq!(step(&mut direct, None, Quat::IDENTITY, None), Vec3::Y);
    }

    #[test]
    fn a_captured_pose_counts_until_it_is_released() {
        let mut direct = direct();
        direct.activate(true);
        let (target, recoil) = (Some(aside(30.0) * 1e5), Quat::from_rotation_z(0.2));
        step(&mut direct, target, Quat::IDENTITY, Some(Quat::IDENTITY));
        // The weapon jumps in the animation, and the aim does not make up for it.
        let way = step(&mut direct, target, recoil, None);
        assert!(way.abs_diff_eq(recoil * aside(30.0), 1e-3), "{way}");
        assert!(direct.hear(RELEASE));
        let way = step(&mut direct, target, recoil, None);
        assert!(way.abs_diff_eq(aside(30.0), 1e-3), "{way}");
    }

    #[test]
    fn angles_can_be_told_as_seen_by_the_character() {
        let mut direct = Direct { is_from_character: true, ..direct() };
        direct.activate(true);
        step(&mut direct, Some(aside(50.0) * 1e5), Quat::from_rotation_z(20.0_f32.to_radians()), None);
        assert!((direct.angles.heading.to_degrees() - 30.0).abs() < 0.1, "{:?}", direct.angles);
        assert!((direct.told.heading.to_degrees() - 50.0).abs() < 0.1, "{:?}", direct.told);
    }

    #[test]
    fn what_can_turn_all_round_takes_the_short_way() {
        let limits = Sides { left: 180.0, right: 180.0, up: 45.0, down: 45.0 };
        let slow = Gains { gain: 0.5, lead_in: 1.0 };
        let mut direct = Direct { limits, ..direct() };
        direct.activate(true);
        step(&mut direct, Some(aside(170.0) * 1e5), Quat::IDENTITY, None);
        direct.on = slow;
        step(&mut direct, Some(aside(-170.0) * 1e5), Quat::IDENTITY, None);
        assert!((direct.angles.heading.abs().to_degrees() - 180.0).abs() < 0.1, "{:?}", direct.angles);
    }

    #[test]
    fn numbers_are_brought_between_two_others() {
        let wrapped = |mut number: f32| {
            wrap(&mut number, -180.0, 180.0);
            number
        };
        assert_eq!([-190.0, -10.0, 180.0, 200.0].map(wrapped), [170.0, -10.0, 180.0, -160.0]);
    }
}
