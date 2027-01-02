//! How somebody walks: from where they want to go to a speed and a direction in each step.
//!
//! Who plans says in which direction and how fast somebody is to go, and where they are to look. Nobody can change their
//! speed or turn at once, so [`Steering`] makes a [`Step`] out of it.

pub mod angles;
pub mod smoothing;
pub mod speed;

use glam::Vec3;

use self::angles::{elevation, heading};

/// A direction and a speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// The angles in which it goes, as in [`angles`].
    pub direction: Vec3,
    /// How fast it goes, in game units per second.
    pub speed: f32,
}

impl Motion {
    /// The motion with a velocity.
    pub fn of(velocity: Vec3) -> Self {
        Self { direction: Vec3::new(-elevation(velocity), 0.0, heading(velocity)), speed: velocity.length() }
    }

    /// How far it goes in a second along each axis.
    pub fn velocity(self) -> Vec3 {
        if self.speed > 0.0 { angles::direction(self.direction) * self.speed } else { Vec3::ZERO }
    }
}
