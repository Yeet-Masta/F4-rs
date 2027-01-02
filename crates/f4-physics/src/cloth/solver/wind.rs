//! Wind that blows at cloth.

use std::f32::consts::PI;

use glam::Vec3;

use super::super::Fabric;

/// A wind that always comes from the same side, but not always with the same strength.
///
/// The original has some of them, which differ only in their [time](Self::time), and gives one to each cloth by chance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    /// Where it blows to.
    pub direction: Vec3,
    /// A lower and a higher speed, in units in a second. Gusts leave this range by up to twice its size, on both sides.
    pub speeds: [f32; 2],
    /// How quickly it changes.
    pub frequency: f32,
    /// How strongly cloth is taken along.
    pub drag: f32,
    /// How long it has blown, in seconds.
    pub time: f32,
}

/// A [`Wind`] and a cloth.
pub(super) struct Push {
    direction: Vec3,
    velocity: Vec3,
    drag: f32,
}

impl Default for Wind {
    /// What it is before somebody says what the weather is like. Without a direction, it only slows cloth down.
    fn default() -> Self {
        Self { direction: Vec3::ZERO, speeds: [-1.0, 5.0], frequency: 0.5, drag: 3.0, time: 0.0 }
    }
}

impl Wind {
    /// The speed of the air now.
    pub fn velocity(&self) -> Vec3 {
        let [low, high] = self.speeds;
        let strength = (1.0 + gusts(self.time * self.frequency)) * 0.5;
        self.direction * (low + strength * (high - low))
    }

    /// Heavy cloth is moved less.
    pub(super) fn push_on(&self, fabric: &Fabric) -> Push {
        let mass: f32 = fabric.particles.iter().map(|particle| particle.mass).sum();
        let drag = if mass == 0.0 { 0.0 } else { self.drag / mass };
        Push { direction: self.direction, velocity: self.velocity(), drag }
    }
}

impl Push {
    /// How much faster a particle gets in a second. Where cloth faces the wind, it gets more of it.
    pub(super) fn on(&self, normal: Vec3, speed: Vec3) -> Vec3 {
        (self.velocity - speed) * (normal.dot(self.direction).abs() * self.drag)
    }
}

/// Something between -5 and 5 that goes up and down without looking regular.
fn gusts(time: f32) -> f32 {
    (time.sin() * PI).sin() * 3.0 - (time.cos() * PI).cos() * 2.0
}
