//! What holds the thing that somebody carries in front of them.
//!
//! A [`Spring`] pulls a point of a body to where it should be, and turns the body as it should be turned. It is no joint: it
//! gives the body a push before each step, and then the solver does with it what it does with all others. So what is carried
//! stops at a wall, and lags behind if one turns quickly.

use glam::{Mat3, Quat, Vec3};

use super::{Engine, body::Place};
use crate::{BodyKey, METER, Pose, Velocity};

/// How a [`Spring`] pulls. The game has settings for what is carried by hand, for what magic holds, and for limp bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    /// Which part of the way to the target is made up for in a step.
    pub elasticity: f32,
    /// Which part of the speed of the point is taken from it in each step.
    pub damping: f32,
    /// Which part of its speed the body keeps before anything pulls at it.
    pub kept: f32,
    /// How much faster the body can get in a second, in meters a second.
    pub strongest: f32,
}

/// Pulls a body to a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Spring {
    /// What is pulled.
    pub body: BodyKey,
    /// How it is pulled.
    pub pull: Pull,
    /// Where its [point](Self::point) should be, in units of the game.
    pub target: Vec3,
    /// How the body should be turned.
    pub rotation: Mat3,
    /// The point of the body that is pulled, as seen from it and in meters. It is the middle of the box around its shape.
    point: Vec3,
    /// How the body was turned as seen from the eyes of who took it.
    grip: Mat3,
    /// How far the point was from the target in the last step, in meters.
    behind: Vec3,
}

impl Spring {
    /// A spring that holds a body where it is, or nothing if the body is gone. `eyes` say how the one who takes it looks.
    pub fn new(engine: &Engine, body: BodyKey, pull: Pull, target: Vec3, eyes: Mat3) -> Option<Self> {
        /// No distance is as far as this, so that the first step always pulls.
        const NEVER: Vec3 = Vec3::splat(f32::MAX);

        let rotation = engine.details(body)?.place.rotation;
        let bounds = engine.world().bounds_at(body, Pose::default());
        let point = (bounds.min + bounds.max) * 0.5 / METER;
        Some(Self { body, pull, target, rotation, point, grip: eyes.transpose() * rotation, behind: NEVER })
    }

    /// Where the point is now that the spring pulls at, in units of the game.
    pub fn held_point(&self, engine: &Engine) -> Option<Vec3> {
        Some(engine.details(self.body)?.place.point(self.point) * METER)
    }

    /// Turns the body along with the eyes of who carries it, and by what they turned it in their hands since.
    pub fn face(&mut self, eyes: Mat3, by_hand: Mat3) {
        self.rotation = eyes * self.grip * by_hand;
    }

    /// Pulls once, before a step that takes some seconds.
    ///
    /// A body that rests is left alone if neither its way to the target nor its rotation has changed.
    pub fn pull(&mut self, engine: &mut Engine, seconds: f32) {
        if let Some(behind) = self.pull_once(engine, seconds) {
            self.behind = behind;
        }
    }

    /// Pulls in a frame without a step, so that the next one finds the body on its way already. For the next step, that
    /// counts as if nothing had pulled.
    pub fn pull_between(&self, engine: &mut Engine, seconds: f32) {
        self.pull_once(engine, seconds);
    }

    /// Pulls, and returns how far the point is from the target then, in meters, unless nothing was to be done.
    fn pull_once(&self, engine: &mut Engine, seconds: f32) -> Option<Vec3> {
        /// A way that differs by less than this is the same one, in meters.
        const SAME_WAY: f32 = 1.0 / 255.0;

        let body = engine.details(self.body).filter(|body| body.is_added)?;
        if seconds <= 0.0 || engine.motion(self.body)?.is_keyframed() {
            return None;
        }
        let place = Pose { position: self.target, rotation: Quat::from_mat3(&self.rotation).normalize() };
        let spin = engine.speed_to(self.body, &Place::new(place), seconds)?.angular;
        let point = body.place.point(self.point);
        let behind = point - self.target / METER;
        if body.is_resting()
            && behind.abs_diff_eq(self.behind, SAME_WAY)
            && spin.abs_diff_eq(Vec3::ZERO, f32::EPSILON)
        {
            return None;
        }

        let speed = engine.motion(self.body)?.speed();
        let Velocity { linear, angular } = speed;
        engine.set_speed(
            self.body,
            Velocity { linear: linear * self.pull.kept, angular: angular * self.pull.kept },
        );
        let motion = engine.motion(self.body)?;
        let missing = behind * (self.pull.elasticity / seconds) + motion.velocity_at(point) * self.pull.damping;
        let impulse = -motion.impulse_for(missing.as_dvec3(), point).as_vec3();
        let strongest = motion.inverse_mass.recip() * seconds * self.pull.strongest;
        let linear = motion.velocity;
        engine.set_speed(self.body, Velocity { linear, angular: spin });
        // It pushes the center: the rotation is given already.
        engine.hit(self.body, |motion| motion.push(impulse.clamp_length_max(strongest)));
        Some(behind)
    }
}
