//! Feet that stand on the ground, also if it is uneven or if the animation was made for flat ground.

use glam::Vec3;

use crate::{
    pose::{Placement, turned},
    reach::{Children, Goal, Limb, MovingPose, Strength, turn},
};

/// A leg, and what the original knows about its foot. All but [`Self::up`] is in the space of the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    /// The bones from hip to ankle. Its grip and twist bones are not used.
    pub limb: Limb,
    /// The tip of the foot in the space of the ankle. It feels for the ground too, unless it is at the ankle.
    pub toe: Vec3,
    /// The direction that is up in the world, with a length of 1.
    pub up: Vec3,
    /// The direction that is up in the model, with a length of 1.
    pub model_up: Vec3,
    /// How high the ground is that the animations were made for.
    pub ground: f32,
    /// The height of the ankle when the foot stands on the ground.
    pub planted_height: f32,
    /// The height of the ankle when the foot is raised.
    pub raised_height: f32,
    /// The lowest place for the ankle. If the ground is deeper, the foot does not reach for it.
    pub min_height: f32,
    /// The highest place for the ankle.
    pub max_height: f32,
    /// How far above the ankle ground is looked for.
    pub feels_up: f32,
    /// How far below the ankle ground is looked for.
    pub feels_down: f32,
    /// Whether the foot stays where it is while it stands, so that it does not slide.
    pub holds_still: bool,
}

/// What a foot does in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// Where the animation has the ankle, in the space of the model.
    pub animated_ankle: Placement,
    /// Where the model is in the world.
    pub model: Placement,
    /// Whether the foot is to stand on the ground. If not, it goes back to the animation little by little.
    pub is_on: bool,
    /// Whether the animated ankle is raised if the animation has the tip of the foot below the ground.
    pub keeps_toe_up: bool,
    /// By how much the angle of the knee may change at once, if that is limited.
    pub max_bend: Option<f32>,
    /// How fast the foot follows.
    pub speed: Speed,
}

/// Which part of the way a foot goes in one frame. 1 is all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed {
    /// From the animation to the ground and back.
    pub on_off: f32,
    /// To ground that is higher than before.
    pub rising: f32,
    /// To ground that is lower than before.
    pub falling: f32,
    /// To other ground while the foot stands. Counts together with the two before.
    pub planted: f32,
    /// To other ground while the foot is raised. Counts together with rising and falling.
    pub raised: f32,
    /// To where the foot holds still, and away from there.
    pub holding: f32,
}

impl Default for Speed {
    /// What the original begins with.
    fn default() -> Self {
        Self { on_off: 0.2, rising: 1.0, falling: 1.0, planted: 1.0, raised: 1.0, holding: 1.0 }
    }
}

/// Where a line down to the ground meets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// Which part of the line is above the ground.
    pub part: f32,
    /// The direction away from the ground, with a length of 1.
    pub normal: Vec3,
}

/// How a foot stands, in the space of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    /// The direction away from the ground.
    pub normal: Vec3,
    /// How much higher than now the ankle belongs, as the ground is. 0 if the foot does not reach for it.
    pub too_low: f32,
    /// Where the ankle is on the ground. If there is none, where it is now.
    pub place: Vec3,
    /// Whether the foot has ground that it can stand on.
    pub is_grounded: bool,
}

/// A foot of an actor, with what it remembers from one frame to the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Foot {
    /// The leg that it belongs to.
    pub leg: Leg,
    /// How much the ground counts: 0 if the foot is where the animation has it.
    weight: f32,
    /// How high the ground was, along [`Leg::up`].
    ground: f32,
    normal: Vec3,
    /// How much higher than in the animation the ankle was.
    raised: f32,
    /// Where the foot holds still, or did so the last time.
    held: Option<Vec3>,
    is_held: bool,
    /// How much is left of the way to where it holds still, or from there.
    release: f32,
}

/// Where an ankle is to go.
#[derive(Clone, Copy, Debug)]
struct Target {
    /// Its place in the model.
    ankle: Vec3,
    /// How high the ground is for it, along [`Leg::up`].
    ground: f32,
    footing: Footing,
}

/// Ground below a foot.
#[derive(Clone, Copy, Debug)]
struct Floor {
    /// The point of the ground that is straight above or below the foot.
    place: Vec3,
    normal: Vec3,
}

impl Foot {
    /// A foot that is where the animation has it.
    pub fn new(leg: Leg) -> Self {
        Self { leg, weight: 0.0, ground: 0.0, normal: leg.up, raised: 0.0, held: None, is_held: false, release: 0.0 }
    }

    /// Moves the leg so that the foot comes to stand on the ground, and turns the foot as the ground slopes.
    ///
    /// `cast` gets the start and the end of a line in the world, and says where it first meets the ground.
    ///
    /// # Panics
    ///
    /// If the skeleton does not have one of the bones, see [`MovingPose::has`].
    pub fn place(
        &mut self,
        step: &Step,
        pose: &mut MovingPose,
        cast: impl Fn(Vec3, Vec3) -> Option<Ground>,
    ) -> Footing {
        /// The weight below which a foot is simply where the animation has it.
        const NOTHING: f32 = 0.01;

        let leg = self.leg;
        let ankle = pose.in_model(leg.limb.end);
        let to_model = step.model.inverse();
        let up = turned(to_model.rotation, leg.up);

        let mut height = step.animated_ankle.translation.dot(leg.model_up);
        if step.keeps_toe_up {
            height += (leg.ground - ankle.point(leg.toe).dot(up)).max(0.0);
        }

        let in_air = self.in_air(&ankle, step.model.point(ankle.translation), up, height);
        let target = if step.is_on { self.on_ground(step, &ankle, in_air, up, height, &cast) } else { in_air };
        let mut footing = target.footing;
        self.is_held &= footing.is_grounded;

        let wanted = if footing.is_grounded { 1.0 } else { 0.0 };
        self.weight += (wanted - self.weight) * step.speed.on_off;
        if self.weight < NOTHING {
            self.weight = 0.0;
        }
        if self.weight > 0.0 {
            let limb = Limb {
                upper_twist: None,
                lower_twist: None,
                max_bend: step.max_bend,
                grip: Placement::IDENTITY,
                ..leg.limb
            };
            limb.reach(&Goal { place: Some(target.ankle), rotation: None }, Strength::of(self.weight), pose);

            let slope = turn::shortest(leg.model_up, turned(to_model.rotation, footing.normal).normalize_or_zero());
            let animated = step.animated_ankle.rotation;
            let rotation = (animated * (1.0 - self.weight) + slope * animated * self.weight).normalize();
            let ankle = Placement { rotation, ..pose.in_model(leg.limb.end) };
            pose.set_in_model(leg.limb.end, ankle, Children::Follow);
        } else {
            footing.too_low = 0.0;
        }

        self.normal = footing.normal;
        self.ground = target.ground;
        footing
    }

    /// Where the ankle goes if there is no ground for it: as far above the animation as it was before.
    ///
    /// `place` is that of the ankle in the world, `up` what is up in the world in the space of the model, and `height`
    /// that of the ankle in the animation.
    fn in_air(&self, ankle: &Placement, place: Vec3, up: Vec3, height: f32) -> Target {
        Target {
            ankle: ankle.translation + up * self.raised,
            ground: self.leg.up.dot(place) + self.raised - height,
            footing: Footing { normal: self.normal, too_low: 0.0, place, is_grounded: false },
        }
    }

    /// Where the ankle goes if there is ground that it can reach. Otherwise nearly the same as in the air.
    fn on_ground(
        &mut self,
        step: &Step,
        ankle: &Placement,
        in_air: Target,
        up: Vec3,
        height: f32,
        cast: impl Fn(Vec3, Vec3) -> Option<Ground>,
    ) -> Target {
        let leg = self.leg;
        let here = in_air.footing.place;
        let toe = step.model.point(ankle.point(leg.toe));
        let Some(below) = leg.feel(here, toe, &cast) else {
            return Target { ground: self.smoothed(in_air.ground, height, &step.speed), ..in_air };
        };
        let floor = if leg.holds_still { self.hold(here, below, height, &cast) } else { below };

        let mut ground = self.smoothed(leg.up.dot(below.place), height, &step.speed);
        let mut beside = below.place;
        if let Some(held) = self.held.filter(|_| leg.holds_still) {
            self.release *= 1.0 - step.speed.holding;
            let part = if self.is_held { 1.0 - self.release } else { self.release };
            beside += (held - beside) * part;
            if self.is_held {
                ground = leg.up.dot(held);
            }
        }
        let place = beside + leg.up * (ground - leg.up.dot(beside));

        let above_ground = height - leg.ground;
        let mut target = step.model.inverse().point(place) + up * above_ground;
        let target_height = target.dot(leg.model_up);
        if target_height > leg.max_height {
            target += leg.model_up * (leg.max_height - target_height);
        }
        let target = if target_height < leg.min_height {
            Target { footing: Footing { place: floor.place, ..in_air.footing }, ..in_air }
        } else {
            let too_low = leg.up.dot(floor.place) + above_ground - leg.up.dot(here);
            Target {
                ankle: target,
                ground,
                footing: Footing { normal: floor.normal, too_low, place: floor.place, is_grounded: true },
            }
        };
        self.raised = (target.ankle - ankle.translation).dot(leg.model_up);
        target
    }

    /// Decides whether the foot holds still, and gives the ground that it stands on. That is the ground at `below` if it
    /// has just begun or is raised.
    fn hold(&mut self, here: Vec3, below: Floor, height: f32, cast: impl Fn(Vec3, Vec3) -> Option<Ground>) -> Floor {
        let held = *self.held.get_or_insert(here);
        let was_held = self.is_held;
        self.is_held = height < self.leg.planted_height;
        if was_held != self.is_held {
            self.release = 1.0;
        }
        match (was_held, self.is_held) {
            (true, true) => {
                let floor = self.leg.feel(held, held, cast).unwrap_or(below);
                self.held = Some(floor.place);
                floor
            }
            (false, true) => {
                self.held = Some(here);
                below
            }
            (_, false) => below,
        }
    }

    /// How high the ground is for the foot if it was elsewhere before. `height` is that of the ankle in the animation.
    fn smoothed(&self, ground: f32, height: f32, speed: &Speed) -> f32 {
        if self.weight == 0.0 {
            return ground;
        }
        let leg = &self.leg;
        let way = leg.raised_height - leg.planted_height;
        // The original divides by 0 if a leg stands and is raised at the same height.
        let lift = if way == 0.0 { 1.0 } else { (height - leg.planted_height) / way };
        let by_height = speed.raised + (1.0 - lift).clamp(0.0, 1.0) * (speed.planted - speed.raised);
        let by_slope = if ground < self.ground { speed.falling } else { speed.rising };
        self.ground + by_height * by_slope * (ground - self.ground)
    }
}

impl Leg {
    /// Feels for the ground below the ankle and below the toe, and says where a foot at `ankle` stands.
    fn feel(&self, ankle: Vec3, toe: Vec3, cast: impl Fn(Vec3, Vec3) -> Option<Ground>) -> Option<Floor> {
        /// Below this distance along every axis, ankle and toe are the same.
        const SAME_PLACE: f32 = 0.001;
        /// By how much one slope has to be flatter to be chosen for that, as a cosine.
        const FLATTER: f32 = 0.01;

        let touch = |foot: Vec3| {
            let [start, end] = [self.feels_up, -self.feels_down].map(|distance| foot + self.up * distance);
            let ground = cast(start, end)?;
            let is_flat = ground.normal.dot(self.up) > steepest();
            is_flat.then(|| Floor { place: start + (end - start) * ground.part, normal: ground.normal })
        };
        let at_ankle = touch(ankle);
        let at_toe = if ankle.abs_diff_eq(toe, SAME_PLACE) { None } else { touch(toe) };

        let (heel, toe) = match (at_ankle, at_toe) {
            (None, None) => return None,
            (Some(heel), None) => return Some(heel),
            (None, Some(toe)) => return Some(self.extended(toe, ankle)),
            (Some(heel), Some(toe)) => (heel, toe),
        };
        let along = toe.place - heel.place;
        let is_toe_above = along.dot(heel.normal) >= 0.0;
        let is_heel_above = along.dot(toe.normal) <= 0.0;
        let [heel_slope, toe_slope] = [heel, toe].map(|floor| floor.normal.dot(self.up));
        let uses_heel = match (is_toe_above, is_heel_above) {
            // The foot is a bridge over a dip.
            (true, true) => {
                let normal = along.cross(heel.normal).cross(along).normalize_or_zero();
                return Some(Floor { normal, ..heel });
            }
            (true, false) => false,
            (false, true) => true,
            // Over an edge, the flatter side counts, and if they are alike the one that is lower.
            (false, false) if heel_slope - toe_slope >= FLATTER => true,
            (false, false) if heel_slope - toe_slope <= -FLATTER => false,
            (false, false) => heel.place.dot(self.up) <= toe.place.dot(self.up),
        };
        Some(if uses_heel { heel } else { self.extended(toe, ankle) })
    }

    /// The floor that is at another place, as if it went on evenly to the ankle.
    fn extended(&self, floor: Floor, ankle: Vec3) -> Floor {
        let distance = floor.normal.dot(floor.place - ankle) / floor.normal.dot(self.up);
        Floor { place: ankle + self.up * distance, ..floor }
    }
}

/// The cosine of the steepest slope that a foot can stand on: about 58 degrees. It was to be 45 degrees, but the original
/// takes the cosine as if that were radians.
fn steepest() -> f32 {
    45.0_f32.cos()
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use glam::{Quat, Vec3};

    use super::{Foot, Footing, Ground, Leg, Speed, Step};
    use crate::{
        pose::Placement,
        reach::{Limb, MovingPose},
        skeleton::{Bone, Skeleton},
    };

    /// A hip 10 above the ground of the animation, a knee that is a little in front, and an ankle 2 above the ground.
    fn skeleton() -> Skeleton {
        let bone = |parent, place: [f32; 3]| Bone {
            name: Name::new("bone"),
            parent,
            rest: Placement { translation: place.into(), ..Placement::IDENTITY },
            is_position_locked: false,
        };
        Skeleton::of(vec![
            bone(None, [0.0, 0.0, 10.0]),
            bone(Some(0), [0.0, 3.0, -4.0]),
            bone(Some(1), [0.0, -3.0, -4.0]),
        ])
    }

    fn leg() -> Leg {
        Leg {
            limb: Limb::new(0, 1, 2, Vec3::X),
            toe: Vec3::new(0.0, 2.0, 0.0),
            up: Vec3::Z,
            model_up: Vec3::Z,
            ground: 0.0,
            planted_height: 2.5,
            raised_height: 4.0,
            min_height: 0.5,
            max_height: 6.0,
            feels_up: 5.0,
            feels_down: 5.0,
            holds_still: false,
        }
    }

    fn step() -> Step {
        Step {
            animated_ankle: Placement { translation: Vec3::new(0.0, 0.0, 2.0), ..Placement::IDENTITY },
            model: Placement::IDENTITY,
            is_on: true,
            keeps_toe_up: false,
            max_bend: None,
            speed: Speed { on_off: 1.0, ..Speed::default() },
        }
    }

    /// The ground with this height and slope along y.
    fn slope(height: f32, slope: f32) -> impl Fn(Vec3, Vec3) -> Option<Ground> {
        move |start, end| {
            let part = (start.z - height - slope * start.y) / (start.z - end.z);
            let normal = Vec3::new(0.0, -slope, 1.0).normalize();
            (0.0..=1.0).contains(&part).then_some(Ground { part, normal })
        }
    }

    /// Moves the leg, and gives where the ankle is in the model.
    fn stand(foot: &mut Foot, step: &Step, cast: impl Fn(Vec3, Vec3) -> Option<Ground>) -> (Placement, Footing) {
        let skeleton = skeleton();
        let mut pose = MovingPose::new(&skeleton, &skeleton.rest_pose());
        let footing = foot.place(step, &mut pose, cast);
        (pose.in_model(2), footing)
    }

    #[test]
    fn a_foot_follows_the_ground() {
        for height in [-1.0, 0.0, 1.5] {
            let (ankle, footing) = stand(&mut Foot::new(leg()), &step(), slope(height, 0.0));
            assert!(ankle.translation.abs_diff_eq(Vec3::Z * (2.0 + height), 1e-3), "{height}: {ankle:?}");
            assert!(footing.is_grounded && (footing.too_low - height).abs() < 1e-5, "{footing:?}");
            assert!(footing.place.abs_diff_eq(Vec3::Z * height, 1e-5), "{footing:?}");
        }
    }

    #[test]
    fn a_foot_turns_with_the_slope() {
        let (ankle, footing) = stand(&mut Foot::new(leg()), &step(), slope(0.0, 0.5));
        assert!((ankle.rotation * Vec3::Z).abs_diff_eq(footing.normal, 1e-5), "{ankle:?} {footing:?}");
        // This is steeper than about 58 degrees.
        let (ankle, footing) = stand(&mut Foot::new(leg()), &step(), slope(0.0, 1.7));
        assert!(!footing.is_grounded && ankle.translation.abs_diff_eq(Vec3::Z * 2.0, 1e-5), "{ankle:?} {footing:?}");
    }

    #[test]
    fn a_foot_does_not_reach_too_deep_or_too_high() {
        let (ankle, footing) = stand(&mut Foot::new(leg()), &step(), slope(-2.0, 0.0));
        assert!(!footing.is_grounded && footing.too_low == 0.0, "{footing:?}");
        assert!(ankle.translation.abs_diff_eq(Vec3::Z * 2.0, 1e-5), "{ankle:?}");
        let (ankle, footing) = stand(&mut Foot::new(leg()), &step(), slope(4.5, 0.0));
        assert!(footing.is_grounded && (ankle.translation.z - 6.0).abs() < 1e-3, "{ankle:?}");
    }

    #[test]
    fn a_foot_goes_to_the_ground_and_back_little_by_little() {
        let mut foot = Foot::new(leg());
        let mut step = Step { speed: Speed { on_off: 0.5, ..Speed::default() }, ..step() };
        let mut heights = vec![];
        for frame in 0..9 {
            step.is_on = frame < 2;
            heights.push(stand(&mut foot, &step, slope(1.0, 0.0)).0.translation.z);
        }
        assert!(heights[0] > 2.1 && heights[0] < heights[1] && heights[1] < 3.0, "{heights:?}");
        assert!(heights[1..].is_sorted_by(|one, next| one >= next) && heights[8] == 2.0, "{heights:?}");
    }

    #[test]
    fn a_standing_foot_stays_where_it_is() {
        let at = |x: f32| Step { model: Placement { translation: Vec3::X * x, ..Placement::IDENTITY }, ..step() };
        let mut foot = Foot::new(Leg { holds_still: true, ..leg() });
        for (x, in_world) in [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0)] {
            let (ankle, _) = stand(&mut foot, &at(x), slope(0.0, 0.0));
            assert!((ankle.translation.x + x - in_world).abs() < 1e-3, "{x}: {ankle:?}");
        }
        // Raised, it goes with the actor again.
        let raised = Placement { translation: Vec3::Z * 4.0, ..Placement::IDENTITY };
        let (ankle, _) = stand(&mut foot, &Step { animated_ankle: raised, ..at(1.5) }, slope(0.0, 0.0));
        assert!(ankle.translation.abs_diff_eq(Vec3::Z * 4.0, 1e-3), "{ankle:?}");
    }

    /// Ground that is another one below the toe than below the ankle.
    fn two(ankle: Option<Ground>, toe: Option<Ground>) -> Option<super::Floor> {
        leg().feel(Vec3::ZERO, Vec3::Y, |start, _| if start.y > 0.5 { toe } else { ankle })
    }

    fn ground(part: f32, slope: f32) -> Option<Ground> {
        Some(Ground { part, normal: Vec3::new(0.0, -slope, 1.0).normalize() })
    }

    #[test]
    fn two_places_make_one_floor() {
        // Half of a line is at 0. A tenth is 1 long.
        let height = |floor: Option<super::Floor>| floor.unwrap().place.z;
        assert!(two(None, None).is_none());
        assert_eq!(height(two(ground(0.5, 0.0), None)), 0.0);
        // The slope below the toe goes on to the ankle, which is 1 behind.
        assert!((height(two(None, ground(0.5, 1.0))) + 1.0).abs() < 1e-5);

        // Over a dip, from 0 to 1.
        let bridge = two(ground(0.5, 0.0), ground(0.4, 1.5)).unwrap();
        assert!(bridge.place.z == 0.0 && bridge.normal.abs_diff_eq(Vec3::new(0.0, -1.0, 1.0).normalize(), 1e-5));
        // Over an edge: the ground falls behind it or in front of it, and the flat side counts.
        assert_eq!(height(two(ground(0.5, 0.0), ground(0.6, -1.5))), 0.0);
        assert!((height(two(ground(0.6, 1.5), ground(0.5, 0.0)))).abs() < 1e-5);
        // Alike on both sides: the lower one, here each of them once.
        assert!((height(two(ground(0.51, 0.5), ground(0.5, -0.5))) + 0.1).abs() < 1e-5);
        assert!((height(two(ground(0.5, 0.5), ground(0.51, -0.5))) - 0.4).abs() < 1e-5);
    }

    #[test]
    fn smoothing_depends_on_the_way_and_on_the_foot() {
        let speed = Speed { rising: 0.5, falling: 0.25, planted: 1.0, raised: 0.0, ..Speed::default() };
        let foot = Foot { weight: 1.0, ..Foot::new(leg()) };
        assert_eq!(foot.smoothed(8.0, 2.5, &speed), 4.0);
        assert_eq!(foot.smoothed(-8.0, 2.5, &speed), -2.0);
        assert_eq!(foot.smoothed(8.0, 3.25, &speed), 2.0);
        assert_eq!(foot.smoothed(8.0, 4.0, &speed), 0.0);
        assert_eq!(Foot::new(leg()).smoothed(8.0, 4.0, &speed), 8.0);
        let flat = Foot { weight: 1.0, ..Foot::new(Leg { raised_height: 2.5, ..leg() }) };
        assert_eq!(flat.smoothed(8.0, 2.5, &speed), 0.0);
    }

    #[test]
    fn a_toe_below_the_ground_raises_the_ankle() {
        let skeleton = skeleton();
        let mut pose = skeleton.rest_pose();
        // The toe points straight down, 2 below the ankle and so 1 below the ground.
        pose.bones[2].rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let leg = Leg { ground: 1.0, ..leg() };
        let height = |keeps_toe_up| {
            let mut pose = MovingPose::new(&skeleton, &pose);
            Foot::new(leg).place(&Step { keeps_toe_up, ..step() }, &mut pose, slope(0.0, 0.0));
            pose.in_model(2).translation.z
        };
        assert!((height(true) - height(false) - 1.0).abs() < 1e-3, "{} {}", height(true), height(false));
    }
}
