//! What a graph says about the ragdoll of its character, and the modifiers that say it.

mod find;
mod rise;

use std::sync::Arc;

use f4_formats::Result;
use glam::Vec3;

use super::{
    blend::Output,
    node::{Mask, Signal},
    variables::Slot,
};
use crate::{
    members::Members,
    pose::{Placement, Pose},
    ragdoll::{Ragdoll, frame::Marks},
    skeleton::Skeleton,
};

pub(super) use self::{
    find::{Finder, Finding},
    rise::Rise,
};

/// The ragdoll of a character as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct Bodies {
    /// Its bones, and how they follow from those of the character.
    pub ragdoll: Arc<Ragdoll>,
    /// Where its bones are in the world.
    pub pose: Pose,
    /// How fast each bone moves, in units of the game a second.
    pub velocities: Vec<Vec3>,
    /// How the actor lay last, with what it took over from the ragdoll. Each bone is in the space of its parent.
    pub actor: Pose,
}

/// What comes out of a graph for the ragdoll. What nothing is said about is missing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RagdollControls {
    /// Bones whose bodies are pushed towards the pose.
    pub followed: Option<Shares<Follow>>,
    /// How many seconds it takes until they follow the animation, and not how they lay at first.
    pub begin: Option<f32>,
    /// Bones whose joints pull towards the pose.
    pub powered: Option<Shares<Power>>,
    /// How the place of the character follows from the ragdoll.
    pub place: Option<PlaceMode>,
    /// Bones that only the animation moves, as weights of which 1 counts.
    pub held: Option<(f32, Vec<f32>)>,
    /// How much of the animation there is in the pose of the character, from 0 to 1. The rest is that of the ragdoll.
    pub animation: Option<f32>,
}

/// Something that bones of a ragdoll do.
#[derive(Clone, Debug, PartialEq)]
pub struct Shares<T> {
    /// How much it counts in all.
    pub part: f32,
    /// What each bone does. Those with nothing do not take part.
    pub bones: Vec<Option<T>>,
}

/// How the place of a character follows from its ragdoll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceMode {
    /// Not at all.
    Kept,
    /// It is where three bones of the animation are at those of the ragdoll. Without them it is kept. These are the
    /// numbers that files have for bones, see [`Ragdoll::bone`](crate::ragdoll::Ragdoll::bone).
    Matched(Option<[usize; 3]>),
    /// It is that of the first bone.
    Root,
}

/// How a joint pulls a bone to how it is turned in the animation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Power {
    /// The highest torque, in kilograms times square meters by square seconds, as in files.
    pub torque: f32,
    /// Which part of the way that is left it goes in a step.
    pub stiffness: f32,
    /// Which part of the speed that is wrong it takes away in a step.
    pub damping: f32,
    /// How fast it goes for each radian of the way that is left.
    pub speed_by_distance: f32,
    /// How fast it always goes at least.
    pub least_speed: f32,
}

/// How a body goes along with an animation. Parts are for each step. Lengths are in meters, as in files.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Follow {
    /// How much it goes by where the bone above really is, and not by where the animation has that.
    pub by_parent: f32,
    /// How much of its own speed it loses.
    pub damping: f32,
    /// How much of the change of speed of the animation it gets.
    pub acceleration: f32,
    /// How much of the speed that it lacks it gets.
    pub velocity: f32,
    /// How much of the way that it lacks it goes.
    pub position: f32,
    /// How fast it goes at most for that, and how fast it turns.
    pub position_speed: [f32; 2],
    /// How much of the way to its exact place it goes.
    pub snap: f32,
    /// How fast it goes at most for that, and how fast it turns.
    pub snap_speed: [f32; 2],
    /// How far it can be away from its exact place before it is pushed less, and how far it can be turned away.
    pub snap_distance: [f32; 2],
}

/// Numbers that can be mixed.
pub(super) trait Numbers: Copy + Default {
    /// Adds another one so many times.
    fn add(&mut self, other: &Self, weight: f32);
    /// Changes all by a factor.
    fn scale(&mut self, factor: f32);
}

impl Power {
    /// The same with only a part of its torque.
    #[must_use]
    pub fn scaled(self, part: f32) -> Self {
        Self { torque: self.torque * part, ..self }
    }

    fn numbers(&mut self) -> [&mut f32; 5] {
        [&mut self.torque, &mut self.stiffness, &mut self.damping, &mut self.speed_by_distance, &mut self.least_speed]
    }

    fn read(data: Members) -> Result<Self> {
        Ok(Self {
            torque: data.real("maxForce")?,
            stiffness: data.real("tau")?,
            damping: data.real("damping")?,
            speed_by_distance: data.real("proportionalRecoveryVelocity")?,
            least_speed: data.real("constantRecoveryVelocity")?,
        })
    }
}

impl Follow {
    fn numbers(&mut self) -> [&mut f32; 12] {
        let [position_speed, position_spin] = &mut self.position_speed;
        let [snap_speed, snap_spin] = &mut self.snap_speed;
        let [snap_way, snap_turn] = &mut self.snap_distance;
        [
            &mut self.by_parent,
            &mut self.damping,
            &mut self.acceleration,
            &mut self.velocity,
            &mut self.position,
            position_speed,
            position_spin,
            &mut self.snap,
            snap_speed,
            snap_spin,
            snap_way,
            snap_turn,
        ]
    }

    fn read(data: Members) -> Result<Self> {
        let pair = |one, other| Ok::<_, f4_formats::Error>([data.real(one)?, data.real(other)?]);
        Ok(Self {
            by_parent: data.real("hierarchyGain")?,
            damping: data.real("velocityDamping")?,
            acceleration: data.real("accelerationGain")?,
            velocity: data.real("velocityGain")?,
            position: data.real("positionGain")?,
            position_speed: pair("positionMaxLinearVelocity", "positionMaxAngularVelocity")?,
            snap: data.real("snapGain")?,
            snap_speed: pair("snapMaxLinearVelocity", "snapMaxAngularVelocity")?,
            snap_distance: pair("snapMaxLinearDistance", "snapMaxAngularDistance")?,
        })
    }
}

impl Numbers for Power {
    fn add(&mut self, other: &Self, weight: f32) {
        let mut other = *other;
        self.numbers().into_iter().zip(other.numbers()).for_each(|(sum, number)| *sum += *number * weight);
    }

    fn scale(&mut self, factor: f32) {
        self.numbers().into_iter().for_each(|number| *number *= factor);
    }
}

impl Numbers for Follow {
    fn add(&mut self, other: &Self, weight: f32) {
        let mut other = *other;
        self.numbers().into_iter().zip(other.numbers()).for_each(|(sum, number)| *sum += *number * weight);
    }

    fn scale(&mut self, factor: f32) {
        self.numbers().into_iter().for_each(|number| *number *= factor);
    }
}

impl Numbers for f32 {
    fn add(&mut self, other: &Self, weight: f32) {
        *self += other * weight;
    }

    fn scale(&mut self, factor: f32) {
        *self *= factor;
    }
}

impl<T: Copy> Shares<T> {
    /// What a bone does.
    pub fn get(&self, bone: usize) -> Option<T> {
        self.bones.get(bone).copied().flatten()
    }

    /// The same for some bones, or for all if none is named.
    fn of(bones: &[i16], count: usize, item: T) -> Self {
        let is_named = |bone: usize| bones.is_empty() || bones.iter().any(|&named| usize::try_from(named) == Ok(bone));
        Self { part: 1.0, bones: (0..count).map(|bone| is_named(bone).then_some(item)).collect() }
    }

    /// Lets something go over this. Bones that do not take part in it stay as they are.
    fn overlay(before: Option<Self>, over: Self) -> Self {
        let Some(before) = before else { return over };
        let bones = over.bones.iter().enumerate().map(|(bone, item)| item.or(before.get(bone)));
        Self { part: 1.0, bones: bones.collect() }
    }
}

impl RagdollControls {
    /// How much following and pulling count.
    pub fn parts(&self) -> [f32; 2] {
        [
            self.followed.as_ref().map_or(0.0, |shares| shares.part),
            self.powered.as_ref().map_or(0.0, |shares| shares.part),
        ]
    }

    /// Whether only the animation moves a bone, whatever else is said about it.
    pub fn holds(&self, bone: usize) -> bool {
        let Some((part, weights)) = &self.held else { return false };
        *part >= 1.0 && weights.get(bone).is_some_and(|weight| *weight >= 1.0)
    }

    /// The same with everything counting so many times as much.
    pub(super) fn scale(&mut self, scale: f32) {
        let parts = [
            self.followed.as_mut().map(|shares| &mut shares.part),
            self.powered.as_mut().map(|shares| &mut shares.part),
        ];
        let held = self.held.as_mut().map(|(part, _)| part);
        parts.into_iter().chain([held]).flatten().for_each(|part| *part *= scale);
    }

    /// How much of the pose comes from the ragdoll.
    pub fn part_of_ragdoll(&self) -> f32 {
        1.0 - self.animation.unwrap_or(0.0)
    }
}

/// What several things that play at once say, as it is added up.
#[derive(Debug, Default)]
pub(super) struct RagdollMix {
    sums: RagdollControls,
    /// How much was added for each bone.
    followed: Vec<f32>,
    powered: Vec<f32>,
    /// How much was added for [`RagdollControls::begin`], `held`, `animation` and `place`.
    totals: [f32; 4],
}

impl RagdollMix {
    /// How many things are said about a ragdoll.
    pub const KINDS: usize = 6;

    /// Adds what one says. `share` gives how much that counts, and is asked once for each thing that is said.
    pub fn add(&mut self, controls: &RagdollControls, share: &mut impl FnMut(usize) -> f32) {
        let sums = &mut self.sums;
        add_shares(&mut sums.followed, &mut self.followed, controls.followed.as_ref(), || share(0));
        if let Some(begin) = controls.begin {
            let share = share(1);
            *sums.begin.get_or_insert(0.0) += begin * share;
            self.totals[0] += share;
        }
        add_shares(&mut sums.powered, &mut self.powered, controls.powered.as_ref(), || share(2));
        if let Some(place) = controls.place {
            self.totals[3] += share(3);
            sums.place = Some(place);
        }
        if let Some((part, weights)) = &controls.held {
            let share = share(4);
            let (sum, held) = sums.held.get_or_insert_with(|| (0.0, vec![0.0; weights.len()]));
            *sum += part * share;
            held.iter_mut().zip(weights).for_each(|(sum, weight)| *sum += weight * share);
            self.totals[1] += share;
        }
        if let Some(animation) = controls.animation {
            let share = share(5);
            *sums.animation.get_or_insert(0.0) += animation * share;
            self.totals[2] += share;
        }
    }

    /// The means of everything that was added, and the sums of how much it counts.
    pub fn finish(self) -> RagdollControls {
        let Self { mut sums, followed, powered, totals } = self;
        let [begin, held, animation, place] = totals;
        sums.followed = finish_shares(sums.followed, &followed);
        sums.powered = finish_shares(sums.powered, &powered);
        sums.begin = sums.begin.filter(|_| begin > 0.0).map(|number| number / begin);
        sums.animation = sums.animation.filter(|_| animation > 0.0).map(|number| number / animation);
        sums.place = sums.place.filter(|_| place > 0.0);
        sums.held = sums.held.filter(|(part, _)| *part > 0.0 && held > 0.0);
        if let Some((_, weights)) = &mut sums.held {
            weights.iter_mut().for_each(|weight| *weight /= held);
        }
        sums
    }
}

fn add_shares<T: Numbers>(
    sums: &mut Option<Shares<T>>,
    totals: &mut Vec<f32>,
    added: Option<&Shares<T>>,
    share: impl FnOnce() -> f32,
) {
    let Some(added) = added else { return };
    let share = share();
    let sums = sums.get_or_insert_with(|| Shares { part: 0.0, bones: vec![None; added.bones.len()] });
    totals.resize(sums.bones.len(), 0.0);
    sums.part += share * added.part;
    for ((sum, total), item) in sums.bones.iter_mut().zip(totals).zip(&added.bones) {
        if let Some(item) = item.filter(|_| share != 0.0) {
            sum.get_or_insert_default().add(&item, share);
            *total += share;
        }
    }
}

fn finish_shares<T: Numbers>(sums: Option<Shares<T>>, totals: &[f32]) -> Option<Shares<T>> {
    let mut sums = sums.filter(|sums| sums.part > 0.0)?;
    for (sum, total) in sums.bones.iter_mut().zip(totals) {
        if let Some(sum) = sum {
            sum.scale(total.recip());
        }
    }
    Some(sums)
}

/// A modifier that says something about the ragdoll.
#[derive(Clone, Debug)]
pub(super) enum RagdollModifier {
    /// Lets joints pull.
    Powered {
        power: Power,
        bones: Box<[i16]>,
        /// How much of the torque each bone gets. If there are any, they count in place of `bones`.
        weights: Mask,
        place: PlaceOf,
        animation: f32,
    },
    /// Lets bodies follow.
    Followed { follow: Follow, bones: Box<[i16]>, begin: f32, animation: f32 },
    /// Lets only the animation move bones.
    Held { bones: Box<[i16]> },
    /// Lets somebody get up where their ragdoll lies.
    Rise(Rise),
    /// Tells when one of some bodies touches something.
    Touch {
        sent: Signal,
        bones: Box<[i16]>,
        /// Whether one has, and nobody was told yet.
        is_touched: bool,
    },
}

/// How a file says what becomes of the place of the character.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlaceOf {
    mode: i64,
    /// Variables can name the bones.
    marks: [i16; 3],
}

/// A number in such a modifier that a variable can be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Torque,
    Animation,
    /// One of the three bones that say where a pose is.
    Mark(usize),
    /// The bone whose speed says whether a ragdoll still moves.
    Hips,
}

impl PlaceOf {
    fn read(data: Members) -> Result<Self> {
        let marks = [
            number(data, "poseMatchingBone0")?,
            number(data, "poseMatchingBone1")?,
            number(data, "poseMatchingBone2")?,
        ];
        Ok(Self { mode: data.integer("mode")?, marks })
    }

    /// There is nothing if the modifier leaves that to others.
    fn mode(&self) -> Option<PlaceMode> {
        match self.mode {
            2 => Some(PlaceMode::Matched(marks_of(self.marks))),
            3 => None,
            4 => Some(PlaceMode::Root),
            _ => Some(PlaceMode::Kept),
        }
    }
}

/// The number of a bone, which is negative for none.
fn number(members: Members, name: &str) -> Result<i16> {
    let number = members.integer(name)?;
    number.try_into().map_err(|_| members.invalid(format!("no bone {number}")))
}

/// Finds three bones of a ragdoll by the numbers that a node has for them.
///
/// The node keeps the numbers of the ragdoll then, and takes them for its own the next time. That is a bug of the original.
/// Where the two have their bones in another order, and no variable gives the numbers anew, somebody who falls for the
/// second time is compared with the animations by other bones.
fn find_marks(marks: &mut [i16; 3], ragdoll: &Ragdoll) -> Option<Marks> {
    let found = marks_of(*marks)?.map(|mark| ragdoll.bone(mark));
    for (mark, found) in marks.iter_mut().zip(found) {
        *mark = i16::try_from(found).ok()?;
    }
    Marks::new(found, ragdoll.skeleton().bones().len())
}

/// Bones that are all named.
fn marks_of(marks: [i16; 3]) -> Option<[usize; 3]> {
    let [root, other, another] = marks.map(|mark| usize::try_from(mark).ok());
    Some([root?, other?, another?])
}

impl Setting {
    /// The setting that a path in a file means, for classes of these modifiers.
    pub fn find(class: &str, path: &str) -> Option<Self> {
        let bones = ["rootBoneIndex", "otherBoneIndex", "anotherBoneIndex"];
        match (class, path) {
            ("hkbPoweredRagdollControlsModifier", "controlData/maxForce") => Some(Self::Torque),
            ("hkbPoweredRagdollControlsModifier" | "hkbRigidBodyRagdollControlsModifier", "animationBlendFraction") => {
                Some(Self::Animation)
            }
            ("hkbPoweredRagdollControlsModifier", _) => {
                let mark = path.strip_prefix("worldFromModelModeData/poseMatchingBone")?;
                mark.parse().ok().filter(|mark| *mark < bones.len()).map(Self::Mark)
            }
            ("hkbPoseMatchingGenerator", "pelvisIndex") => Some(Self::Hips),
            ("hkbGetUpModifier" | "hkbPoseMatchingGenerator", _) => {
                bones.iter().position(|bone| *bone == path).map(Self::Mark)
            }
            _ => None,
        }
    }
}

impl RagdollModifier {
    /// Reads a modifier. There is none if it is of another kind.
    pub fn read(members: Members, weights: Mask, sent: Signal) -> Result<Option<Self>> {
        let bones = |name| {
            let bones = members.object(name)?.map(|bones| super::read::bone_numbers(Members(bones))).transpose()?;
            Ok::<Box<[i16]>, f4_formats::Error>(
                bones.map_or_else(Box::default, |bones| bones.iter().copied().collect()),
            )
        };
        Ok(Some(match members.0.class_name() {
            "hkbPoweredRagdollControlsModifier" => Self::Powered {
                power: Power::read(members.part("controlData")?)?,
                bones: bones("bones")?,
                weights,
                place: PlaceOf::read(members.part("worldFromModelModeData")?)?,
                animation: members.real("animationBlendFraction")?,
            },
            "hkbRigidBodyRagdollControlsModifier" => {
                let data = members.part("controlData")?;
                Self::Followed {
                    follow: Follow::read(data.part("keyFrameControlData")?)?,
                    bones: bones("bones")?,
                    begin: data.real("durationToBlend")?,
                    animation: members.real("animationBlendFraction")?,
                }
            }
            // It could also put bones to places, but the game never says that one of them counts.
            "hkbKeyframeBonesModifier" => Self::Held { bones: bones("keyframedBonesList")? },
            "hkbGetUpModifier" => Self::Rise(Rise::read(members)?),
            "BSRagdollContactListenerModifier" => Self::Touch { sent, bones: bones("bones")?, is_touched: false },
            _ => return Ok(None),
        }))
    }

    /// A number that a variable is bound to.
    pub fn slot(&mut self, setting: Setting) -> Option<Slot<'_>> {
        match (self, setting) {
            (Self::Powered { power, .. }, Setting::Torque) => Some(Slot::Real(&mut power.torque)),
            (Self::Powered { animation, .. } | Self::Followed { animation, .. }, Setting::Animation) => {
                Some(Slot::Real(animation))
            }
            (Self::Powered { place, .. }, Setting::Mark(mark)) => place.marks.get_mut(mark).map(Slot::Short),
            (Self::Rise(rise), Setting::Mark(mark)) => rise.marks.get_mut(mark).map(Slot::Short),
            _ => None,
        }
    }

    pub fn activate(&mut self) {
        if let Self::Rise(rise) = self {
            rise.activate();
        }
    }

    /// Lets time pass, and gives the event that comes.
    pub fn update(&mut self, seconds: f32) -> Option<Signal> {
        match self {
            Self::Rise(rise) => rise.update(seconds),
            Self::Touch { sent, is_touched, .. } => return std::mem::take(is_touched).then(|| sent.clone()),
            Self::Powered { .. } | Self::Followed { .. } | Self::Held { .. } => {}
        }
        None
    }

    /// Changes what was played for somebody with a ragdoll, who was at `place` before. `weights` are those of a mask.
    pub fn modify(
        &mut self,
        output: &mut Output,
        skeleton: &Skeleton,
        bodies: &Bodies,
        place: &Placement,
        weights: &[f32],
    ) {
        if let Self::Rise(rise) = self {
            let pose = output.moving(skeleton).into_pose();
            output.motion = place.inverse() * rise.place(bodies, &pose, *place * output.motion);
        } else {
            let controls = output.controls.ragdoll.get_or_insert_default();
            self.say(Arc::make_mut(controls), bodies.ragdoll.skeleton().bones().len(), weights);
        }
    }

    /// The mask with how much of its torque each bone gets.
    pub fn mask(&self) -> Option<&Mask> {
        if let Self::Powered { weights, .. } = self { Some(weights) } else { None }
    }

    /// Hears that something touched a bone, by its number in the graph.
    pub fn touch(&mut self, is_touched: &dyn Fn(usize) -> bool) {
        if let Self::Touch { bones, is_touched: was_touched, .. } = self {
            *was_touched |= bones.iter().any(|&bone| usize::try_from(bone).is_ok_and(is_touched));
        }
    }

    /// Says something about the ragdoll, which has so many bones. `weights` are those of a mask.
    fn say(&self, controls: &mut RagdollControls, count: usize, weights: &[f32]) {
        match self {
            Self::Powered { power, bones, place, animation, .. } => {
                let shares = if weights.is_empty() {
                    Shares::of(bones, count, *power)
                } else {
                    let weight = |bone| weights.get(bone).copied().unwrap_or(1.0);
                    Shares { part: 1.0, bones: (0..count).map(|bone| Some(power.scaled(weight(bone)))).collect() }
                };
                controls.powered = Some(Shares::overlay(controls.powered.take(), shares));
                controls.place = place.mode().or(controls.place);
                controls.animation = Some(*animation);
            }
            Self::Followed { follow, bones, begin, animation } => {
                let shares = Shares::of(bones, count, *follow);
                controls.followed = Some(Shares::overlay(controls.followed.take(), shares));
                controls.animation = Some(*animation);
                controls.begin = Some(*begin);
            }
            Self::Held { bones } => {
                let is_named = |bone: usize| bones.iter().any(|&named| usize::try_from(named) == Ok(bone));
                controls.held = Some((1.0, (0..count).map(|bone| f32::from(is_named(bone))).collect()));
            }
            Self::Rise(_) | Self::Touch { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PlaceMode, Power, RagdollControls, RagdollMix, RagdollModifier, Shares, find_marks};
    use crate::graph::{names::LocalEvent, node::Signal};
    use crate::ragdoll::{Ragdoll, frame::Marks};

    fn power(torque: f32) -> Option<Power> {
        Some(Power { torque, ..Power::default() })
    }

    fn mix(parts: &[(f32, &RagdollControls)]) -> RagdollControls {
        let mut mix = RagdollMix::default();
        parts.iter().for_each(|(weight, controls)| mix.add(controls, &mut |_| *weight));
        mix.finish()
    }

    #[test]
    fn a_bone_gets_the_mean_of_those_that_move_it() {
        let one = RagdollControls {
            powered: Some(Shares { part: 1.0, bones: vec![power(100.0), power(100.0), None] }),
            held: Some((1.0, vec![1.0, 0.0, 0.0])),
            animation: Some(1.0),
            place: Some(PlaceMode::Kept),
            ..RagdollControls::default()
        };
        let other = RagdollControls {
            powered: Some(Shares { part: 1.0, bones: vec![power(20.0), None, None] }),
            place: Some(PlaceMode::Root),
            ..RagdollControls::default()
        };
        let mixed = mix(&[(0.75, &one), (0.25, &other)]);
        assert_eq!(mixed.powered, Some(Shares { part: 1.0, bones: vec![power(80.0), power(100.0), None] }));
        // The last one says where somebody is. What only one of them says is not less for that.
        assert_eq!((mixed.place, mixed.animation), (Some(PlaceMode::Root), Some(1.0)));
        // Three quarters of being held is not being held.
        assert!(one.holds(0) && !one.holds(1) && !mixed.holds(0));
        assert_eq!(mix(&[(0.0, &one)]), RagdollControls::default());
    }

    #[test]
    fn a_modifier_goes_over_the_one_before() {
        let before = Shares::of(&[], 3, 1.0_f32);
        let over = Shares::of(&[2], 3, 5.0_f32);
        assert_eq!(over.bones, [None, None, Some(5.0)]);
        assert_eq!(Shares::overlay(Some(before), over.clone()).bones, [Some(1.0), Some(1.0), Some(5.0)]);
        assert_eq!(Shares::overlay(None, over.clone()), over);
    }

    #[test]
    fn whoever_waits_for_a_touch_is_told_once() {
        let signal = Signal { event: Some(LocalEvent(3)), payload: None };
        let mut modifier = RagdollModifier::Touch { sent: signal.clone(), bones: [1, 2].into(), is_touched: false };
        modifier.touch(&|bone| bone == 0);
        assert!(modifier.update(0.1).is_none());
        modifier.touch(&|bone| bone == 2);
        // What comes before the next step does not take it back.
        modifier.touch(&|_| false);
        assert_eq!(modifier.update(0.1).and_then(|sent| sent.event), signal.event);
        assert!(modifier.update(0.1).is_none());
    }

    /// The bug of the original that is kept: each time, the numbers are taken for those of a graph again.
    #[test]
    fn bones_that_were_found_are_others_the_next_time() {
        let ragdoll = Ragdoll::standing(vec![1, 2, 0]);
        let mut marks = [0, 1, 2];
        let found = [[1, 2, 0], [2, 0, 1], [0, 1, 2]];
        for expected in found {
            assert_eq!(find_marks(&mut marks, &ragdoll), Marks::new(expected, 3));
            assert_eq!(marks.map(|mark| mark as usize), expected);
        }
        assert_eq!(find_marks(&mut [0, -1, 2], &ragdoll), None);
    }
}
