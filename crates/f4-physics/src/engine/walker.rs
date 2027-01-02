//! Bodies that walk: people, creatures, and everything else with legs.
//!
//! They cannot be like other bodies, which tip over, slide down stairs and get stuck at every edge. The original has two
//! kinds:
//!
//! | Kind | What it is | Who has it |
//! |---|---|---|
//! | [`ShapeWalker`] | A shape that looks where it can go, and is then put there. It never turns by itself, and nothing else can move it | Most |
//! | [`BodyWalker`] | A real body that cannot be turned. The solver moves it, and it pushes and is pushed | Those who have to be pushed, by the choice of the game |
//!
//! Both are told a velocity for each step, and both say what they stand on, as [`Ground`]. What makes them want to go
//! somewhere, jump or fall is not here. Neither feels gravity by itself: a [`ShapeWalker`] has no weight, and who steers a
//! [`BodyWalker`] gives it a new velocity in each step.
//!
//! [`footing`] is what the game adds to both: who steps aside for whom, steps, steep slopes, and what nobody can stand on.
//!
//! Lengths are in meters here, as in all of the engine.

pub mod actor;
mod body;
pub mod course;
pub mod footing;
pub mod frame;
pub mod lean;
pub mod room;
mod shape;
pub mod stairs;
pub mod steering;
mod surfaces;
#[cfg(test)]
mod tests;

use glam::Vec3;

pub use self::{
    body::{BodyWalker, Extra, Footfall, Kept},
    shape::{Gait, Manners, Met, Notice, Question, ShapeWalker, Shove, Touch},
    surfaces::{Firmness, Friction, Glide, Surface, Wish, glide},
};

use super::{Engine, body::Body, motion::Motion};
use crate::BodyKey;

/// What somebody stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ground {
    /// Whether it carries them.
    pub hold: Hold,
    /// The direction away from it, or 0 in the air.
    pub normal: Vec3,
    /// How it moves, in meters a second.
    pub velocity: Vec3,
    /// How much farther away it is than it should be, in meters. Only a [`BodyWalker`] knows.
    pub gap: f32,
    /// Whether it could be pushed away. Only a [`BodyWalker`] knows.
    pub is_loose: bool,
}

/// Whether something carries somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hold {
    /// They are in the air.
    #[default]
    None,
    /// It is so steep that they slide down.
    Slides,
    /// They can stand.
    Stands,
}

/// A surface counts as ground if it points up at least so much.
const LEAST_RISE: f32 = 0.08;

impl Engine {
    /// A body that is in the world, and what moves it.
    fn present(&self, key: BodyKey) -> Option<(&Body, Option<&Motion>)> {
        let body = self.bodies.get(key).filter(|body| body.is_added)?;
        Some((body, body.motion.and_then(|motion| self.motions.get(motion))))
    }

    /// What can move a body.
    fn firmness(&self, key: BodyKey) -> Firmness {
        match self.motion(key) {
            None => Firmness::Fixed,
            Some(motion) if motion.is_keyframed() => Firmness::Moved,
            Some(_) => Firmness::Loose,
        }
    }

    /// How fast a point of a body moves.
    fn velocity_at(&self, key: BodyKey, point: Vec3) -> Vec3 {
        self.motion(key).map_or(Vec3::ZERO, |motion| motion.velocity_at(point))
    }

    /// The mass of a body in kilograms, or 0 if only the game moves it.
    fn mass_of(&self, key: BodyKey) -> f32 {
        let inverse = self.motion(key).map_or(0.0, |motion| motion.inverse_mass);
        if inverse == 0.0 { 0.0 } else { inverse.recip() }
    }

    fn layer(&self, key: BodyKey) -> Option<u8> {
        self.world.filter(key).map(|filter| filter.layer)
    }
}
