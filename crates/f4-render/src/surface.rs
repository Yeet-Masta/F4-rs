//! The numbers that shaders of the geometry pass need for a surface.

use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Surface},
    nif::material::Wetness,
    shader::Shader,
};
use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::{
    Features,
    frame::linear,
    frame::rows,
    geometry_pass::Technique,
    resources::{Constants, group},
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
    /// How solid it is. The alpha of its texture counts too.
    pub alpha: f32,
    /// How it mixes with what is behind it, if it does.
    pub blend: Option<Blend>,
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
    /// It is land, and its other sorts of ground look like this when they are wet.
    Land([Wetness; 3]),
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
            // The game limits it only for what can neither blend nor have holes.
            alpha: if common.blend.is_some() || common.alpha_test { common.alpha } else { common.alpha.min(1.0) },
            blend: common.blend,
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

impl Look {
    /// The same while only an amount of it is there. What disappears leaves out the pixels that an equal amount of what
    /// appears in its place has.
    #[must_use]
    pub fn faded(&self, amount: f32, is_appearing: bool) -> Self {
        let mut look = Self { alpha: amount, ..self.clone() };
        look.features.set(Features::INVERTED_FADE, !is_appearing);
        look
    }

    /// How land looks. `grounds` are its sorts of ground when they are wet, the lowest first. -1 is for the game's usual
    /// numbers.
    pub fn land(grounds: [Wetness; 4]) -> Self {
        let [wetness, others @ ..] = grounds.map(|ground| {
            let or = |number, usual| if number == -1.0 { usual } else { number };
            Wetness {
                specular_scale: or(ground.specular_scale, 0.5),
                specular_power: or(ground.specular_power, 2.75),
                specular_min: or(ground.specular_min, 0.3),
                environment_scale: or(ground.environment_scale, 1.5),
                fresnel_power: or(ground.fresnel_power, 0.65),
                metalness: or(ground.metalness, 0.35),
            }
        });
        Self {
            features: Features::LANDSCAPE
                | Features::SPECULAR
                | Features::OWN_LIGHT
                | Features::DEPTH_TEST
                | Features::DEPTH_WRITE,
            uv_offset: Vec2::ZERO,
            uv_scale: Vec2::ONE,
            alpha: 1.0,
            blend: None,
            alpha_threshold: 0,
            emissive: Vec3::ZERO,
            smoothness: 1.0,
            specular_scale: 1.0,
            back_light_power: 0.0,
            subsurface_rolloff: 0.0,
            wetness,
            special: Special::Land(others),
            palette_scale: 1.0,
        }
    }
}

/// The constants of a shader for corners that depend on the material.
pub fn vertex_material(shader: &Shader, look: &Look) -> Vec<f32> {
    const TEXTURE_TRANSFORM: usize = 5;
    let mut constants = Constants::new(shader, group::MATERIAL);
    constants.set(TEXTURE_TRANSFORM, &[look.uv_offset.x, look.uv_offset.y, look.uv_scale.x, look.uv_scale.y]);
    constants.values
}

/// The constants of a shader for corners that depend on where the object is, and was in the last frame.
pub fn vertex_geometry(shader: &Shader, now: &Transform, before: &Transform) -> Vec<f32> {
    const WORLD: usize = 1;
    const PREVIOUS_WORLD: usize = 2;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    constants.set_matrix(WORLD, matrix(now));
    constants.set_matrix(PREVIOUS_WORLD, matrix(before));
    constants.values
}

/// The constants of a shader for corners for where bones have what they move.
pub fn bone_matrices(bones: &[Transform]) -> Vec<f32> {
    bones.iter().flat_map(|bone| rows(matrix(bone)).into_iter().take(3)).flat_map(|row| row.to_array()).collect()
}

pub(crate) fn matrix(transform: &Transform) -> Mat4 {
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
    /// For all sorts of ground but the lowest.
    const WET_GROUND: [usize; 3] = [10, 11, 12];
    const FADING: usize = 17;
    const ENVIRONMENT: usize = 20;

    let Look { features, wetness: wet, .. } = look;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    // Distant land shines whatever its features say.
    let shines = features.contains(Features::SPECULAR) || technique.contains(Technique::DISTANT_LAND);
    let specular_scale = if shines { look.specular_scale } else { 0.0 };
    constants.set(LIGHTING, &[look.smoothness, specular_scale, look.back_light_power, look.subsurface_rolloff]);
    constants.set(EMISSIVE, &linear(look.emissive).to_array());
    if look.blend.is_some() || technique.contains(Technique::ALPHA_TEST) {
        constants.set(EMISSIVE, &linear(look.emissive).extend(threshold(look.alpha_threshold)).to_array());
    }
    if technique.contains(Technique::MASK) {
        let pattern = if features.contains(Features::INVERTED_FADE) { -1.0 } else { 1.0 };
        constants.set(FADING, &[0.0, pattern, look.alpha, 0.0]);
    }
    if technique.contains(Technique::BLEND) {
        constants.set(BLENDING, &[look.alpha, f32::from(look.blend.is_some())]);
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
    let shine = |wet: &Wetness| [wet.specular_scale, wet.specular_power, wet.specular_min, wet.metalness];
    constants.set(WETNESS, &shine(wet));
    if let Special::Land(grounds) = &look.special {
        constants.set(WET_LIGHTING, &[-1.0; 2]);
        for (ground, wet) in WET_GROUND.into_iter().zip(grounds) {
            constants.set(ground, &shine(wet));
        }
    } else {
        constants.set(WET_LIGHTING, &[wet.specular_power, wet.specular_scale]);
    }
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
pub(crate) fn threshold(alpha: u8) -> f32 {
    const STEP: f32 = 1.0 / 255.0;
    /// The game raises this one further. Why is not known.
    const SPECIAL: u8 = 4;
    let threshold = f32::from(alpha) * STEP + STEP;
    if alpha == SPECIAL { threshold + STEP } else { threshold }
}
