use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Effect, Falloff},
    nif::{
        material::{Alpha, EffectShader},
        shape::{VertexLayout, VertexPart},
    },
    shader::Shader,
};
use glam::{Vec2, Vec3};

use super::{Sprites, Technique};
use crate::{
    Features, View,
    frame::linear,
    light::Lights,
    resources::{Constants, group},
    surface::{matrix, threshold},
};

/// How an effect looks, without its textures.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// What it has and does.
    pub features: Features,
    /// Whether it has a texture for its color.
    pub has_texture: bool,
    /// Whether it has a palette.
    pub has_palette: bool,
    /// Whether it has textures for where it reflects and for where it faces.
    pub has_reflection_textures: bool,
    /// Moves the texture.
    pub uv_offset: Vec2,
    /// Stretches the texture.
    pub uv_scale: Vec2,
    /// Its color, as screens show it.
    pub color: Vec3,
    /// Factor for the color.
    pub color_scale: f32,
    /// How solid it is.
    pub alpha: f32,
    /// How visible it is from the distance of the camera, from 0 to 1.
    pub fade: f32,
    /// How it is mixed with what is behind it, if it is.
    pub blend: Option<Blend>,
    /// Pixels that are less solid than this are left out.
    pub alpha_threshold: Option<u8>,
    /// How it depends on the angle.
    pub falloff: Falloff,
    /// How much lights change its color. 255 is all.
    pub lighting_influence: u8,
    /// How far behind it things must be for it to be fully visible.
    pub soft_depth: f32,
    /// Strength of its reflections.
    pub environment_scale: f32,
    /// What its particles have in common, if it is made of some.
    pub sprites: Option<Sprites>,
}

impl Look {
    /// The look of an effect whose mesh has these features and gets this material.
    pub fn new(features: Features, effect: &Effect) -> Self {
        let Effect { common, parts } = effect;
        // Two files have 1.5 here. All is the most.
        let lighting_influence = (parts.lighting_influence * 255.0) as u8;
        let mut features = features.with_effect(effect);
        // Nothing would change then.
        if lighting_influence == 0 {
            features -= Features::EFFECT_LIGHTING;
        }
        Self {
            features,
            has_texture: !parts.base_texture.0.is_empty(),
            has_palette: !parts.palette_texture.0.is_empty(),
            has_reflection_textures: !parts.environment_mask_texture.0.is_empty() && !parts.normal_texture.0.is_empty(),
            uv_offset: common.uv_offset,
            uv_scale: common.uv_scale,
            color: parts.color,
            color_scale: parts.color_scale,
            alpha: common.alpha,
            fade: 1.0,
            blend: common.blend,
            alpha_threshold: common.alpha_test.then_some(common.alpha_threshold),
            falloff: parts.falloff_range,
            lighting_influence,
            soft_depth: parts.soft_depth,
            environment_scale: if common.refraction { common.refraction_power } else { common.environment_scale },
            sprites: None,
        }
    }

    /// The look of an effect that has no material file, but only what its mesh says.
    pub fn of_mesh(shader: &EffectShader, alpha: Option<&Alpha>) -> Self {
        const BLENDS: u16 = 1 << 0;
        const HAS_THRESHOLD: u16 = 1 << 9;
        /// Factors for mixing have four bits each.
        const FACTOR: u32 = 0xf;
        let [start, stop, start_alpha, stop_alpha] = shader.falloff.to_array();
        let flag = |alpha: &&Alpha, flag| alpha.flags & flag != 0;
        let factor = |alpha: &Alpha, place: u32| u32::from(alpha.flags) >> place & FACTOR;
        Self {
            features: Features::from_bits_retain(shader.shader.flags),
            has_texture: !shader.texture.0.is_empty(),
            has_palette: !shader.palette_texture.0.is_empty(),
            has_reflection_textures: !shader.environment_mask_texture.0.is_empty()
                && !shader.normal_texture.0.is_empty(),
            uv_offset: shader.shader.uv_offset,
            uv_scale: shader.shader.uv_scale,
            color: shader.color.truncate(),
            color_scale: shader.color_scale,
            alpha: shader.color.w,
            fade: 1.0,
            blend: alpha
                .filter(|alpha| flag(alpha, BLENDS))
                .map(|alpha| Blend { source: factor(alpha, 1), destination: factor(alpha, 5) }),
            alpha_threshold: alpha.filter(|alpha| flag(alpha, HAS_THRESHOLD)).map(|alpha| alpha.threshold),
            falloff: Falloff { start, stop, start_alpha, stop_alpha },
            // Unlike in material files, 0 stands for the usual.
            lighting_influence: if shader.lighting_influence == 0 { u8::MAX } else { shader.lighting_influence },
            soft_depth: shader.soft_falloff_depth,
            environment_scale: shader.environment_scale,
            sprites: None,
        }
    }

    /// The same for a shape whose vertices have this layout.
    #[must_use]
    pub fn with_layout(mut self, layout: VertexLayout, has_bones: bool) -> Self {
        // The game takes colors that are the first part of a vertex for missing.
        let has_colors = layout.offset(VertexPart::Color).is_some_and(|offset| offset != 0);
        self.features.set(Features::VERTEX_COLORS, has_colors);
        self.features.set(Features::SKINNED, has_bones);
        self
    }

    /// The same for particles.
    #[must_use]
    pub fn with_sprites(self, sprites: Sprites) -> Self {
        // Each has a color of its own, and none reflects an environment.
        let features = (self.features | Features::VERTEX_COLORS) - Features::ENVIRONMENT;
        Self { features, sprites: Some(sprites), ..self }
    }

    /// Whether it must be drawn after all that is behind it.
    pub fn is_see_through(&self) -> bool {
        let depends_on_angle = Features::FALLOFF | Features::COLOR_FALLOFF;
        self.sprites.is_some()
            || self.blend.is_some()
            || self.alpha * self.fade < 1.0
            || self.features.intersects(depends_on_angle)
    }
}

/// The constants of a shader for pixels that depend on the technique alone.
pub fn technique(shader: &Shader, view: &View) -> Vec<f32> {
    const DEPTHS: usize = 17;
    let mut constants = Constants::new(shader, group::TECHNIQUE);
    let [near, far] = view.depths;
    constants.set(DEPTHS, &[0.0, near, far - near]);
    constants.values
}

/// The constants of the shaders for corners and pixels that depend on the material.
pub fn material([vertex, pixel]: [&Shader; 2], technique: Technique, look: &Look, view: &View) -> [Vec<f32>; 2] {
    const FALLOFF: usize = 5;
    const SOFT_DEPTH: usize = 6;
    const TEXTURE_TRANSFORM: usize = 7;
    const COLOR: usize = 18;
    const COLOR_SCALE: usize = 19;
    const LIGHTING: usize = 20;
    const ENVIRONMENT: usize = 21;

    let mut of_corners = Constants::new(vertex, group::MATERIAL);
    let mut of_pixels = Constants::new(pixel, group::MATERIAL);
    if technique.contains(Technique::TEXTURE) {
        let Look { uv_offset: offset, uv_scale: scale, .. } = look;
        of_corners.set(TEXTURE_TRANSFORM, &[offset.x, offset.y, scale.x, scale.y]);
    }
    let has_palette = technique.contains(Technique::PALETTE_COLOR);
    // With a palette, the scale is for the colors in it.
    let color = if has_palette { look.color } else { look.color * look.color_scale };
    of_pixels.set(COLOR, &linear(color).extend(look.alpha).to_array());
    if has_palette {
        of_pixels.set(COLOR_SCALE, &[look.color_scale]);
    }
    of_pixels.set(LIGHTING, &[f32::from(look.lighting_influence) / 255.0]);
    if technique.contains(Technique::SOFT) {
        let [near, far] = view.depths;
        of_pixels.set(LIGHTING, &[f32::from(look.lighting_influence) / 255.0, near * far / look.soft_depth]);
        of_corners.set(SOFT_DEPTH, &[look.soft_depth]);
    }
    if technique.intersects(Technique::FALLOFF | Technique::COLOR_FALLOFF) {
        let Falloff { start, stop, start_alpha, stop_alpha } = look.falloff;
        of_corners.set(FALLOFF, &[start, stop, start_alpha, stop_alpha]);
    }
    if technique.intersects(Technique::ENVIRONMENT | Technique::REFLECTING_PARTICLES) {
        of_pixels.set(ENVIRONMENT, &[look.environment_scale]);
    }
    [of_corners.values, of_pixels.values]
}

/// The constants of a shader for corners that depend on where the effect is.
pub fn vertex_geometry(shader: &Shader, technique: Technique, place: &Transform, view: &View) -> Vec<f32> {
    const PLACE_IN_PICTURE: usize = 0;
    const WORLD: usize = 1;
    const EYE: usize = 4;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    let from_camera = matrix(&Transform { translation: place.translation - view.position, ..*place });
    let has_bones = technique.contains(Technique::SKINNED);
    if !has_bones {
        constants.set_matrix(PLACE_IN_PICTURE, view.combined() * from_camera);
    }
    let reflects = technique.contains(Technique::ENVIRONMENT);
    if reflects || !has_bones && technique.intersects(Technique::FALLOFF | Technique::COLOR_FALLOFF) {
        constants.set_matrix(WORLD, from_camera);
    }
    if reflects {
        // Bones have places relative to the camera.
        let eye = if has_bones { Vec3::ZERO } else { place.inverse().point(view.position) };
        constants.set(EYE, &eye.extend(1.0).to_array());
    }
    constants.values
}

/// The constants of a shader for pixels that depend on the effect and the lamps that shine on it.
pub fn pixel_geometry(
    shader: &Shader,
    technique: Technique,
    look: &Look,
    place: &Transform,
    view: &View,
    lights: &Lights,
) -> Vec<f32> {
    const COLOR: usize = 0;
    const ALPHA_TEST: usize = 1;
    /// The three coordinates of the places of lamps.
    const LAMP_PLACES: [usize; 3] = [4, 5, 6];
    /// What is added for beams, which lamps do not have yet.
    const BEAM_SCALE: usize = 10;
    const LAMP_RADIUS: usize = 12;
    const LAMP_COLORS: [usize; 3] = [13, 14, 15];
    const SUN_COLOR: usize = 16;
    const LAMPS: usize = 4;

    let mut constants = Constants::new(shader, group::GEOMETRY);
    constants.set(COLOR, &[1.0, 1.0, 1.0, look.alpha * look.fade]);
    constants.set(ALPHA_TEST, &[look.alpha_threshold.map_or(0.0, threshold), 1.0]);
    if technique.contains(Technique::LIGHTING) {
        let sun = &lights.sun;
        constants.set(SUN_COLOR, &(linear(sun.effect_color) * sun.strength * sun.image_strength).to_array());
        let mut values = [[0.0; LAMPS]; 7];
        let to_effect = place.inverse();
        for (number, lamp) in lights.lamps.iter().take(LAMPS).enumerate() {
            // Bones have corners relative to the camera, and other effects relative to themselves.
            let (position, radius) = if technique.contains(Technique::SKINNED) {
                (lamp.position - view.position, lamp.radius)
            } else {
                (to_effect.point(lamp.position), lamp.radius / place.scale)
            };
            let color = linear(lamp.color) * lamp.strength * lamp.fade;
            let of_lamp = [position.x, position.y, position.z, 1.0 / radius, color.x, color.y, color.z];
            for (values, value) in values.iter_mut().zip(of_lamp) {
                values[number] = value;
            }
        }
        let [x, y, z, radius, red, green, blue] = values;
        for (constant, values) in LAMP_PLACES.into_iter().zip([x, y, z]) {
            constants.set(constant, &values);
        }
        constants.set(LAMP_RADIUS, &radius);
        for (constant, values) in LAMP_COLORS.into_iter().zip([red, green, blue]) {
            constants.set(constant, &values);
        }
        let count = lights.lamps.len().min(LAMPS);
        let beams: [f32; LAMPS] = std::array::from_fn(|number| if number < count { 0.0 } else { 0.001 });
        constants.set(BEAM_SCALE, &beams);
    }
    constants.values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_change_all_of_a_color_at_most() {
        // The original has 126 for the third and 128 for the last one.
        for (influence, expected) in [(0.0, 0), (0.5, 127), (1.5, 255), (-0.5, 0)] {
            let mut effect = Effect::read(b"{}").unwrap();
            effect.parts.lighting_influence = influence;
            assert_eq!(Look::new(Features::empty(), &effect).lighting_influence, expected, "{influence}");
        }
    }

    #[test]
    fn colors_at_the_start_of_a_vertex_are_none() {
        const COLOR: u32 = VertexPart::Color as u32;
        const HAS_COLOR: u64 = 1 << (44 + COLOR);
        let has_colors = |bits| {
            let look = Look::new(Features::VERTEX_COLORS, &Effect::read(b"{}").unwrap());
            look.with_layout(VertexLayout { bits }, false).features.contains(Features::VERTEX_COLORS)
        };
        let at_word = |word: u64| HAS_COLOR | word << (4 + COLOR * 4);
        assert_eq!([0, at_word(0), at_word(2)].map(has_colors), [false, false, true]);
    }
}
