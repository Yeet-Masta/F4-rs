//! The numbers that shaders of the geometry pass need for a surface.

use f4_core::maths::Transform;
use f4_formats::{material::Surface, nif::material::Wetness, shader::Shader};
use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::{
    Features,
    frame::{linear, rows},
    geometry_pass::Technique,
};

/// How a surface looks, without its textures.
#[derive(Clone, Debug)]
pub struct Look {
    /// What it has and does.
    pub features: Features,
    /// Moves the texture.
    pub uv_offset: Vec2,
    /// Stretches the texture.
    pub uv_scale: Vec2,
    /// How much of it is there while it fades in or out, from 0 to 1. This is not the alpha of the material, which
    /// the geometry pass does not look at.
    pub fade: f32,
    /// Whether what is behind it shines through.
    pub blends: bool,
    /// Pixels that are less solid than this are left out, if the technique tests that.
    pub alpha_threshold: u8,
    /// Color of its own light, with its strength.
    pub emissive: Vec3,
    /// How smooth it is.
    pub smoothness: f32,
    /// Strength of reflections.
    pub specular_scale: f32,
    /// Strength of light from behind.
    pub back_light_power: f32,
    /// How far light gets through it.
    pub subsurface_rolloff: f32,
    /// The look when it is wet.
    pub wetness: Wetness,
    /// What makes it special.
    pub special: Special,
    /// Which line of the palette to use.
    pub palette_scale: f32,
}

/// What makes a surface special. The game has only one of these for each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Special {
    /// Nothing that shaders need numbers for.
    #[default]
    Nothing,
    /// It reflects its environment.
    Environment(Environment),
    /// It is skin with this color, and how strong that is.
    Skin(Vec4),
}

/// How a surface reflects its environment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Environment {
    /// Strength of the reflection.
    pub scale: f32,
    /// Whether it reflects what is on the screen.
    pub screen_space: bool,
    /// The same when it is wet.
    pub wet_screen_space: bool,
}

impl Look {
    /// How a mesh with these features looks with a material file.
    pub fn new(features: Features, surface: &Surface) -> Self {
        let (common, parts) = (&surface.common, &surface.parts);
        let environment = Environment {
            scale: common.environment_scale,
            // The game reads `screen_reflections`, but does nothing with it.
            screen_space: false,
            wet_screen_space: common.wet_screen_reflections,
        };
        let features = features.with_surface(surface);
        let special = if features.contains(Features::ENVIRONMENT) {
            Special::Environment(environment)
        } else if features.intersects(Features::GLOW_MAP | Features::FACE) {
            Special::Nothing
        } else if features.contains(Features::SKIN_TINT) {
            // The color is that of a person, who the file does not know.
            Special::Skin(Vec4::ZERO)
        } else {
            Special::Nothing
        };
        Self {
            features,
            uv_offset: common.uv_offset,
            uv_scale: common.uv_scale,
            fade: 1.0,
            blends: common.blend.is_some(),
            alpha_threshold: common.alpha_threshold,
            emissive: parts.emissive_color.unwrap_or(Vec3::ZERO) * parts.emissive_scale,
            smoothness: parts.smoothness,
            specular_scale: parts.specular_scale,
            // The game does not look at `back_lighting`.
            back_light_power: parts.back_light_power,
            subsurface_rolloff: if parts.subsurface_lighting { parts.subsurface_rolloff } else { 0.0 },
            wetness: Wetness {
                specular_scale: parts.wet_specular_scale,
                specular_power: parts.wet_specular_power,
                specular_min: parts.wet_specular_min,
                environment_scale: parts.wet_environment_scale,
                fresnel_power: parts.wet_fresnel_power,
                metalness: parts.wet_metalness,
            },
            special,
            palette_scale: parts.palette_scale,
        }
    }
}

/// Constants for one shader. Each shader says itself where it has which, and leaves out what it does not use.
struct Constants<'a> {
    places: &'a [u8; 32],
    values: Vec<f32>,
}

impl<'a> Constants<'a> {
    fn new(shader: &'a Shader, buffer: usize) -> Self {
        Self { places: &shader.constants, values: vec![0.0; usize::from(shader.buffers[buffer]) * 4] }
    }

    fn set(&mut self, constant: usize, values: &[f32]) {
        const UNUSED: u8 = 0xff;
        let place = self.places[constant];
        if place != UNUSED {
            let place = usize::from(place);
            self.values[place..place + values.len()].copy_from_slice(values);
        }
    }

    fn set_matrix(&mut self, constant: usize, matrix: Mat4) {
        self.set(constant, rows(matrix).map(|row| row.to_array()).as_flattened());
    }
}

/// Which of a shader's buffers a constant is in.
mod buffer {
    pub const MATERIAL: usize = 1;
    pub const GEOMETRY: usize = 2;
}

/// The constants of a shader for corners that depend on the material.
pub fn vertex_material(shader: &Shader, look: &Look) -> Vec<f32> {
    const TEXTURE_TRANSFORM: usize = 5;
    let mut constants = Constants::new(shader, buffer::MATERIAL);
    constants.set(TEXTURE_TRANSFORM, &[look.uv_offset.x, look.uv_offset.y, look.uv_scale.x, look.uv_scale.y]);
    constants.values
}

/// The constants of a shader for corners that depend on where the object is, and was in the last frame.
pub fn vertex_geometry(shader: &Shader, now: &Transform, before: &Transform) -> Vec<f32> {
    const WORLD: usize = 1;
    const PREVIOUS_WORLD: usize = 2;
    let mut constants = Constants::new(shader, buffer::GEOMETRY);
    constants.set_matrix(WORLD, matrix(now));
    constants.set_matrix(PREVIOUS_WORLD, matrix(before));
    constants.values
}

fn matrix(transform: &Transform) -> Mat4 {
    let turned = transform.rotation * transform.scale;
    let [x, y, z] = [turned.x_axis, turned.y_axis, turned.z_axis].map(|axis| axis.extend(0.0));
    Mat4::from_cols(x, y, z, transform.translation.extend(1.0))
}

/// The constants of a shader for pixels. When it rains, all surfaces reflect.
pub fn pixel_geometry(shader: &Shader, technique: Technique, look: &Look, world_is_wet: bool) -> Vec<f32> {
    const LIGHTING: usize = 1;
    const EMISSIVE: usize = 2;
    const BLENDING: usize = 3;
    const TINT: usize = 4;
    const WET_LIGHTING: usize = 7;
    const WETNESS: usize = 8;
    const WET_ENVIRONMENT: usize = 9;
    const FADING: usize = 17;
    const ENVIRONMENT: usize = 20;

    let Look { features, wetness: wet, .. } = look;
    let mut constants = Constants::new(shader, buffer::GEOMETRY);
    let specular_scale = if features.contains(Features::SPECULAR) { look.specular_scale } else { 0.0 };
    constants.set(LIGHTING, &[look.smoothness, specular_scale, look.back_light_power, look.subsurface_rolloff]);
    constants.set(EMISSIVE, &linear(look.emissive).to_array());
    if look.blends || technique.contains(Technique::ALPHA_TEST) {
        constants.set(EMISSIVE, &linear(look.emissive).extend(threshold(look.alpha_threshold)).to_array());
    }
    if technique.contains(Technique::MASK) {
        let pattern = if features.contains(Features::INVERTED_FADE) { -1.0 } else { 1.0 };
        constants.set(FADING, &[0.0, pattern, look.fade, 0.0]);
    }
    if technique.contains(Technique::BLEND) {
        constants.set(BLENDING, &[look.fade, f32::from(look.blends)]);
    }
    if technique.contains(Technique::SKIN_TINT) {
        let tint = match look.special {
            Special::Skin(tint) => linear(tint.truncate()).extend(tint.w),
            _ => Vec4::W,
        };
        constants.set(TINT, &tint.to_array());
    } else if technique.contains(Technique::PALETTE) {
        constants.set(TINT, &[look.palette_scale]);
    }
    constants.set(WET_LIGHTING, &[wet.specular_power, wet.specular_scale]);
    constants.set(WETNESS, &[wet.specular_scale, wet.specular_power, wet.specular_min, wet.metalness]);
    if let Special::Environment(environment) = look.special {
        // These take the place of the first two.
        let screen_space = [environment.screen_space, environment.wet_screen_space];
        constants.set(WETNESS, &screen_space.map(f32::from));
    }
    constants.set(WET_ENVIRONMENT, &[wet.environment_scale, wet.fresnel_power, wet.metalness, 0.0]);
    let environment = match look.special {
        Special::Environment(environment) => Some(environment.scale),
        _ => None,
    };
    if environment.is_some() || world_is_wet {
        let is_on = f32::from(environment.is_some());
        constants.set(ENVIRONMENT, &[0.0, is_on, environment.unwrap_or(0.0), wet.environment_scale]);
    }
    constants.values
}

/// Shaders keep what is at least this solid. The threshold itself is left out.
fn threshold(alpha: u8) -> f32 {
    const STEP: f32 = 1.0 / 255.0;
    /// The game raises this one further. Why is not known.
    const SPECIAL: u8 = 4;
    let threshold = f32::from(alpha) * STEP + STEP;
    if alpha == SPECIAL { threshold + STEP } else { threshold }
}
