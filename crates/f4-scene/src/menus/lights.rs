//! What lights the things that menus show.

use f4_render::{
    light::{Ambient, Lamp, LampFeatures, LampShape, Lights, Sun},
    shadow_pass::Shadow,
};
use glam::{Mat3, Vec3};

/// How light gets weaker with the distance here: with its square.
const FALLOFF: [f32; 3] = [0.0, 1.0, 2.0];

/// A lamp that shines to all sides.
pub fn lamp(position: Vec3, color: Vec3, radius: f32, strength: f32) -> Lamp {
    Lamp { position, color, radius, strength, falloff: FALLOFF, features: LampFeatures::SHINE, ..Lamp::default() }
}

/// The same for a cone that is `width` degrees wide and shines along the x axis of `rotation`. Its shadows begin at a
/// distance, if there is one, and are moved away by the second number from what throws them.
pub fn cone(ball: Lamp, rotation: Mat3, width: f32, shadow: Option<[f32; 2]>) -> Lamp {
    const POWER: f32 = 1.0;
    let shadow = shadow.map(|[near, bias]| Shadow { near, bias, never_fades: true });
    Lamp { rotation, shape: LampShape::Cone { angle: width.to_radians(), power: POWER }, shadow, ..ball }
}

/// All light for a thing in a menu: nothing comes from all sides there. `sun` is where its light goes, its color, and how
/// strong it is.
pub fn lights(lamps: Vec<Lamp>, sun: Option<(Vec3, Vec3, f32)>) -> Lights {
    let (direction, color, strength) = sun.unwrap_or((Vec3::NEG_Z, Vec3::ZERO, 0.0));
    let sun = Sun {
        direction,
        color,
        effect_color: color,
        strength,
        image_strength: 1.0,
        glare: 0.0,
        fog_power: 1.0,
        has_shadows: false,
    };
    Lights { sun, ambient: Ambient::default(), lamps, masks: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_end_at_their_radius() {
        let lamp = lamp(Vec3::ONE, Vec3::X, 50.0, 2.0);
        let [gone, factor, power] = lamp.falloff;
        assert_eq!([0.0, 0.5, 1.0].map(|part: f32| 1.0 - gone - factor * part.powf(power)), [1.0, 0.75, 0.0]);
        let cone = cone(lamp, Mat3::IDENTITY, 90.0, Some([3.0, 0.05]));
        assert!(
            matches!(cone.shape, LampShape::Cone { angle, .. } if (angle - std::f32::consts::FRAC_PI_2).abs() < 1e-6)
        );
        assert!(cone.shadow.is_some_and(|shadow| shadow.near == 3.0 && shadow.never_fades));
        assert_eq!((cone.radius, cone.features), (50.0, LampFeatures::SHINE));
    }

    #[test]
    fn without_a_sun_it_is_dark() {
        assert_eq!(lights(Vec::new(), None).sun.strength, 0.0);
        let lit = lights(Vec::new(), Some((Vec3::X, Vec3::ONE, 1.5))).sun;
        assert_eq!((lit.direction, lit.strength), (Vec3::X, 1.5));
    }
}
