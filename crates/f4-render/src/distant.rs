//! What is beyond the loaded cells: simpler land and buildings.

use f4_core::settings::settings;
use f4_formats::{
    nif::material::{Alpha, LightingShader},
    shader::Shader,
};
use glam::{Vec2, Vec3};

use crate::{
    Features,
    resources::{Constants, group},
    surface::{Look, Special},
};

settings! {
    /// How distant land reflects light. Its files do not say it.
    pub struct Shine {
        /// How smooth it is.
        smoothness: f32 = Ini("fLODLandSpecPower:TerrainManager", 0.22),
        /// Strength of reflections.
        specular_scale: f32 = Ini("fLODLandSpecScale:TerrainManager", 0.06),
    }
}

/// What all distant land needs in a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Surroundings {
    /// The south-western and the north-eastern corner of the loaded cells, if there are any. Distant land sinks there, so
    /// that it is below the real one.
    pub loaded: Option<[Vec2; 2]>,
    /// Where the camera is.
    pub camera: Vec3,
    /// How land reflects light.
    pub shine: Shine,
}

impl Surroundings {
    /// The constants for a shader for corners that are the same for all land.
    pub fn of_corners(&self, shader: &Shader<'_>) -> Vec<f32> {
        const LOADED: usize = 6;
        /// Land at the edge stays where it is, so that there is no gap.
        const EDGE: f32 = 15.0;
        let [low, high] = self.loaded.unwrap_or_default();
        let half_size = (high - low) / 2.0;
        let middle = low + half_size - self.camera.truncate();
        let mut constants = Constants::new(shader, group::TECHNIQUE);
        constants.set(LOADED, &[middle.x, middle.y, half_size.x - EDGE, half_size.y - EDGE]);
        constants.values
    }

    /// The constants for a shader for pixels that are the same for all land. It finds its place in the textures that
    /// repeat by the place in the world.
    pub fn of_pixels(&self, shader: &Shader<'_>) -> Vec<f32> {
        const SHINE: usize = 18;
        const WETNESS: usize = 6;
        let Shine { smoothness, specular_scale } = self.shine;
        let mut constants = Constants::new(shader, group::TECHNIQUE);
        constants.set(SHINE, &[smoothness, specular_scale, self.camera.x, self.camera.y]);
        // The world gets wet only with the weather.
        constants.set(WETNESS, &[0.0]);
        constants.values
    }
}

/// How a mesh of something distant looks. These have no material files, and say it all themselves.
pub fn look(shader: &LightingShader, alpha: Option<&Alpha>, shine: &Shine) -> Look {
    let surface = &shader.surface;
    let features = Features::from_bits_retain(surface.shader.flags);
    let is_land = features.contains(Features::DISTANT_LAND);
    let (smoothness, specular_scale) =
        if is_land { (shine.smoothness, shine.specular_scale) } else { (surface.smoothness, surface.specular_scale) };
    Look {
        features,
        uv_offset: surface.shader.uv_offset,
        uv_scale: surface.shader.uv_scale,
        alpha: surface.alpha,
        blend: None,
        alpha_threshold: alpha.map_or(0, |alpha| alpha.threshold),
        emissive: surface.emissive_color * surface.emissive_scale,
        smoothness,
        specular_scale,
        back_light_power: shader.back_light_power.unwrap_or(0.0),
        subsurface_rolloff: surface.subsurface_rolloff,
        wetness: shader.wetness,
        special: Special::Nothing,
        palette_scale: shader.palette_scale,
    }
}
