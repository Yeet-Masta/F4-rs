//! Moving single bones of a pose: arms and legs so that their end reaches a place, and heads so that they look at one.
//!
//! [`MovingPose`] is the pose while it is changed. [`Limb`] bends two bones, and [`Gaze`] turns one. What stands on the
//! ground is in [`crate::feet`].
//!
//! Everything is in the space of the model. Lengths are in the game's units and angles in radians.

mod gaze;
mod limb;
mod moving;
pub(crate) mod turn;

pub use self::{
    gaze::{Gaze, Look, Range},
    limb::{Goal, Limb, Strength},
    moving::{Children, MovingPose},
};
