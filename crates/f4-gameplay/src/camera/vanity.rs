//! The view that turns around the player after a while without any input.

use std::f32::consts::TAU;

use f4_core::settings::settings;
use glam::Vec3;

use super::{Eye, Moment, turned, wrapped};

settings! {
    /// The view that turns around the player after a while without any input.
    pub struct VanitySettings {
        /// Whether there is none.
        is_disabled: bool = Ini("bDisableAutoVanityMode:Camera", false),
        /// How far away the camera is.
        distance: f32 = Ini("fDefaultAutoVanityZoom:Camera", 300.0),
        /// How far away it is from a vertibird.
        vertibird_distance: f32 = Ini("fVertibirdAutoVanityZoom:Camera", 975.0),
        /// How fast it turns, in radians for each second.
        speed: f32 = Ini("fAutoVanityIncrement:Camera", 0.3),
    }
}

/// The view that turns around the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Vanity {
    /// The heading of the camera.
    pub yaw: f32,
}

impl Vanity {
    /// Where the camera is now.
    pub fn eye(&self, moment: &mut Moment<'_>) -> Eye {
        let turn = turned(0.0, 0.0, self.yaw);
        let followed = &*moment.followed;
        let Some(root) = followed.root else { return Eye { position: Vec3::ZERO, turn } };
        let settings = &moment.settings.vanity;
        let distance = if followed.is_player { settings.distance } else { settings.vertibird_distance };
        let head = root.translation + Vec3::Z * followed.eye_height;
        let mut position = head + turn * (Vec3::NEG_Y * distance);
        let (_, person) = moment.keep_out_of_walls(head, &mut position, None);
        moment.fade_who_is_close(position, person, true);
        Eye { position, turn }
    }

    /// Lets time pass, and gives where the camera was before it.
    pub fn update(&mut self, moment: &mut Moment<'_>) -> Eye {
        let eye = self.eye(moment);
        self.yaw = wrapped(self.yaw - moment.frame.seconds * moment.settings.vanity.speed, 0.0, TAU);
        eye
    }
}
