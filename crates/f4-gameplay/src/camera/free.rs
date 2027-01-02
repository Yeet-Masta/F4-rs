//! A camera that flies anywhere, for the console command `tfc`.

use std::f32::consts::TAU;

use f4_core::{
    maths::{AngleOrder, rotation},
    settings::settings,
};
use glam::{Mat3, Quat, Vec2, Vec3};

use super::{Eye, Frame, wrapped};

settings! {
    /// A camera that flies anywhere.
    pub struct FreeSettings {
        /// How far it moves in a frame, whatever time that takes.
        speed: f32 = Ini("fFreeCameraTranslationSpeed:Camera", 20.0),
        /// How fast it turns.
        turning_speed: f32 = Ini("fFreeCameraRotationSpeed:Camera", 3.0),
        /// How much faster it moves while the button to run is down.
        run: f32 = Ini("fFreeCameraRunSpeed:Camera", 2.0),
    }
}

/// Buttons for the free camera.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreeInput {
    /// To the right and ahead, each from -1 to 1.
    pub movement: Vec2,
    /// Up as the camera sees it, from -1 to 1.
    pub rise: f32,
    /// Up in the world, or down, in place of all other ways up: 1, 0 or -1.
    pub lift: i8,
    /// Whether the button to run is down.
    pub runs: bool,
}

/// A camera that flies anywhere.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Free {
    /// Where it is.
    pub position: Vec3,
    /// How far it looks down, in radians.
    pub pitch: f32,
    /// Its heading, in radians.
    pub yaw: f32,
    /// Whether it stays at its height when it flies ahead while it looks up or down.
    pub keeps_height: bool,
}

impl Free {
    /// Takes the place of another view.
    pub(super) fn take_over(&mut self, eye: Eye) {
        self.position = eye.position;
        let angles = rotation::to_angles(AngleOrder::Zxy, &Mat3::from_quat(eye.turn));
        (self.pitch, self.yaw) = (angles.x, angles.z);
    }

    pub(super) fn update(&mut self, settings: &FreeSettings, frame: &Frame<'_>) -> Eye {
        let FreeInput { movement, rise, lift, runs } = frame.free;
        let speed = if runs { settings.speed * settings.run } else { settings.speed };
        let look = frame.look * (frame.real_seconds * settings.turning_speed);
        self.yaw = wrapped(self.yaw + look.x, 0.0, TAU);
        self.pitch = wrapped(self.pitch - look.y, 0.0, TAU);
        let pitch = if self.keeps_height { 0.0 } else { self.pitch };
        let mut way =
            rotation::from_angles(AngleOrder::Zxy, Vec3::new(pitch, 0.0, self.yaw)) * (movement.extend(rise) * speed);
        if lift != 0 {
            way.z = f32::from(lift) * speed;
        }
        self.position += way;
        self.eye()
    }

    pub(super) fn eye(&self) -> Eye {
        let rotation = rotation::from_angles(AngleOrder::Zxy, Vec3::new(self.pitch, 0.0, self.yaw));
        Eye { position: self.position, turn: Quat::from_mat3(&rotation) }
    }
}
