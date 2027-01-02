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
