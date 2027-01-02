//! Changes of looks that nothing in the game needs, but plugins may.

use glam::Vec3;

use super::{Feature, LightingShader, WaterShader};

/// What water can show. Bits of [`WaterShader::water_flags`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaterParts {
    /// It reflects what is above it.
    pub reflections: bool,
    /// It bends what is below it.
    pub refractions: bool,
    /// It looks deeper where it is deep.
    pub depth: bool,
    /// Its corners say where they are in its texture.
    pub corner_textures: bool,
    /// The alpha of its corners says how deep it is.
    pub corner_depth: bool,
}

impl WaterShader {
    /// Sets what it shows. All other flags stay.
    pub fn show(&mut self, parts: WaterParts) {
        let WaterParts { reflections, refractions, depth, corner_textures, corner_depth } = parts;
        let bits = [
            (reflections, 1 << 6),
            (refractions, 1 << 7),
            (depth, 1 << 2),
            (corner_textures, 1 << 8),
            (corner_depth, 1 << 9),
        ];
        for (is_shown, bit) in bits {
            self.water_flags = if is_shown { self.water_flags | bit } else { self.water_flags & !bit };
        }
    }
}

impl LightingShader {
    /// Gives hair another color. All other surfaces stay as they are.
    pub fn dye(&mut self, new: Vec3) {
        if let Feature::Hair(color) = &mut self.feature {
            *color = new;
        }
    }
}
