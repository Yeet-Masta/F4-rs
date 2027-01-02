//! The light that lets the player see their target in the dark.

use f4_core::settings::settings;
use glam::{Mat3, Vec3};

settings! {
    /// Where the light stands and how bright it is.
    pub struct LightSettings {
        /// At this level of light around the target, it is brightest.
        dark: f32 = Ini("fVATSLightLevelMin:VATS", -100.0),
        /// At this level, it is off.
        bright: f32 = Ini("fVATSLightLevelMax:VATS", 400.0),
        /// How far it is turned aside from the line to the player, in radians.
        angle: f32 = Ini("fVATSLightAngle:VATS", 0.0),
        /// How far from the target it is.
        distance: f32 = Ini("fVATSLightDistance:VATS", 100.0),
        /// How much higher it is.
        elevation: f32 = Ini("fVATSLightElevation:VATS", 100.0),
        /// Its color.
        red: f32 = Ini("fVatsLightColorR:VATS", 0.7),
        /// See `red`.
        green: f32 = Ini("fVatsLightColorG:VATS", 0.7),
        /// See `red`.
        blue: f32 = Ini("fVatsLightColorB:VATS", 0.7),
    }
}

/// Who is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    /// Where they stand.
    pub position: Vec3,
    /// The middle of their body.
    pub middle: Vec3,
    /// How much light falls on them.
    pub level: f32,
    /// How much of that comes from lamps that move or flicker, from 0 to 1. It does not count.
    pub moving_part: f32,
}

/// The light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// Where it is.
    pub position: Vec3,
    /// How far it reaches.
    pub radius: f32,
    /// Its color, from 0 to 1.
    pub color: Vec3,
}

impl LightSettings {
    /// The light for somebody at whom one looks from a place.
    pub fn lamp(&self, from: Vec3, lit: &Lit) -> Lamp {
        /// Shorter ways have no direction.
        const SHORTEST: f32 = 1e-6;
        /// What light that moves adds to the level at most.
        const MOVING: f32 = 100.0;

        let way = from - lit.position;
        let direction = if way.length() > SHORTEST { way.normalize() } else { Vec3::ZERO };
        let position =
            lit.middle + Mat3::from_rotation_z(self.angle) * direction * self.distance + Vec3::Z * self.elevation;
        let level = lit.level - lit.moving_part * MOVING;
        let brightness = (1.0 - (level - self.dark) / (self.bright - self.dark)).clamp(0.0, 1.0);
        Lamp {
            position,
            radius: (position - lit.middle).length() * 2.0,
            color: Vec3::new(self.red, self.green, self.blue) * brightness,
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{LightSettings, Lit};

    #[test]
    fn the_light_is_above_between_both() {
        let lit = Lit { position: Vec3::ZERO, middle: Vec3::Z * 60.0, level: 150.0, moving_part: 0.0 };
        let lamp = LightSettings::default().lamp(Vec3::X * 500.0, &lit);
        assert_eq!(lamp.position, Vec3::new(100.0, 0.0, 160.0));
        assert!((lamp.radius - 200.0 * 2.0_f32.sqrt()).abs() < 1e-3);
        assert!((lamp.color - Vec3::splat(0.35)).length() < 1e-6);
    }
}
