//! The lock that the player picks, and the bobby pin in it.

use f4_core::{
    maths::{
        Transform,
        rotation::{AngleOrder, from_angles},
    },
    settings,
};
use glam::Vec3;

settings! {
    /// Where the lock and the pick are, and how they turn.
    pub struct LockSettings {
        /// Where the lock is: to the right.
        right: f32 = Ini("fLockPositionX:Interface", 0.0),
        /// How far away it is on a wide screen.
        away: f32 = Ini("fLockPositionYWide:Interface", 70.0),
        /// How far away it is on a screen that is 4 to 3 or narrower.
        away_on_narrow: f32 = Ini("fLockPositionY:Interface", -10.0),
        /// How high it is.
        up: f32 = Ini("fLockPositionZ:Interface", 1.0),
        /// How far the lock can be turned, in degrees.
        most: f32 = Ini("fLockMaxAngle:Interface", 90.0),
        /// How far the hole for the pick is from the middle of the lock.
        hole: f32 = Ini("fLockCenterOffset:Interface", 1.3),
        /// Where the pick turns around, seen from the lock: to the right.
        pivot_right: f32 = Ini("fLockRotCenterOffsetX:Interface", -0.2),
        /// The same, up.
        pivot_up: f32 = Ini("fLockRotCenterOffsetZ:Interface", 1.4),
    }
}

/// The model of the lock. Its animation `Rotate` turns it, see [`LockSettings::phase`].
pub const LOCK: &str = "Interface/Lockpicking/LockPickLock01.nif";

/// The model of the pick. Who has the skeleton key uses that.
pub const fn pick_model(has_skeleton_key: bool) -> &'static str {
    if has_skeleton_key {
        "Interface/Lockpicking/LockPickSkeletonKey01.nif"
    } else {
        "Interface/Lockpicking/LockPick01.nif"
    }
}

impl LockSettings {
    /// Where the lock is, in a picture of this size.
    pub fn lock(&self, size: [u32; 2]) -> Vec3 {
        let is_wide = size[0] as f32 / size[1] as f32 > 4.0 / 3.0;
        Vec3::new(self.right, if is_wide { self.away } else { self.away_on_narrow }, self.up)
    }

    /// Where the pick is that is turned by `pick`, in a lock that is turned by `lock`. Both are in degrees.
    pub fn pick(&self, pick: f32, lock: f32, size: [u32; 2]) -> Transform {
        let origin = self.lock(size) - self.hole(0.0);
        let pivot = Vec3::new(self.pivot_right, 0.0, self.pivot_up) - origin;
        let rotation = from_angles(AngleOrder::Xyz, Vec3::new(0.0, pick.to_radians(), 0.0));
        Transform { rotation, translation: self.hole(lock) + origin + pivot - rotation * pivot, scale: 1.0 }
    }

    /// Where the hole is in a lock that is turned by so many degrees, seen from its middle.
    fn hole(&self, lock: f32) -> Vec3 {
        let (up, right) = (self.most - lock).to_radians().sin_cos();
        Vec3::new(right, 0.0, up) * self.hole
    }

    /// At which part of its animation `Rotate`, from 0 to 1, the lock is turned by so many degrees.
    pub fn phase(&self, lock: f32) -> f32 {
        lock / self.most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pick_stays_in_the_hole_of_the_lock() {
        let settings = LockSettings::default();
        let size = [1920, 1080];
        assert_eq!(settings.lock(size), Vec3::new(0.0, 70.0, 1.0));
        assert_eq!(settings.lock([800, 600]).y, -10.0);
        // At first the hole is above the middle of the lock, and then to the right of it.
        let move_of = |lock| settings.pick(0.0, lock, size).translation - settings.pick(0.0, 0.0, size).translation;
        assert!(move_of(90.0).abs_diff_eq(Vec3::new(1.3, 0.0, -1.3), 1e-5), "{}", move_of(90.0));
        assert_eq!(settings.phase(45.0), 0.5);
    }
}
