//! The camera shakes, as from an explosion.

use f4_core::{
    maths::{AngleOrder, inverse, rotation},
    settings::settings,
};
use glam::{Mat3, Quat, Vec3};

use super::turned;

settings! {
    /// How the camera shakes.
    pub struct ShakeSettings {
        /// How long it shakes if nothing else is said, in seconds.
        time: f32 = Game("fCameraShakeTime", 1.25),
        /// In the last seconds, this many, it gets weaker.
        fade_time: f32 = Game("fCameraShakeFadeTime", 0.25),
        /// What shakes the camera at all does it at least this much.
        weakest: f32 = Game("fCameraShakeMultMin", 0.0),
        /// Up to this distance, everything shakes the camera with full strength.
        near: f32 = Game("fCameraShakeDistMin", 300.0),
        /// The distance up to which something of strength 1 has its full strength.
        fade_start: f32 = Game("fCameraShakeDistFadeStart", 2000.0),
        /// How much farther away something of strength 1 is no longer felt.
        fade_distance: f32 = Game("fCameraShakeDistFadeDelta", 2500.0),
    }
}

/// Something that shakes the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// How strong it is, from 0. More than 1 reaches farther, but shakes no harder than 1.
    pub strength: f32,
    /// How far it is from the camera.
    pub distance: f32,
    /// How long it shakes, in seconds. 0 stands for [`ShakeSettings::time`].
    pub seconds: f32,
    /// How much farther it reaches than others of its strength.
    pub reach: f32,
}

/// How the object in the mesh is turned whose animation is the shaking (`sCameraShakeFilename`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movement {
    /// At the start of the animation.
    pub start: Mat3,
    /// Now.
    pub now: Mat3,
}

/// What is left of the shaking.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shake {
    /// How strong it is, from 0 to 1.
    pub strength: f32,
    /// How long it goes on, in seconds.
    pub left: f32,
}

impl Shake {
    /// Begins to shake, unless the blow is too far away. A new blow replaces one that is still felt, even if it is
    /// weaker.
    pub fn begin(&mut self, settings: &ShakeSettings, blow: Blow) {
        let Blow { mut strength, distance, seconds, reach } = blow;
        if strength <= 0.0 {
            return;
        }
        let mut fade_start = settings.fade_start * strength;
        let mut fade_distance = settings.fade_distance * strength;
        if fade_start < settings.near {
            fade_start = settings.near;
        }
        if reach != 1.0 {
            fade_start *= reach;
            fade_distance *= reach;
        }
        if distance >= fade_distance + fade_start {
            return;
        }
        if distance > fade_start {
            strength *= 1.0 - (distance - fade_start) / fade_distance;
        }
        self.strength = if strength > 1.0 { 1.0 } else { strength.max(settings.weakest) };
        self.left = if seconds > 0.0 { seconds } else { settings.time };
    }

    /// Lets time pass, and gives how the camera is turned by the shaking, to be put after its own rotation.
    ///
    /// The time passes with each call, so some views have less of it left after a frame than others.
    pub(super) fn turn(&mut self, settings: &ShakeSettings, movement: Option<Movement>, seconds: f32) -> Quat {
        let Some(movement) = movement.filter(|_| self.strength != 0.0 && self.left != 0.0) else {
            *self = Self::default();
            return Quat::IDENTITY;
        };
        self.left -= seconds;
        if self.left < 0.0 {
            *self = Self::default();
            return Quat::IDENTITY;
        }
        let amount =
            if self.left < settings.fade_time { self.left * self.strength / settings.fade_time } else { self.strength };
        if amount <= 0.0 {
            return Quat::IDENTITY;
        }
        let shaken = inverse(&movement.start).unwrap_or(Mat3::ZERO) * movement.now;
        let Vec3 { x, y, z } = rotation::to_angles(AngleOrder::Xyz, &shaken) * amount;
        turned(x, y, z)
    }
}

#[cfg(test)]
mod tests {
    use super::{Blow, Shake, ShakeSettings};

    #[test]
    fn blows_are_felt_less_with_the_distance() {
        let settings = ShakeSettings::default();
        let felt = |strength, distance| {
            let mut shake = Shake::default();
            shake.begin(&settings, Blow { strength, distance, seconds: 0.0, reach: 1.0 });
            shake
        };
        assert_eq!(felt(1.0, 2000.0), Shake { strength: 1.0, left: 1.25 });
        assert_eq!(felt(1.0, 3250.0).strength, 0.5);
        assert_eq!(felt(1.0, 4500.0), Shake::default());
        assert_eq!(felt(3.0, 0.0).strength, 1.0);
        // A weak one starts to fade at 300 and is gone 250 farther.
        assert_eq!(felt(0.1, 300.0).strength, 0.1);
        assert_eq!(felt(0.1, 551.0), Shake::default());
    }
}
