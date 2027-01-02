//! Changing the shots of a path, and how much weapons zoom.

use super::{CameraPath, CameraShot, Zoom};
use crate::Link;

impl CameraPath {
    /// Adds a shot behind another one. Without that, or if the path does not have it, the new one is the first.
    pub fn insert_shot(&mut self, shot: Link<CameraShot>, behind: Option<Link<CameraShot>>) {
        let before = behind.and_then(|behind| self.shots.iter().position(|&other| other == behind));
        self.shots.insert(before.map_or(0, |place| place + 1), shot);
    }
}

impl Zoom {
    /// Changes what the angle of the view is divided by while somebody aims with a weapon.
    ///
    /// A weapon without a zoom gets one of its own, unless the factor is the usual one. Weapons that share a zoom share
    /// the change.
    pub fn set_factor(zoom: &mut Option<Self>, factor: f32) {
        if factor != Self::default().factor || zoom.is_some() {
            zoom.get_or_insert_default().factor = factor;
        }
    }
}
