//! How a group of bodies moves that are held together for good.

use glam::{DMat3, DVec3, Quat, Vec3};

use super::{
    packed::{cut, rounded, rounded_vector},
    properties::Properties,
    sleep::Seen,
    weight::Weight,
};
use crate::{BodyKey, body::Velocity};

/// How one or more bodies move that are held together for good. Lengths are in meters.
///
/// A body that never moves has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    /// The center of mass in the world.
    pub center: Vec3,
    /// How the axes are turned in the world that the [inertia](Self::inverse_inertia) is for.
    pub axes: Quat,
    /// One divided by the inertia around each of the axes. It is 0 if only the game moves it.
    pub inverse_inertia: Vec3,
    /// One divided by the mass.
    pub inverse_mass: f32,
    /// How often its bodies' own weight its weight is.
    pub heaviness: f32,
    /// How far the center moves in a second.
    pub velocity: Vec3,
    /// How it turns, around its own [axes](Self::axes).
    pub spin: Vec3,
    /// What the velocity was in the last step, after the solver.
    pub last_velocity: Vec3,
    /// What the spin was in the last step, after the solver.
    pub last_spin: Vec3,
    /// A velocity that something may give it soon. Boxes around its bodies have room for that.
    pub expected_velocity: Vec3,
    /// Which part of the last step it has gone.
    pub gone: f32,
    /// How far it may be pushed in a step.
    pub longest_push: f32,
    /// How far it may turn in a step, in radians.
    pub largest_turn: f32,
    /// What it does by itself.
    pub properties: Properties,
    /// Its bodies, in the order in which results are written back to them.
    pub bodies: Vec<BodyKey>,
    /// Which cell of the [solver](super::cells::Cells) it belongs to.
    pub cell: u8,
    /// Its place among those that are awake in its cell.
    pub place: Option<usize>,
    /// When it was last seen to move.
    pub rest: Rest,
}

/// What is known about whether a [`Motion`] may come to rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    /// Counts steps. Motions do not all begin with 0, so that not all are looked at in the same step.
    pub steps: u8,
    /// How often it was seen to stand still. Without a number, it never comes to rest.
    pub sights: Option<u8>,
    /// Where it was the last time, and how it moved since.
    pub seen: Seen,
}

impl Rest {
    /// Counts from the beginning again, as something has happened to it.
    pub fn disturb(&mut self) {
        self.sights = self.sights.map(|_| 0);
    }
}

impl Motion {
    /// Stands for no limit to a [push](Self::longest_push) or [turn](Self::largest_turn).
    pub(super) const NO_LIMIT: f32 = 1.844_672_6e19;

    /// A motion without bodies that stands still, where a weight is in the world.
    pub fn new(weight: &Weight, properties: Properties) -> Self {
        Self {
            center: weight.center,
            axes: weight.axes,
            inverse_inertia: rounded_vector(weight.inertia.recip()),
            inverse_mass: rounded(weight.kilograms.recip()),
            heaviness: 1.0,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            last_velocity: Vec3::ZERO,
            last_spin: Vec3::ZERO,
            expected_velocity: Vec3::ZERO,
            gone: 0.0,
            longest_push: Self::NO_LIMIT,
            largest_turn: Self::NO_LIMIT,
            properties,
            bodies: Vec::new(),
            cell: 0,
            place: None,
            rest: Rest { steps: 0, sights: Some(0), seen: Seen::default() },
        }
    }

    /// Whether only the game moves it, and nothing that it touches.
    pub fn is_keyframed(&self) -> bool {
        self.inverse_mass == 0.0 && self.inverse_inertia == Vec3::ZERO
    }

    /// Takes its weight away, so that only the game moves it.
    pub fn hold(&mut self) {
        self.inverse_inertia = Vec3::ZERO;
        self.inverse_mass = 0.0;
        self.properties = Properties::KEYFRAMED;
    }

    /// Gives it another weight, which is somewhere in the world. It goes on moving as before.
    pub fn set_weight(&mut self, weight: &Weight) {
        let [spin, last_spin] = [self.spin, self.last_spin].map(|spin| self.axes * spin);
        self.center = weight.center;
        self.axes = weight.axes;
        self.inverse_inertia = rounded_vector(weight.inertia.recip());
        self.inverse_mass = rounded(weight.kilograms.recip());
        self.spin = self.to_axes(spin);
        // The original takes the velocity of now for that of the last step, too.
        self.last_velocity = self.velocity;
        self.last_spin = self.to_axes(last_spin);
    }

    /// Makes it heavier or lighter. How hard it is to turn changes with it.
    pub fn set_mass(&mut self, kilograms: f32) {
        let factor = self.inverse_mass.recip() / kilograms;
        self.inverse_inertia = rounded_vector(self.inverse_inertia * factor);
        self.inverse_mass = rounded(kilograms.recip());
    }

    /// Turns a direction of the world into one along its axes.
    fn to_axes(&self, direction: Vec3) -> Vec3 {
        self.axes.conjugate() * direction
    }

    /// How it moves, in the world.
    pub fn speed(&self) -> Velocity {
        Velocity { linear: self.velocity, angular: self.axes * self.spin }
    }

    /// Lets it move in another way.
    pub fn set_speed(&mut self, speed: Velocity) {
        self.velocity = speed.linear;
        self.spin = self.to_axes(speed.angular);
    }

    /// How fast a point of it moves.
    pub fn velocity_at(&self, point: Vec3) -> Vec3 {
        (self.axes * self.spin).cross(point - self.center) + self.velocity
    }

    /// Hits it in the center.
    pub fn push(&mut self, impulse: Vec3) {
        self.velocity += impulse * self.inverse_mass;
    }

    /// Hits it so that it only turns.
    pub fn turn(&mut self, impulse: Vec3) {
        self.spin += self.to_axes(impulse) * self.inverse_inertia;
    }

    /// Hits it somewhere.
    pub fn push_at(&mut self, impulse: Vec3, point: Vec3) {
        self.push(impulse);
        self.turn((point - self.center).cross(impulse));
    }

    /// Hits it so that a point of it moves with a velocity afterwards. No hit does that to what only the game moves.
    pub fn set_velocity_at(&mut self, velocity: Vec3, point: Vec3) {
        if self.is_keyframed() {
            return;
        }
        let arm = (point - self.center).as_dvec3();
        let turning = (self.axes.as_dquat() * self.spin.as_dvec3()).cross(arm);
        let impulse = self.impulse_for(velocity.as_dvec3() - turning - self.velocity.as_dvec3(), point);
        self.velocity += (impulse * f64::from(self.inverse_mass)).as_vec3();
        let turned = self.axes.as_dquat().conjugate() * arm.cross(impulse);
        self.spin += (turned * self.inverse_inertia.as_dvec3()).as_vec3();
    }

    /// How hard it has to be hit at a point to change the velocity of that point. There is no answer for what only the game
    /// moves.
    pub(super) fn impulse_for(&self, change: DVec3, point: Vec3) -> DVec3 {
        // Thin things turn so easily around their length that 32 bits are too few for what comes in between.
        let axes = DMat3::from_quat(self.axes.as_dquat());
        let arm = (point - self.center).as_dvec3();
        let cross = DMat3::from_cols(DVec3::X.cross(arm), DVec3::Y.cross(arm), DVec3::Z.cross(arm));
        let inverse_tensor = axes * DMat3::from_diagonal(self.inverse_inertia.as_dvec3()) * axes.transpose();
        // How much an impulse of 1 changes the velocity of the point, for each direction.
        let response =
            DMat3::from_diagonal(DVec3::splat(self.inverse_mass.into())) + cross * inverse_tensor * cross.transpose();
        response.inverse() * change
    }

    /// Where the center and the axes are after some seconds, or were before, at a speed.
    pub fn after(&self, seconds: f32, velocity: Vec3, spin: Vec3) -> (Vec3, Quat) {
        let turn = Quat::from_vec4((spin * (seconds * 0.5)).extend(1.0));
        (self.center + velocity * seconds, (self.axes * turn).normalize())
    }

    /// Goes on for some seconds as if nothing was in its way, and nothing pulled at it.
    pub fn go(&mut self, seconds: f32) {
        (self.center, self.axes) = self.after(seconds, self.velocity, self.spin);
        (self.last_velocity, self.last_spin) = (self.velocity, self.spin);
        self.gone = 1.0;
    }

    /// Takes back all of the last step but a part, as if it had met something on its way.
    ///
    /// The step took `seconds`.
    pub fn take_back(&mut self, part: f32, seconds: f32) {
        self.gone = cut(self.gone * part);
        let back = seconds * part - seconds;
        (self.center, self.axes) = self.after(back, self.last_velocity, self.last_spin);
        self.last_velocity *= part;
        self.last_spin *= part;
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    /// A stick of 2 kg along x, which is turned to lie along y and begins at the origin.
    fn stick() -> Motion {
        let axes = Quat::from_rotation_z(FRAC_PI_2);
        let weight = Weight { kilograms: 2.0, center: Vec3::Y, inertia: Vec3::new(0.5, 2.0, 4.0), axes };
        Motion::new(&weight, Properties::MOVING)
    }

    #[test]
    fn a_hit_moves_the_lighter_side_more() {
        let mut motion = stick();
        motion.push_at(Vec3::X * 4.0, Vec3::Y * 3.0);
        // 4 / 2 kg, and a torque of 2 m * 4 around -z.
        let speed = motion.speed();
        assert!(speed.linear.abs_diff_eq(Vec3::X * 2.0, 1e-6) && speed.angular.abs_diff_eq(Vec3::Z * -2.0, 1e-6));
        assert!(motion.velocity_at(Vec3::Y * 3.0).abs_diff_eq(Vec3::X * 6.0, 1e-5));
        // Around x in the world, the second axis of the stick counts.
        let mut motion = stick();
        motion.turn(Vec3::X * 3.0);
        assert!(motion.speed().angular.abs_diff_eq(Vec3::X * 1.5, 1e-6), "{motion:?}");
    }

    #[test]
    fn a_point_gets_the_velocity_that_it_should_have() {
        let mut motion = stick();
        motion.set_speed(Velocity { linear: Vec3::new(1.0, 2.0, 3.0), angular: Vec3::new(-1.0, 0.5, 2.0) });
        let (point, velocity) = (Vec3::new(0.3, 2.0, -0.4), Vec3::new(5.0, -1.0, 0.0));
        motion.set_velocity_at(velocity, point);
        assert!(motion.velocity_at(point).abs_diff_eq(velocity, 1e-5), "{motion:?}");
    }

    #[test]
    fn what_was_taken_back_was_never_gone() {
        let mut motion = Motion { last_velocity: Vec3::X * 4.0, gone: 1.0, ..stick() };
        motion.take_back(0.25, 0.5);
        assert_eq!((motion.center, motion.last_velocity, motion.gone), (Vec3::new(-1.5, 1.0, 0.0), Vec3::X, 0.25));
    }

    #[test]
    fn another_weight_does_not_stop_it() {
        let mut motion = stick();
        motion.set_speed(Velocity { linear: Vec3::X, angular: Vec3::Y });
        let weight = Weight { axes: Quat::from_rotation_x(1.0), center: Vec3::Z, ..Weight::NONE };
        motion.set_weight(&weight);
        assert!(motion.speed().angular.abs_diff_eq(Vec3::Y, 1e-6) && motion.speed().linear == Vec3::X);
        assert!(motion.is_keyframed() && !stick().is_keyframed());
    }

    #[test]
    fn nothing_disturbs_what_never_rests() {
        let mut rests = [Some(5), None].map(|sights| Rest { steps: 3, sights, seen: Seen::default() });
        rests.iter_mut().for_each(Rest::disturb);
        assert_eq!(rests.map(|rest| rest.sights), [Some(0), None]);
    }
}
