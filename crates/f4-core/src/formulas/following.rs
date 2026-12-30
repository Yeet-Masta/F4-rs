//! How close followers stay.

use crate::settings::settings;

settings! {
    /// The zones around somebody in which followers behave differently. They depend on the distance
    /// that the followers are told to keep.
    pub struct Following {
        /// Least radius of the zone in which followers stop, as part of the distance.
        min_stop_factor: f32 = Game("fFollowStopZoneMinMult", 0.5),
        /// Width of the zone in which followers slow down to stop.
        slowdown_width: f32 = Game("fFollowSlowdownZoneWidth", 150.0),
        /// Width of the zone in which followers are as fast as the one they follow.
        match_speed_width: f32 = Game("fFollowMatchSpeedZoneWidth", 128.0),
        /// Radius of the zone in which followers walk, as part of the distance.
        walk_factor: f32 = Game("fFollowWalkZoneMult", 1.0),
    }
}

impl Following {
    /// Distance at which followers stop.
    pub fn stop(&self, distance: f32) -> f32 {
        let after_slowdown = distance - self.slowdown_width;
        let least = self.min_stop_factor * distance;
        if least > after_slowdown { least } else { after_slowdown }
    }

    /// Distance at which followers that stand start to move.
    pub fn start(&self, distance: f32) -> f32 {
        0.5 * self.match_speed_width + distance
    }

    /// Distance up to which followers are as fast as the one they follow.
    pub fn match_speed(&self, distance: f32) -> f32 {
        self.match_speed_width + distance
    }

    /// Distance up to which followers walk.
    pub fn walk(&self, distance: f32) -> f32 {
        distance * self.walk_factor
    }
}
