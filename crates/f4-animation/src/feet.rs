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
                max_bend: step.max_bend,
                ..Limb::new(leg.limb.upper, leg.limb.lower, leg.limb.end, leg.limb.hinge)
            };
            let limb = Limb { min_angle: leg.limb.min_angle, max_angle: leg.limb.max_angle, ..limb };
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
        let mut level = below.place - leg.up * leg.up.dot(below.place);
        if let Some(held) = self.held.filter(|_| leg.holds_still) {
            let to_held = held - level;
            let to_held = to_held - leg.up * leg.up.dot(to_held);
            self.release *= 1.0 - step.speed.holding;
            if self.is_held {
                level += to_held * (1.0 - self.release);
                ground = leg.up.dot(held);
            } else {
                level += to_held * self.release;
            }
        }

        let above_ground = height - leg.ground;
        let mut target = step.model.inverse().point(level + leg.up * ground) + up * above_ground;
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
        let lift = (height - leg.planted_height) / (leg.raised_height - leg.planted_height);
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
