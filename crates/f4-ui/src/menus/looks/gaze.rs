//! Where the person looks, and how the camera goes around the body.

use f4_core::settings::settings;
use glam::{Mat3, Vec3};

settings! {
    /// How the player turns the person's head and the camera.
    pub struct Turning {
        /// How far the head turns to one side, in degrees.
        least_yaw: f32 = Ini("fLooksMenuHeadTrackYawMin:Interface", -60.0),
        /// How far it turns to the other side.
        most_yaw: f32 = Ini("fLooksMenuHeadTrackYawMax:Interface", 60.0),
        /// How far it turns up or down.
        least_pitch: f32 = Ini("fLooksMenuHeadTrackPitchMin:Interface", -30.0),
        /// How far it turns the other way.
        most_pitch: f32 = Ini("fLooksMenuHeadTrackPitchMax:Interface", 30.0),
        /// How fast a stick turns the head to the sides, in degrees for each second.
        stick_yaw: f32 = Ini("fLooksMenuHeadTrackYawScale:Interface", 70.0),
        /// The same for up and down.
        stick_pitch: f32 = Ini("fLooksMenuHeadTrackPitchScale:Interface", 70.0),
        /// By how many degrees the mouse turns the head to the sides for each pixel.
        mouse_yaw: f32 = Ini("fLooksMenuHeadMouseYawScale:Interface", 0.11),
        /// The same for up and down.
        mouse_pitch: f32 = Ini("fLooksMenuHeadMousePitchScale:Interface", 0.11),
        /// How far the mouse moves the camera around the body for each pixel.
        mouse_body: f32 = Ini("fLooksMenuBodyMouseScale:Interface", 0.001),
        /// How much the mouse changes the face for each pixel.
        mouse_face: f32 = Ini("fLooksMenuHeadMouseSculptScale:Interface", 0.1),
        /// How fast a stick moves the cursor, in pixels for each second.
        cursor: f32 = Ini("fGamepadCursorSpeedLooksMenu_G:Interface", 650.0),
        /// For how long, in milliseconds, the person is at least shown as they are before they are made anew.
        pause: u32 = Ini("uMaxLooksMenuFaceUpdateRate:Interface", 100),
    }
}

/// Where the person's head is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadPlace {
    /// Where their eyes are.
    pub eyes: Vec3,
    /// How the body is turned.
    pub rotation: Mat3,
}

/// How far the person looks to the side and up, in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gaze {
    /// To the side.
    pub yaw: f32,
    /// Up or down.
    pub pitch: f32,
}

impl Gaze {
    /// Turns the head, as far as it goes.
    pub fn turn(&mut self, yaw: f32, pitch: f32, turning: &Turning) {
        let limited = |angle: f32, least: f32, most: f32| {
            if angle > most {
                most
            } else if angle < least {
                least
            } else {
                angle
            }
        };
        self.yaw = limited(self.yaw - yaw, turning.least_yaw, turning.most_yaw);
        self.pitch = limited(self.pitch + pitch, turning.least_pitch, turning.most_pitch);
    }

    /// The point that the person looks at.
    pub fn target(self, head: HeadPlace) -> Vec3 {
        /// What lies ahead, seen from the head.
        const AHEAD: Vec3 = Vec3::new(DISTANCE, 0.0, 0.0);
        const DISTANCE: f32 = 100.0;

        let ahead =
            Mat3::from_rotation_y(-self.pitch.to_radians()) * (Mat3::from_rotation_z(-self.yaw.to_radians()) * AHEAD);
        // Bodies look along y, and not along x.
        head.eyes + Mat3::from_rotation_z(90.0_f32.to_radians()) * (head.rotation * ahead)
    }
}

/// Where the camera is on its way around the body, from 0 to 1, after it has moved on.
pub(super) fn around_body(place: f32, by: f32) -> f32 {
    let place = place + by;
    if place > 1.0 {
        1.0
    } else if place < 0.0 {
        0.0
    } else {
        place
    }
}

#[cfg(test)]
mod tests {
    use super::{Gaze, HeadPlace, Turning, around_body};
    use glam::{Mat3, Vec3};

    #[test]
    fn heads_turn_as_far_as_they_go() {
        let turning = Turning::default();
        let mut gaze = Gaze::default();
        gaze.turn(20.0, 10.0, &turning);
        assert_eq!(gaze, Gaze { yaw: -20.0, pitch: 10.0 });
        gaze.turn(1000.0, 1000.0, &turning);
        assert_eq!(gaze, Gaze { yaw: -60.0, pitch: 30.0 });
        assert_eq!([around_body(0.5, 0.2), around_body(0.5, 2.0), around_body(0.5, -2.0)], [0.7, 1.0, 0.0]);
    }

    #[test]
    fn who_does_not_turn_looks_ahead() {
        let head = HeadPlace { eyes: Vec3::new(1.0, 2.0, 3.0), rotation: Mat3::IDENTITY };
        let ahead = Gaze::default().target(head) - head.eyes;
        assert!((ahead.normalize() - Vec3::Y).length() < 1e-5, "{ahead}");
    }
}
