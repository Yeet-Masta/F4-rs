//! The numbers that shaders of the forward pass need for a surface.

use f4_core::maths::Transform;
use f4_formats::shader::Shader;
use glam::Vec3;

use super::{Kind, Parts, Technique};
use crate::{
    Features, View,
    frame::linear,
    light::Lights,
    resources::{Constants, group},
    surface::{Look, Special, matrix, threshold},
};

/// The constants of a shader for pixels that depend on the material.
pub fn pixel_material(shader: &Shader, technique: Technique, look: &Look) -> Vec<f32> {
    const ENVIRONMENT: usize = 19;
    const TINT: usize = 21;
    const LIGHTING: usize = 27;
    let mut constants = Constants::new(shader, group::MATERIAL);
    match look.special {
        // The second number is for a texture that says where it reflects, which no material file has.
        Special::Environment(environment) if technique.kind == Kind::Environment => {
            constants.set(ENVIRONMENT, &[environment.scale, 0.0]);
        }
        Special::Skin(tint) if technique.kind == Kind::Skin => {
            constants.set(TINT, &linear(tint.truncate()).extend(tint.w).to_array());
        }
        _ => {}
    }
    if technique.parts.contains(Parts::PALETTE) {
        constants.set(TINT, &[look.palette_scale]);
    }
    constants.set(LIGHTING, &[look.subsurface_rolloff, look.back_light_power]);
    constants.values
}

/// The constants of a shader for corners that depend on where the object is.
pub fn vertex_geometry(shader: &Shader, technique: Technique, place: &Transform, view: &View) -> Vec<f32> {
    const PLACE_IN_PICTURE: usize = 0;
    const WORLD: usize = 1;
    const EYE: usize = 3;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    if !technique.parts.contains(Parts::SKINNED) {
        let from_camera = matrix(&Transform { translation: place.translation - view.position, ..*place });
        constants.set_matrix(PLACE_IN_PICTURE, view.combined() * from_camera);
        if technique.is_in_world() {
            constants.set_matrix(WORLD, from_camera);
        }
    }
    let eye = if technique.is_in_world() { Vec3::ZERO } else { place.inverse().point(view.position) };
    constants.set(EYE, &eye.to_array());
    constants.values
}

/// The constants of a shader for pixels that depend on the object and the light on it.
pub fn pixel_geometry(
    shader: &Shader,
    technique: Technique,
    look: &Look,
    place: &Transform,
    view: &View,
    lights: &Lights,
) -> Vec<f32> {
    const LAMP_PLACES: usize = 0;
    const LAMP_COLORS: usize = 1;
    const SUN_DIRECTION: usize = 2;
    const SUN_COLOR: usize = 3;
    const ALPHA: usize = 6;
    const EMISSIVE: usize = 7;
    const ALPHA_TEST: usize = 8;
    const SPECULAR: usize = 14;
    const LAMPS: usize = 6;

    let mut constants = Constants::new(shader, group::GEOMETRY);
    let is_in_world = technique.is_in_world();
    let to_object = place.inverse();
    let sun = &lights.sun;
    let to_sun = if is_in_world { -sun.direction } else { to_object.rotation * -sun.direction };
    constants.set(SUN_DIRECTION, &to_sun.normalize_or_zero().to_array());
    constants.set(SUN_COLOR, &(linear(sun.color) * sun.strength * sun.image_strength).to_array());
    constants.set(ALPHA, &[0.0, 0.0, look.alpha]);
    constants.set(EMISSIVE, &linear(look.emissive).to_array());
    constants.set(ALPHA_TEST, &[threshold(look.alpha_threshold)]);
    // The game takes these surfaces for completely smooth.
    let specular_scale = if look.features.contains(Features::SPECULAR) { look.specular_scale } else { 0.0 };
    constants.set(SPECULAR, &[1.0, specular_scale, 1.0, 1.0]);

    let lamps = &lights.lamps[..lights.lamps.len().min(LAMPS)];
    let [mut places, mut colors] = [[[0.0; 4]; LAMPS]; 2];
    for ((lamp, place_of_lamp), color) in lamps.iter().zip(&mut places).zip(&mut colors) {
        let (position, radius) = if is_in_world {
            (lamp.position - view.position, lamp.radius)
        } else {
            (to_object.point(lamp.position), lamp.radius / place.scale)
        };
        *place_of_lamp = position.extend(radius).to_array();
        *color = (linear(lamp.color) * lamp.strength * lamp.fade).extend(0.0).to_array();
    }
    colors[0][3] = lamps.len() as f32;
    constants.set(LAMP_PLACES, places.as_flattened());
    constants.set(LAMP_COLORS, colors.as_flattened());
    constants.values
}
