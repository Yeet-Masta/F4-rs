//! What a world of physics has to do for the bodies of things.

use f4_core::maths::Transform;
use f4_physics::{
    BodyKey, Engine, METER, Physics, Pose, System, SystemKey, Velocity,
    body::TopSpeed,
    engine::{Start, Weighing},
};

/// A world of physics that can do more with bodies than [`Physics`] asks for: join them, take them apart, and say where
/// they will be.
pub trait BodyWorld: Physics {
    /// Adds bodies with their joints, as [`add`](Physics::add) does, and says how they begin.
    fn add_as(&mut self, system: &System, place: &Transform, start: Start) -> SystemKey;

    /// Whether a body is in the world, and was not [hidden](Self::hide).
    fn is_there(&self, body: BodyKey) -> bool;

    /// Takes bodies out of the world, but keeps them. What rests together with them wakes.
    fn hide(&mut self, bodies: &[BodyKey]);

    /// What a body weighs by its description and in its size, or 0 if only the game can move it. What was changed since
    /// does not count.
    fn own_mass(&self, body: BodyKey) -> f32;

    /// Where a body will be after some seconds if nothing touches it.
    fn predicted(&self, body: BodyKey, seconds: f32) -> Option<Pose>;

    /// How fast the last step moved a body.
    fn last_velocity(&self, body: BodyKey) -> Option<Velocity>;

    /// How fast a body can be now, in units of the game.
    fn top_speed(&self, body: BodyKey) -> Option<TopSpeed>;

    /// The bodies that are held together with one for good, itself among them, in the order of the world. What never moves
    /// is alone.
    fn held_with(&self, body: BodyKey) -> Vec<BodyKey>;

    /// The bodies that joints hold to one, also by way of others, in the order of their system.
    fn joined_with(&self, body: BodyKey) -> Vec<BodyKey>;

    /// Holds bodies together with another one for good. The whole weighs as much as that one until it is
    /// [weighed](Self::weigh).
    fn attach(&mut self, target: BodyKey, others: &[BodyKey]);

    /// Lets a body move by itself that was held together with others, and takes its weight from them.
    fn detach(&mut self, body: BodyKey);

    /// Works out anew what a body weighs together with those that it is held together with.
    fn weigh(&mut self, body: BodyKey);

    /// Lets the joints that are between some bodies hold them, or not.
    fn hold_joints(&mut self, bodies: &[BodyKey], are_on: bool);
}

impl BodyWorld for Engine {
    fn add_as(&mut self, system: &System, place: &Transform, start: Start) -> SystemKey {
        Self::add_as(self, system, place, start)
    }

    fn is_there(&self, body: BodyKey) -> bool {
        self.details(body).is_some_and(|body| body.is_added)
    }

    fn hide(&mut self, bodies: &[BodyKey]) {
        self.hide_bodies(bodies);
    }

    fn own_mass(&self, body: BodyKey) -> f32 {
        let weight = self.details(body).map(|body| body.weight);
        weight.filter(|weight| weight.is_known()).map_or(0.0, |weight| weight.kilograms)
    }

    fn predicted(&self, body: BodyKey, seconds: f32) -> Option<Pose> {
        Self::predicted(self, body, seconds)
    }

    fn last_velocity(&self, body: BodyKey) -> Option<Velocity> {
        let motion = self.motion(body)?;
        Some(Velocity { linear: motion.last_velocity * METER, angular: motion.axes * motion.last_spin })
    }

    fn top_speed(&self, body: BodyKey) -> Option<TopSpeed> {
        let top_speed = self.motion(body)?.properties.top_speed;
        Some(TopSpeed { linear: top_speed.linear * METER, ..top_speed })
    }

    fn held_with(&self, body: BodyKey) -> Vec<BodyKey> {
        self.motion(body).map_or_else(|| vec![body], |motion| motion.bodies.clone())
    }

    fn joined_with(&self, body: BodyKey) -> Vec<BodyKey> {
        Self::joined_with(self, body)
    }

    fn attach(&mut self, target: BodyKey, others: &[BodyKey]) {
        Self::attach(self, target, others, Weighing::Keep);
    }

    fn detach(&mut self, body: BodyKey) {
        Self::detach(self, body, Weighing::Anew);
    }

    fn weigh(&mut self, body: BodyKey) {
        Self::weigh(self, body);
    }

    /// Does nothing yet, as no joint holds anything before time passes.
    fn hold_joints(&mut self, _: &[BodyKey], _: bool) {}
}
