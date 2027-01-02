//! Which point of somebody others look at.

use f4_core::settings::settings;
use glam::Vec3;

settings! {
    /// Where the player is looked at in first person.
    pub struct FirstPersonPlace {
        /// How far above the camera, in game units.
        above_camera: f32 = Game("fFirstPersonLookAtVertOffset", 0.0),
    }
}

impl FirstPersonPlace {
    /// The point at which others look if the player is in first person.
    pub fn of(&self, camera: Vec3) -> Vec3 {
        camera + Vec3::Z * self.above_camera
    }
}

/// Where the parts of somebody are, as far as their model has them.
#[derive(Clone, Copy, Debug)]
pub struct Parts {
    /// The eyes.
    pub eyes: Option<Vec3>,
    /// The head.
    pub head: Option<Vec3>,
    /// The torso.
    pub torso: Option<Vec3>,
    /// Where they stand.
    pub position: Vec3,
    /// How tall they are.
    pub height: f32,
}

impl Parts {
    /// The point at which others look: the eyes, or else the next best part.
    pub fn looked_at(&self) -> Vec3 {
        /// Where the head of somebody without a model is thought to be, as a part of the height.
        const HEAD: f32 = 0.9;

        let part = self.eyes.or(self.head).or(self.torso);
        part.unwrap_or(self.position + Vec3::Z * (self.height * HEAD))
    }
}
