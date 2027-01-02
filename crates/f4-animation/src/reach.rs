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

use glam::Vec3;

pub use self::{
    gaze::{Gaze, Look, Range},
    limb::{Goal, Limb, Strength},
    moving::{Children, MovingPose},
};
use crate::pose::{Placement, turned};

impl Placement {
    /// Where a point of this is in the space around it.
    ///
    /// Its size counts, although it does not for what hangs from it, see [`Placement`]. The original has both.
    pub fn point(&self, point: Vec3) -> Vec3 {
        self.translation + turned(self.rotation, self.scale * point)
    }
}
