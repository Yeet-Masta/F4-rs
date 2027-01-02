//! The view of somebody who is down.

use f4_core::{random::Random, settings::settings};
use glam::{Mat3, Quat, Vec3};

use super::{
    Eye, Moment, View,
    third_person::{ThirdPerson, ThirdPersonSettings},
    turned,
};

settings! {
    /// The view of somebody who is down.
    pub struct BleedoutSettings {
        /// How long the view takes to change back, in milliseconds.
        end_time: i32 = Ini("iBleedoutTransitionMillis:Camera", 500),
    }
}

/// The view of somebody who is down, from far above and a random side.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bleedout {
    /// Where one looks, which this view does not show.
    pub body: ThirdPerson,
    rotation: Mat3,
    position: Vec3,
    heading: f32,
}

impl Bleedout {
    pub fn new(settings: &ThirdPersonSettings) -> Self {
        let body = ThirdPerson::new(settings, View::Bleedout);
        Self { body, rotation: Mat3::IDENTITY, position: Vec3::ZERO, heading: 0.0 }
    }

    pub fn begin(&mut self, random: &mut Random) {
        self.rotation = Mat3::IDENTITY;
        let number = random.below(u32::MAX) as f32;
        self.heading = number * std::f32::consts::FRAC_PI_4 * (1.0 / 32_767.0);
    }

    /// Where the camera is.
    pub fn position(&self) -> Vec3 {
        self.position
    }

    /// Lets a frame pass, and gives where the camera is, if there is a place without a wall.
    pub fn update(&mut self, moment: &mut Moment<'_>, bone: Option<Vec3>) -> Option<Eye> {
        /// How far the camera looks down, in radians.
        const PITCH: f32 = std::f32::consts::FRAC_PI_6;
        /// Turns to try one after the other. They are meant to be quarter turns, but the original adds the degrees to
        /// an angle in radians.
        const TURNS: [f32; 4] = [0.0, 90.0, 180.0, 270.0];

        for (index, turn) in TURNS.into_iter().enumerate() {
            if index > 0 || self.rotation == Mat3::IDENTITY {
                self.rotation = Mat3::from_quat(turned(PITCH, 0.0, self.heading + turn));
            }
            if self.stand(moment, bone) {
                return Some(Eye { position: self.position, turn: Quat::from_mat3(&self.rotation) });
            }
        }
        None
    }

    /// Puts the camera where it should be, and says whether no wall is in its way.
    fn stand(&mut self, moment: &mut Moment<'_>, bone: Option<Vec3>) -> bool {
        const DISTANCE: f32 = 200.0;

        let followed = &*moment.followed;
        let middle = bone.or_else(|| followed.root.map(|root| root.translation + Vec3::Z * followed.eye_height));
        let Some(middle) = middle.filter(|&middle| middle != Vec3::ZERO) else {
            self.position = Vec3::ZERO;
            return true;
        };
        self.position = middle + self.rotation * (Vec3::NEG_Y * DISTANCE);
        !moment.keep_out_of_walls(middle, &mut self.position, None).0
    }
}
