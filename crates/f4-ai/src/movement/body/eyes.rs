//! Where the eyes of somebody are, and where they point.

use f4_core::maths::{self, heading};
use f4_forms::race::RaceNumbers;
use f4_navigation::walk::angles::direction;
use glam::{Mat3, Vec3};

/// The axis of the head along which people of a race look, if their race names one.
pub fn eye_axis(race: &RaceNumbers) -> Option<Vec3> {
    const PLACE: u32 = 5;
    match race.more_flags >> PLACE & 3 {
        0 => Some(Vec3::X),
        1 => Some(Vec3::Y),
        2 => Some(Vec3::Z),
        _ => None,
    }
}

/// The direction in which a head points, out of how it is turned in the world.
pub fn head_direction(head: Mat3, eye_axis: Vec3) -> Vec3 {
    head * eye_axis
}

/// The heading of that direction. Straight up or down counts as north.
pub fn head_heading(direction: Vec3) -> f32 {
    heading(direction).unwrap_or(0.0)
}

/// A look from the eyes of somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Where the eyes are.
    pub origin: Vec3,
    /// The unit vector in which they look.
    pub direction: Vec3,
}

impl Look {
    /// The look of somebody whose eyes are `eye_level` above their `feet`. It is always level.
    pub fn of_person(feet: Vec3, eye_level: f32, heading: f32) -> Self {
        let direction = maths::direction(direction(Vec3::new(0.0, 0.0, heading)));
        Self { origin: feet.with_z(eye_level + feet.z), direction }
    }

    /// The look of the player, also up and down. `camera` is where the camera of the first person is above their feet,
    /// and `shoulder` how far that of the third person is beside it, if it counts.
    pub fn of_player(feet: Vec3, camera: Vec3, shoulder: Option<Vec3>, heading: f32, pitch: f32) -> Self {
        let direction = maths::direction(direction(Vec3::new(pitch, 0.0, heading)));
        Self { origin: camera + feet + shoulder.unwrap_or(Vec3::ZERO), direction }
    }
}
