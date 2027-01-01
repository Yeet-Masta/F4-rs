use bitflags::bitflags;

use super::Look;
use crate::Features;

bitflags! {
    /// What an effect needs of its shaders.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Technique: u32 {
        /// Its corners have colors.
        const VERTEX_COLORS = 1 << 0;
        /// It moves with bones.
        const SKINNED = 1 << 1;
        /// It has a texture.
        const TEXTURE = 1 << 2;
        /// Its texture has frames, of which each particle shows one.
        const FRAMES = 1 << 3;
        /// How solid it is depends on the angle.
        const FALLOFF = 1 << 4;
        /// It adds its color to what is behind it.
        const ADDITIVE = 1 << 5;
        /// It multiplies what is behind it.
        const MULTIPLIED = 1 << 6;
        /// It is made of particles.
        const PARTICLES = 1 << 7;
        /// Lights fall on it.
        const LIGHTING = 1 << 10;
        /// Its texture is projected.
        const PROJECTED_TEXTURE = 1 << 11;
        /// It fades where it is close to what is behind it.
        const SOFT = 1 << 12;
        /// Its color is from a palette.
        const PALETTE_COLOR = 1 << 13;
        /// How solid it is comes from a palette.
        const PALETTE_ALPHA = 1 << 14;
        /// It multiplies what is behind it where it is solid.
        const MULTIPLIED_BY_ALPHA = 1 << 16;
        /// It always turns to the camera.
        const BILLBOARD = 1 << 18;
        /// It reflects its environment.
        const ENVIRONMENT = 1 << 19;
        /// It is a screen of a device.
        const SCREEN = 1 << 20;
        /// Its color depends on the angle.
        const COLOR_FALLOFF = 1 << 21;
        /// It is made of particles that reflect light, and textures say where they do and where they face.
        const REFLECTING_PARTICLES = 1 << 22;
        /// It needs to know where its surface faces.
        const NORMALS = 1 << 23;
        /// It reflects like an eye.
        const EYE_REFLECTION = 1 << 26;
        /// It is on the surface of something else.
        const DECAL = 1 << 28;
    }
}

impl Technique {
    /// Finds what an effect needs.
    pub fn new(look: &Look) -> Self {
        const ONE: u32 = 0;
        const SOURCE_COLOR: u32 = 2;
        const DESTINATION_COLOR: u32 = 4;
        const ONE_MINUS_SOURCE_ALPHA: u32 = 7;

        let has = |feature| look.features.contains(feature);
        let factors = look.blend.map(|blend| (blend.source, blend.destination));
        let by_alpha = factors == Some((DESTINATION_COLOR, ONE_MINUS_SOURCE_ALPHA));
        let multiplies =
            factors.is_some_and(|(source, destination)| source == DESTINATION_COLOR || destination == SOURCE_COLOR);
        let is_screen = has(Features::PIPBOY_SCREEN) && !has(Features::WIND) || has(Features::MENU_SCREEN);
        let is_particles = look.sprites.is_some();
        let has_frames = look.sprites.as_ref().is_some_and(|sprites| !sprites.frames.is_empty());
        // Particles always face the camera.
        let [falloff, color_falloff] =
            [Features::FALLOFF, Features::COLOR_FALLOFF].map(|falloff| !is_particles && has(falloff));
        let needs_normals = falloff || color_falloff || has(Features::PROJECTED_TEXTURE) || has(Features::ENVIRONMENT);
        let mut technique = Self::empty();
        for (part, is_on) in [
            (Self::VERTEX_COLORS, has(Features::VERTEX_COLORS)),
            (Self::SKINNED, has(Features::SKINNED)),
            (Self::TEXTURE, look.has_texture),
            (Self::FRAMES, has_frames && look.has_texture),
            (Self::FALLOFF, falloff),
            (Self::ADDITIVE, factors.is_some_and(|(_, destination)| destination == ONE)),
            (Self::MULTIPLIED, multiplies && !by_alpha),
            (Self::PARTICLES, is_particles),
            (Self::LIGHTING, has(Features::EFFECT_LIGHTING)),
            (Self::PROJECTED_TEXTURE, has(Features::PROJECTED_TEXTURE)),
            (Self::SOFT, has(Features::SOFT)),
            (Self::PALETTE_COLOR, has(Features::PALETTE_COLOR) && look.has_palette),
            (Self::PALETTE_ALPHA, has(Features::PALETTE_ALPHA) && look.has_palette),
            (Self::MULTIPLIED_BY_ALPHA, by_alpha),
            (Self::BILLBOARD, has(Features::GRASS_BILLBOARD)),
            (Self::ENVIRONMENT, has(Features::ENVIRONMENT)),
            (Self::SCREEN, is_screen),
            (Self::COLOR_FALLOFF, color_falloff),
            (Self::REFLECTING_PARTICLES, is_particles && look.has_reflection_textures),
            (Self::NORMALS, needs_normals),
            (Self::EYE_REFLECTION, has(Features::EYE_REFLECTION)),
            (Self::DECAL, has(Features::DECAL) || has(Features::DYNAMIC_DECAL)),
        ] {
            technique.set(part, is_on);
        }
        technique
    }

    /// The numbers of the shaders for corners and pixels.
    pub fn shaders(self) -> [u32; 2] {
        const ONLY_FOR_PIXELS: u32 = 0x4800_e000;
        const ONLY_FOR_CORNERS: u32 = 0x2004_0000;
        /// Effects that cover a whole body, which are not here yet.
        const MEMBRANE: u32 = 1 << 9;
        let mut pixel = self.bits() & !ONLY_FOR_CORNERS;
        if pixel & MEMBRANE == 0 {
            pixel &= !Self::SKINNED.bits();
        }
        [self.bits() & !ONLY_FOR_PIXELS, pixel]
    }
}
