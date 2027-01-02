//! Feet on the ground, and a body that follows them.

use f4_formats::Result;
use glam::{Mat3, Quat, Vec3, Vec4Swizzles};

use super::controls::{FootControls, Gain, gain_in};
use crate::{
    feet::{Foot, Ground, Leg, Speed, Step},
    graph::{Played, Project},
    members::Members,
    pose::{Placement, Pose, turned},
    reach::{Limb, MovingPose, turn::shortest},
    skeleton::Skeleton,
};

/// The legs of a character that can stand on uneven ground.
#[derive(Clone, Debug)]
pub struct FeetInfo {
    legs: Box<[LegInfo]>,
    /// How far above and below an ankle ground is looked for.
    feels_up: f32,
    feels_down: f32,
    keeps_toe_up: bool,
    /// How much of a slope the body takes over that goes ahead, and that goes to the side.
    align_ahead: f32,
    align_aside: f32,
    axes: Axes,
}

/// Which ways a model looks.
#[derive(Clone, Copy, Debug)]
struct Axes {
    up: Vec3,
    ahead: Vec3,
    right: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct LegInfo {
    limb: Limb,
    toe: Vec3,
    planted_height: f32,
    raised_height: f32,
    min_height: f32,
    max_height: f32,
    /// How far the ankle may turn away from where it is at rest.
    max_ankle: f32,
}

/// The feet of a character. [`Feet::stand`] puts them on the ground.
#[derive(Clone, Debug)]
pub struct Feet {
    info: FeetInfo,
    skeleton: Skeleton,
    /// Nothing until they first stand, and after they were not to.
    legs: Vec<Standing>,
    /// Whether they ever stood.
    has_stood: bool,
    /// How much the graph meant it before.
    last: f32,
    /// How fast the body follows now, and how far it is to go.
    follows: f32,
    error: f32,
    stand: Stand,
    /// How each ankle was turned the last time, in the space of its parent. This stays while they rest.
    ankles: Vec<Option<Quat>>,
}

/// What a leg remembers.
#[derive(Clone, Debug)]
struct Standing {
    foot: Foot,
    too_low: f32,
    /// The ground, once the body is to follow its slope.
    ground: Option<Vec3>,
    normal: Vec3,
    is_grounded: bool,
}

/// How the whole character has to move for its feet to reach the ground. Nothing here does that, as something can be in
/// its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// How much higher it belongs, in the world.
    pub shift: Vec3,
    /// How much it turns to follow the slope, in the world.
    pub turn: Quat,
    /// Whether a foot has ground that it can stand on.
    pub is_grounded: bool,
}

impl Stand {
    const AS_IT_IS: Self = Self { shift: Vec3::ZERO, turn: Quat::IDENTITY, is_grounded: false };
}

impl FeetInfo {
    /// Reads a `hkbFootIkDriverInfo` of a `hkbCharacterData`.
    pub fn read(members: Members, character: Members, skeleton: &Skeleton) -> Result<Self> {
        let legs = members.objects("legs")?.into_iter().map(Members).map(|leg| {
            let bone = |name: &str| -> Result<usize> {
                let bone = leg.count(name)?;
                let is_there = bone < skeleton.bones().len();
                is_there.then_some(bone).ok_or_else(|| leg.invalid(format!("there is no bone {bone}")))
            };
            let hinge = leg.vector("kneeAxisLS")?.xyz();
            Ok(LegInfo {
                limb: Limb {
                    min_angle: leg.real("minKneeAngleDegrees")?.to_radians(),
                    max_angle: leg.real("maxKneeAngleDegrees")?.to_radians(),
                    ..Limb::new(bone("hipIndex")?, bone("kneeIndex")?, bone("ankleIndex")?, hinge)
                },
                toe: leg.vector("footEndLS")?.xyz(),
                planted_height: leg.real("footPlantedAnkleHeightMS")?,
                raised_height: leg.real("footRaisedAnkleHeightMS")?,
                min_height: leg.real("minAnkleHeightMS")?,
                max_height: leg.real("maxAnkleHeightMS")?,
                max_ankle: leg.real("maxAnkleAngleDegrees")?.to_radians(),
            })
        });
        let axis = |name: &str| character.vector(name).map(|axis| axis.xyz());
        Ok(Self {
            legs: legs.collect::<Result<_>>()?,
            feels_up: members.real("raycastDistanceUp")?,
            feels_down: members.real("raycastDistanceDown")?,
            keeps_toe_up: members.flag("keepSourceFootEndAboveGround")?,
            align_ahead: members.real("forwardAlignFraction")?,
            align_aside: members.real("sidewaysAlignFraction")?,
            axes: Axes { up: axis("modelUpMS")?, ahead: axis("modelForwardMS")?, right: axis("modelRightMS")? },
        })
    }

    /// The legs of a character of some size that begin to stand.
    fn stand(&self, scale: f32) -> Vec<Standing> {
        let standing = |info: &LegInfo| {
            let leg = Leg {
                limb: info.limb,
                toe: info.toe * scale,
                up: Vec3::Z,
                model_up: self.axes.up,
                ground: 0.0,
                planted_height: info.planted_height * scale,
                raised_height: info.raised_height * scale,
                min_height: info.min_height * scale,
                max_height: info.max_height * scale,
                feels_up: self.feels_up * scale,
                feels_down: self.feels_down * scale,
                holds_still: false,
            };
            Standing { foot: Foot::new(leg), too_low: 0.0, ground: None, normal: Vec3::ZERO, is_grounded: false }
        };
        self.legs.iter().map(standing).collect()
    }

    /// The direction away from the ground below all feet, of which the body takes over as much as it may.
    fn slope(&self, legs: &[Standing], place: &Placement) -> Vec3 {
        let normal = if let [one, other] = legs {
            (one.normal + other.normal).normalize_or_zero()
        } else {
            let places: Vec<_> = legs.iter().map(|leg| leg.ground.unwrap_or_default()).collect();
            let Some(normal) = normal_of(&places) else { return turned(place.rotation, self.axes.up) };
            normal
        };
        if self.align_ahead >= 1.0 && self.align_aside >= 1.0 {
            return normal;
        }
        /// More upright than this, a side has no direction along the ground.
        const UPRIGHT: f32 = 1.0 - 1e-3;
        let up = turned(place.rotation, self.axes.up).normalize_or_zero();
        let aligned = if normal.abs_diff_eq(up, 1e-3) { place.rotation } else { shortest(up, normal) * place.rotation };
        let right = turned(place.rotation, self.axes.right).normalize_or_zero();
        if right.z.abs() > UPRIGHT {
            return turned(place.rotation, self.axes.up);
        }
        let level_ahead = Vec3::Z.cross(right).normalize_or_zero();
        let ahead = part_way(self.align_ahead, level_ahead, turned(aligned, self.axes.ahead));
        let aside = part_way(self.align_aside, level_ahead.cross(Vec3::Z), turned(aligned, self.axes.right));
        let normal = if (aside.dot(ahead).abs() - 1.0).abs() <= 1e-3 { up } else { aside.cross(ahead) };
        normal.normalize_or_zero()
    }
}

/// A part of the turn from one direction to another.
fn part_way(part: f32, from: Vec3, to: Vec3) -> Vec3 {
    if part >= 1.0 { to } else { turned(part_of(shortest(from, to), part), from).normalize_or_zero() }
}

/// A turn about the same axis that goes only a part as far.
fn part_of(turn: Quat, part: f32) -> Quat {
    let (axis, angle) = axis_and_angle(turn);
    if angle > 0.0 { Quat::from_axis_angle(axis, angle * part) } else { Quat::IDENTITY }
}

/// The axis of a rotation, and how far it turns about that, which is at most half a turn.
fn axis_and_angle(rotation: Quat) -> (Vec3, f32) {
    let rotation = if rotation.w < 0.0 { -rotation } else { rotation };
    (rotation.xyz().normalize_or_zero(), 2.0 * rotation.w.min(1.0).acos())
}

/// The direction away from the plane that is as near as possible to some points, by how far above or below it they are.
/// There is none if they are in a line.
fn normal_of(points: &[Vec3]) -> Option<Vec3> {
    let center = points.iter().sum::<Vec3>() / points.len() as f32; // few have more than four legs
    let (mut sums, mut heights) = (Mat3::ZERO, Vec3::ZERO);
    for point in points {
        let way = point - center;
        let flat = way.with_z(1.0);
        heights += flat * way.z;
        sums += Mat3::from_cols(flat * flat.x, flat * flat.y, flat);
    }
    let slopes = (sums.determinant() != 0.0).then(|| sums.inverse() * heights)?;
    Some(Vec3::new(-slopes.x, -slopes.y, 1.0).normalize())
}

impl Feet {
    /// The feet of a character of a project, if they can stand on uneven ground.
    #[must_use]
    pub fn new(project: &Project) -> Option<Self> {
        let info = project.body.feet.clone()?;
        Some(Self {
            ankles: vec![None; info.legs.len()],
            info,
            skeleton: project.body.skeleton.clone(),
            legs: Vec::new(),
            has_stood: false,
            last: 0.0,
            follows: 0.0,
            error: 0.0,
            stand: Stand::AS_IT_IS,
        })
    }

    /// Moves the legs so that the feet stand on the ground, if the graph of the character wants that. Call it after each
    /// step of the graph.
    ///
    /// `place` is where the character is in the world now. `cast` gets the start and the end of a line in the world, and
    /// says where it first meets the ground.
    pub fn stand(
        &mut self,
        played: &mut Played,
        place: &Placement,
        seconds: f32,
        cast: impl Fn(Vec3, Vec3) -> Option<Ground>,
    ) -> Stand {
        let Some((weight, controls)) = played.controls.feet else {
            self.rest();
            return self.stand;
        };
        let is_on = weight >= self.last && weight != 0.0;
        self.last = weight;
        // Lengths are those of the world meanwhile.
        let scale = place.scale.x;
        let mut place = Placement { scale: Vec3::ONE, ..*place };
        if self.legs.is_empty() {
            self.legs = self.info.stand(scale);
        }
        let gain = |gain: Gain| gain_in(controls.gain(gain), seconds);

        if gain(Gain::Feedback) > 0.0 {
            self.stand.shift = Vec3::Z * self.error;
            place.translation += self.stand.shift;
        }
        if self.legs.len() > 1 && self.legs.iter().any(|leg| leg.ground.is_some()) {
            self.follow_slope(&mut place, gain(Gain::Align));
        }

        let mut pose = MovingPose::new(&self.skeleton, &scaled(&played.pose, scale));
        let ankles: Vec<_> = self.legs.iter().map(|leg| pose.in_model(leg.foot.leg.limb.end)).collect();
        for (index, animated_ankle) in ankles.into_iter().enumerate() {
            // The graph learns only later how many legs there are, and then lets all of them stand.
            if !self.has_stood && controls.begins.get(index) == Some(&false) {
                continue;
            }
            let step = Step {
                animated_ankle,
                model: place,
                is_on,
                keeps_toe_up: self.info.keeps_toe_up,
                max_bend: Some(controls.gain(Gain::Bend)).filter(|bend| *bend > 0.0),
                speed: speed(&controls, seconds),
            };
            let (leg, info) = (&mut self.legs[index], &self.info.legs[index]);
            leg.place(&step, &mut pose, gain(Gain::Align) > 0.0, &cast);
            let rest = self.skeleton.bones()[info.limb.end].rest.rotation;
            turn_ankle(&mut pose, info, gain(Gain::Ankle), rest, &mut self.ankles[index]);
        }
        played.pose = scaled(&pose.into_pose(), if scale == 0.0 { 0.0 } else { scale.recip() });
        self.has_stood = true;
        self.follow_feet(controls.gain(Gain::DownBias), gain(Gain::Feedback), seconds);
        self.stand.is_grounded = self.legs.iter().any(|leg| leg.is_grounded);
        self.stand
    }

    /// Leaves the feet where the animation has them. This is for characters that are too far away, or that do something
    /// for which it would be wrong.
    pub fn rest(&mut self) {
        self.legs.clear();
        (self.last, self.error) = (0.0, 0.0);
        self.stand.is_grounded = false;
    }

    /// Turns the whole body toward the slope of the ground.
    fn follow_slope(&mut self, place: &mut Placement, gain: f32) {
        if gain <= 0.0 {
            return;
        }
        let up = turned(place.rotation, self.info.axes.up).normalize_or_zero();
        let wanted = self.info.slope(&self.legs, place);
        if wanted.abs_diff_eq(up, 1e-3) {
            return;
        }
        let turn = shortest(up, wanted);
        // The original keeps what the last step said if this one turns nothing.
        if axis_and_angle(turn).1 > 0.0 {
            self.stand.turn = part_of(turn, gain);
            place.rotation = self.stand.turn * place.rotation;
        }
    }

    /// Finds out how far the body has to rise or sink so that the feet reach the ground.
    fn follow_feet(&mut self, down_bias: f32, most: f32, seconds: f32) {
        /// So near, it is right.
        const NEAR: f32 = 1e-3;
        const SLOWS: f32 = 0.8;
        /// How much faster it gets in a second, for each unit that it is off, and at least.
        const SPEED_UP: f32 = 0.33;
        const LEAST_SPEED_UP: f32 = 0.75;
        let errors = self.legs.iter().map(|leg| leg.too_low);
        let [low, high] =
            errors.fold([f32::INFINITY, f32::NEG_INFINITY], |[low, high], error| [low.min(error), high.max(error)]);
        let error = (1.0 - down_bias) * high + low * down_bias;
        if error.abs() <= NEAR {
            self.follows *= SLOWS;
            return;
        }
        let side = error.signum();
        let speed_up = (error.abs() * SPEED_UP).max(LEAST_SPEED_UP) * seconds;
        self.follows = ((self.follows * side).max(0.0) + speed_up).min(most) * side;
        self.error = self.follows.abs() * error;
    }
}

/// How fast a foot follows the ground in a step. What depends on how high the foot is does not depend on the time.
fn speed(controls: &FootControls, seconds: f32) -> Speed {
    let gain = |gain: Gain| gain_in(controls.gain(gain), seconds);
    Speed {
        on_off: gain(Gain::OnOff),
        rising: gain(Gain::Rising),
        falling: gain(Gain::Falling),
        planted: controls.gain(Gain::Planted),
        raised: controls.gain(Gain::Raised),
        holding: gain(Gain::Holding),
    }
}

/// A pose of something that is so many times as large.
fn scaled(pose: &Pose, scale: f32) -> Pose {
    let mut bones: Vec<_> =
        pose.bones.iter().map(|bone| Placement { translation: bone.translation * scale, ..*bone }).collect();
    if let Some(root) = bones.first_mut() {
        root.scale *= scale;
    }
    Pose { bones }
}

impl Standing {
    fn place(
        &mut self,
        step: &Step,
        pose: &mut MovingPose,
        keeps_ground: bool,
        cast: impl Fn(Vec3, Vec3) -> Option<Ground>,
    ) {
        let footing = self.foot.place(step, pose, cast);
        (self.normal, self.too_low, self.is_grounded) = (footing.normal, footing.too_low, footing.is_grounded);
        if keeps_ground {
            self.ground = Some(footing.place);
        }
    }
}

/// Lets an ankle turn smoothly from where it was in the last step, and only so far from where it is at `rest`.
fn turn_ankle(pose: &mut MovingPose, leg: &LegInfo, gain: f32, rest: Quat, last: &mut Option<Quat>) {
    /// Along each axis, so little does not count.
    const SAME: f32 = 0.01;
    let now = pose.in_parent(leg.limb.end);
    let mut rotation = now.rotation;
    if let Some(last) = last {
        let between = last.slerp(rotation, gain);
        if !between.xyz().abs_diff_eq(rotation.xyz(), SAME) {
            rotation = between;
        }
    }
    let (axis, angle) = axis_and_angle(rest.conjugate() * rotation);
    if angle > leg.max_ankle && axis != Vec3::ZERO {
        rotation = rest * Quat::from_axis_angle(axis, leg.max_ankle);
    }
    if rotation != now.rotation {
        pose.set_in_parent(leg.limb.end, Placement { rotation, ..now });
    }
    *last = Some(rotation);
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::*;
    use crate::{graph::feet::Controls, skeleton::Bone};

    /// Two legs of 8 whose ankles are 2 above the ground.
    fn feet() -> Feet {
        let bone = |parent, place: [f32; 3]| Bone {
            name: Name::new("bone"),
            parent,
            rest: Placement { translation: place.into(), ..Placement::IDENTITY },
            is_position_locked: false,
        };
        let mut bones = vec![bone(None, [0.0, 0.0, 10.0])];
        let mut legs = Vec::new();
        for side in [-1.0, 1.0] {
            let hip = bones.len();
            bones.push(bone(Some(0), [side, 0.0, 0.0]));
            bones.push(bone(Some(hip), [0.0, 3.0, -4.0]));
            bones.push(bone(Some(hip + 1), [0.0, -3.0, -4.0]));
            legs.push(LegInfo {
                limb: Limb { max_angle: std::f32::consts::PI, ..Limb::new(hip, hip + 1, hip + 2, Vec3::X) },
                toe: Vec3::Y,
                planted_height: 2.5,
                raised_height: 4.0,
                min_height: -10.0,
                max_height: 20.0,
                max_ankle: 1.0,
            });
        }
        Feet {
            ankles: vec![None; legs.len()],
            info: FeetInfo {
                legs: legs.into(),
                feels_up: 5.0,
                feels_down: 5.0,
                keeps_toe_up: false,
                align_ahead: 1.0,
                align_aside: 1.0,
                axes: Axes { up: Vec3::Z, ahead: Vec3::Y, right: Vec3::X },
            },
            skeleton: Skeleton::of(bones),
            legs: Vec::new(),
            has_stood: false,
            last: 0.0,
            follows: 0.0,
            error: 0.0,
            stand: Stand::AS_IT_IS,
        }
    }

    /// Lets the feet stand on ground whose height depends on x.
    fn step(
        feet: &mut Feet,
        gains: &[(Gain, f32)],
        weight: f32,
        height: impl Fn(f32) -> f32,
    ) -> (Vec<Placement>, Stand) {
        let at_once = [Gain::OnOff, Gain::Rising, Gain::Falling, Gain::Planted, Gain::Raised, Gain::Ankle];
        let gains: Vec<_> = at_once.map(|gain| (gain, 1.0)).into_iter().chain(gains.iter().copied()).collect();
        let feet_controls = (weight > 0.0).then_some((weight, FootControls::of(&gains)));
        let controls = Controls { feet: feet_controls, ..Controls::default() };
        let pose = feet.skeleton.rest_pose();
        let mut played = Played { events: Vec::new(), motion: Placement::IDENTITY, pose, controls };
        let stand = feet.stand(&mut played, &Placement::IDENTITY, 1.0 / 30.0, |start, end| {
            let part = (start.z - height(start.x)) / (start.z - end.z);
            (0.0..=1.0).contains(&part).then_some(Ground { part, normal: Vec3::Z })
        });
        (played.pose.in_model(&feet.skeleton).bones, stand)
    }

    #[test]
    fn each_foot_stands_on_its_own_step() {
        let mut feet = feet();
        let stairs = |x: f32| if x > 0.0 { 1.0 } else { 0.5 };
        let (bones, stand) = step(&mut feet, &[], 1.0, stairs);
        assert!(stand.is_grounded);
        assert!(
            (bones[3].translation.z - 2.5).abs() < 1e-3 && (bones[6].translation.z - 3.0).abs() < 1e-3,
            "{bones:?}"
        );
        // The hips stay, and the feet stay below them.
        assert_eq!(bones[1].translation, Vec3::new(-1.0, 0.0, 10.0));
        assert!(bones[3].translation.truncate().abs_diff_eq(glam::Vec2::new(-1.0, 0.0), 1e-3));
    }

    #[test]
    fn nobody_stands_on_what_is_far_below_or_without_controls() {
        for (weight, height) in [(1.0, -50.0), (0.0, 1.0)] {
            let (bones, stand) = step(&mut feet(), &[], weight, |_| height);
            assert!(!stand.is_grounded);
            assert!((bones[3].translation.z - 2.0).abs() < 1e-5, "{bones:?}");
        }
    }

    #[test]
    fn a_body_rises_with_the_ground() {
        let mut feet = feet();
        let gains = [(Gain::Feedback, 0.5)];
        let mut heights: Vec<f32> = (0..3).map(|_| step(&mut feet, &gains, 1.0, |_| 1.0).1.shift.z).collect();
        // What the feet miss counts only in the next step.
        assert_eq!(heights[0], 0.0);
        heights.remove(0);
        assert!(heights.iter().all(|height| *height > 0.0 && *height < 1.0) && heights.is_sorted(), "{heights:?}");
        // After a rest, the last shift stays, and nobody stands.
        let shift = step(&mut feet, &gains, 0.0, |_| 1.0).1;
        assert_eq!((shift.shift.z, shift.is_grounded), (heights[1], false));
    }

    #[test]
    fn a_body_can_follow_a_slope_in_one_direction_only() {
        let mut info = feet().info;
        let normal = Vec3::new(-0.3, -0.2, 1.0).normalize();
        let mut leans = |ahead: f32, aside: f32| {
            (info.align_ahead, info.align_aside) = (ahead, aside);
            let mut legs = info.stand(1.0);
            legs.iter_mut().for_each(|leg| leg.normal = normal);
            info.slope(&legs, &Placement::IDENTITY)
        };
        assert!(leans(1.0, 1.0).abs_diff_eq(normal, 1e-6));
        let (ahead, aside) = (leans(1.0, 0.0), leans(0.0, 1.0));
        assert!(ahead.x.abs() < 1e-6 && ahead.y < -0.1, "{ahead}");
        assert!(aside.y.abs() < 1e-6 && aside.x < -0.1, "{aside}");
        assert!(leans(0.0, 0.0).abs_diff_eq(Vec3::Z, 1e-6));
    }

    /// As in the original, [`Stand::turn`] then says what it did before, though nothing turns.
    #[test]
    fn a_body_keeps_its_last_turn_on_ground_that_is_nearly_even() {
        let mut feet = feet();
        feet.legs = feet.info.stand(1.0);
        let mut turn = |normal: Vec3| {
            feet.legs.iter_mut().for_each(|leg| leg.normal = normal.normalize());
            let mut place = Placement::IDENTITY;
            feet.follow_slope(&mut place, 1.0);
            (feet.stand.turn, place.rotation)
        };
        let (steep, place) = turn(Vec3::new(0.0, -0.5, 1.0));
        assert!(steep.abs_diff_eq(Quat::from_rotation_x(0.5_f32.atan()), 1e-5) && steep == place, "{steep}");
        // By 0.003, which is more than the 0.001 that counts as even, and less than the least turn.
        assert_eq!(turn(Vec3::new(0.0, -0.003, 1.0)), (steep, Quat::IDENTITY));
        assert_eq!(turn(Vec3::Z), (steep, Quat::IDENTITY));
    }

    #[test]
    fn four_feet_give_the_slope_of_a_plane() {
        let corners = [[1.0, 1.0], [-1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]];
        let ground = corners.map(|[x, y]| Vec3::new(x, y, 0.5 * y + 3.0));
        assert!(normal_of(&ground).unwrap().abs_diff_eq(Vec3::new(0.0, -0.5, 1.0).normalize(), 1e-6));
        assert_eq!(normal_of(&[Vec3::ZERO, Vec3::X, Vec3::X * 2.0]), None);
    }
}
