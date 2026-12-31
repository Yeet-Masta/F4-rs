//! What a surface has and does, as far as it decides how to draw it.

use bitflags::bitflags;
use f4_formats::{
    material::{Common, Effect, Surface},
    nif::shape::{VertexLayout, VertexPart},
};
use glam::Vec3;

bitflags! {
    /// What a surface has and does. Meshes store these as one number.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Features: u64 {
        /// It reflects lights.
        const SPECULAR = 1 << 0;
        /// It moves with bones.
        const SKINNED = 1 << 1;
        /// It bends what is behind it for a while, because of an effect.
        const TEMPORARY_REFRACTION = 1 << 2;
        /// Its corners say how solid it is.
        const VERTEX_ALPHA = 1 << 3;
        /// Its color comes from a palette.
        const PALETTE_COLOR = 1 << 4;
        /// How solid it is comes from a palette.
        const PALETTE_ALPHA = 1 << 5;
        /// It fades with the angle one looks from.
        const FALLOFF = 1 << 6;
        /// It reflects its environment.
        const ENVIRONMENT = 1 << 7;
        /// Its color fades with the angle one looks from.
        const COLOR_FALLOFF = 1 << 8;
        /// It casts shadows.
        const CAST_SHADOWS = 1 << 9;
        /// It is a face.
        const FACE = 1 << 10;
        /// Rectangles of the interface cut it off.
        const INTERFACE_MASK = 1 << 11;
        /// Its normals are those of the whole model instead of those of the surface.
        const MODEL_SPACE_NORMALS = 1 << 12;
        /// It does not bend what is behind it beyond its edges.
        const REFRACTION_CLAMP = 1 << 13;
        /// It is land, where several textures blend.
        const LANDSCAPE = 1 << 14;
        /// It bends what is behind it.
        const REFRACTION = 1 << 15;
        /// How much it bends what is behind it fades with the angle.
        const REFRACTION_FALLOFF = 1 << 16;
        /// It is an eye with reflections.
        const EYE_REFLECTION = 1 << 17;
        /// It is hair in the color of a person's hair.
        const HAIR = 1 << 18;
        /// It fades by leaving out more and more pixels.
        const DISSOLVE_FADE = 1 << 19;
        /// The local map does not show it before it is found.
        const HIDE_SECRET = 1 << 20;
        /// It is skin in the color of a person's skin.
        const SKIN_TINT = 1 << 21;
        /// It has its own light.
        const OWN_LIGHT = 1 << 22;
        /// A texture falls on it from above, like snow.
        const PROJECTED_TEXTURE = 1 << 23;
        /// It has several textures.
        const MULTIPLE_TEXTURES = 1 << 24;
        /// The graphics card splits its triangles.
        const TESSELLATE = 1 << 25;
        /// It lies on another surface.
        const DECAL = 1 << 26;
        /// It lies on another surface and came there during the game.
        const DYNAMIC_DECAL = 1 << 27;
        /// The light that follows people falls on it.
        const CHARACTER_LIGHT = 1 << 28;
        /// The weather or a region decides the color of its light.
        const EXTERNAL_LIGHT = 1 << 29;
        /// It fades where it is close to what is behind it.
        const SOFT = 1 << 30;
        /// What is in front of it hides it.
        const DEPTH_TEST = 1 << 31;
        /// It hides what is behind it.
        const DEPTH_WRITE = 1 << 32;
        /// It is land that is far away.
        const DISTANT_LAND = 1 << 33;
        /// It is an object that is far away.
        const DISTANT_OBJECT = 1 << 34;
        /// It does not fade with the distance.
        const NO_FADE = 1 << 35;
        /// One sees it from behind.
        const TWO_SIDED = 1 << 36;
        /// Its corners have colors.
        const VERTEX_COLORS = 1 << 37;
        /// A texture says where it has its own light.
        const GLOW_MAP = 1 << 38;
        /// It has moved.
        const TRANSFORM_CHANGED = 1 << 39;
        /// It is the flesh where a limb is missing.
        const MEAT_CUFF = 1 << 40;
        /// It has a color on top of its texture.
        const TINT = 1 << 41;
        /// Grass: light is computed for corners only.
        const GRASS_VERTEX_LIGHTING = 1 << 42;
        /// Grass: it has the same size in all directions.
        const GRASS_UNIFORM_SCALE = 1 << 43;
        /// Grass: it stands at a right angle to the ground.
        const GRASS_FIT_SLOPE = 1 << 44;
        /// Grass: it always faces the viewer.
        const GRASS_BILLBOARD = 1 << 45;
        /// It is land that blends with land that is far away.
        const DISTANT_LAND_BLEND = 1 << 46;
        /// It is a body that can lose limbs.
        const DISMEMBERMENT = 1 << 47;
        /// Only the edges of its triangles are drawn.
        const WIREFRAME = 1 << 48;
        /// It is blood on a weapon.
        const WEAPON_BLOOD = 1 << 49;
        /// The local map does not show it.
        const HIDE_ON_LOCAL_MAP = 1 << 50;
        /// Its colors are already multiplied by how solid it is.
        const PREMULTIPLIED_ALPHA = 1 << 51;
        /// V.A.T.S. aims at it.
        const VATS_TARGET = 1 << 52;
        /// Its reflections are longer in one direction, like those of brushed metal.
        const ANISOTROPIC = 1 << 53;
        /// How solid it is depends on its reflections.
        const SKEW_SPECULAR_ALPHA = 1 << 54;
        /// It is a screen with a menu.
        const MENU_SCREEN = 1 << 55;
        /// It has layers below its surface.
        const LAYERS = 1 << 56;
        /// Pixels that are not solid enough are left out.
        const ALPHA_TEST = 1 << 57;
        /// It fades in the pixels where others do not.
        const INVERTED_FADE = 1 << 58;
        /// V.A.T.S. aims at it, and all of it is highlighted.
        const VATS_TARGET_WHOLE = 1 << 59;
        /// It is the screen of the Pip-Boy.
        const PIPBOY_SCREEN = 1 << 60;
        /// It moves in the wind like a tree.
        const WIND = 1 << 61;
        /// Lights fall on this effect.
        const EFFECT_LIGHTING = 1 << 62;
        /// It bends what is behind it and also hides it.
        const REFRACTION_WRITES_DEPTH = 1 << 63;
    }
}

impl Features {
    /// What a material decides itself. All else is as the mesh says.
    const OF_MATERIALS: Self = Self::SPECULAR
        .union(Self::PALETTE_COLOR)
        .union(Self::PALETTE_ALPHA)
        .union(Self::FALLOFF)
        .union(Self::ENVIRONMENT)
        .union(Self::COLOR_FALLOFF)
        .union(Self::CAST_SHADOWS)
        .union(Self::FACE)
        .union(Self::MODEL_SPACE_NORMALS)
        .union(Self::REFRACTION)
        .union(Self::REFRACTION_FALLOFF)
        .union(Self::HAIR)
        .union(Self::DISSOLVE_FADE)
        .union(Self::HIDE_SECRET)
        .union(Self::SKIN_TINT)
        .union(Self::TESSELLATE)
        .union(Self::DECAL)
        .union(Self::DYNAMIC_DECAL)
        .union(Self::EXTERNAL_LIGHT)
        .union(Self::SOFT)
        .union(Self::DEPTH_TEST)
        .union(Self::DEPTH_WRITE)
        .union(Self::NO_FADE)
        .union(Self::TWO_SIDED)
        .union(Self::GLOW_MAP)
        .union(Self::DISMEMBERMENT)
        .union(Self::WEAPON_BLOOD)
        .union(Self::ANISOTROPIC)
        .union(Self::SKEW_SPECULAR_ALPHA)
        .union(Self::LAYERS)
        .union(Self::WIND)
        .union(Self::EFFECT_LIGHTING);

    /// The features of a mesh whose look is replaced by that of a material file.
    #[must_use]
    pub fn with_surface(self, surface: &Surface) -> Self {
        let parts = &surface.parts;
        self.replace_with(
            &surface.common,
            &[
                (Self::SPECULAR, parts.specular),
                (Self::ANISOTROPIC, parts.anisotropic),
                (Self::MODEL_SPACE_NORMALS, parts.model_space_normals),
                (Self::EXTERNAL_LIGHT, parts.external_emittance),
                (Self::HIDE_SECRET, parts.hide_secret),
                (Self::CAST_SHADOWS, parts.cast_shadows),
                (Self::DISSOLVE_FADE, parts.dissolve_fade),
                (Self::GLOW_MAP, parts.glow_map),
                (Self::HAIR, parts.hair),
                (Self::WIND, parts.tree),
                (Self::FACE, parts.face),
                (Self::SKIN_TINT, parts.skin_tint),
                (Self::TESSELLATE, parts.tessellate),
                (Self::SKEW_SPECULAR_ALPHA, parts.skew_specular_alpha),
            ],
        )
    }

    /// The features of an effect whose look is replaced by that of a material file.
    #[must_use]
    pub fn with_effect(self, effect: &Effect) -> Self {
        let parts = &effect.parts;
        self.replace_with(
            &effect.common,
            &[
                (Self::WEAPON_BLOOD, parts.blood),
                (Self::EFFECT_LIGHTING, parts.lighting),
                (Self::FALLOFF, parts.falloff),
                (Self::COLOR_FALLOFF, parts.color_falloff),
                (Self::PALETTE_ALPHA, parts.palette_alpha),
                (Self::SOFT, parts.soft),
            ],
        )
    }

    /// Leaves out what a surface cannot have. `reflection` is the color of its reflections with their strength.
    #[must_use]
    pub fn fit_to(mut self, layout: VertexLayout, has_bones: bool, reflection: Vec3) -> Self {
        // The game takes colors that are the first part of a vertex for missing.
        let has_colors = layout.offset(VertexPart::Color).is_some_and(|offset| offset != 0);
        self.set(Self::VERTEX_COLORS, has_colors);
        let impossible = [
            // Colors say how far wind moves a corner.
            (Self::WIND, !has_colors),
            (Self::EYE_REFLECTION, !has_bones),
            (Self::SPECULAR, reflection == Vec3::ZERO),
            (Self::GLOW_MAP, self.contains(Self::ENVIRONMENT)),
            (Self::MEAT_CUFF, true),
        ];
        for (feature, is_impossible) in impossible {
            if is_impossible {
                self -= feature;
            }
        }
        self
    }

    fn replace_with(self, common: &Common, others: &[(Self, bool)]) -> Self {
        let mut features = self - Self::OF_MATERIALS;
        let common = [
            (Self::DEPTH_WRITE, common.depth_write),
            (Self::DEPTH_TEST, common.depth_test),
            (Self::DECAL | Self::DYNAMIC_DECAL, common.decal),
            (Self::TWO_SIDED, common.two_sided),
            (Self::NO_FADE, common.decal_no_fade),
            (Self::REFRACTION, common.refraction),
            (Self::REFRACTION_FALLOFF, common.refraction_falloff),
            (Self::ENVIRONMENT, common.environment),
            (Self::PALETTE_COLOR, common.palette_color),
        ];
        for &(feature, is_on) in common.iter().chain(others) {
            features.set(feature, is_on);
        }
        features
    }
}
