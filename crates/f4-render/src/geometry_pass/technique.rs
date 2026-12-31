//! Which version of the shaders of the geometry pass fits a surface.

use bitflags::bitflags;
use f4_formats::material::Blend;

use crate::Features;

bitflags! {
    /// Which version of the pass's shaders fits a surface. The game has compiled one for each combination that it needs.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Technique: u32 {
        /// Corners have colors.
        const VERTEX_COLORS = 1 << 0;
        /// It has textures.
        const TEXTURE = 1 << 1;
        /// It moves with bones.
        const SKINNED = 1 << 2;
        /// Corners have normals.
        const NORMALS = 1 << 3;
        /// Corners have tangents.
        const TANGENTS = 1 << 4;
        /// Land, where several textures blend.
        const LANDSCAPE = 1 << 5;
        /// Corners have the data that eyes and faces need.
        const EYE = 1 << 6;
        /// Grass, which people bend.
        const GRASS = 1 << 7;
        /// Pixels that are not solid enough are left out.
        const ALPHA_TEST = 1 << 8;
        /// Land that is far away.
        const DISTANT_LAND = 1 << 9;
        /// It moves in the wind. With `PIPBOY_SCREEN`, it is a cable that swings instead.
        const WIND = 1 << 10;
        /// Objects that are far away, many at once. With `MENU_SCREEN`, how solid it is depends on its reflections.
        const DISTANT_OBJECTS = 1 << 11;
        /// The light that follows people falls on it.
        const CHARACTER_LIGHT = 1 << 12;
        /// Normals are those of the whole model.
        const MODEL_SPACE_NORMALS = 1 << 13;
        /// A texture says where it has its own light.
        const GLOW_MAP = 1 << 14;
        /// It lies on another surface and blends with it.
        const BLEND = 1 << 15;
        /// A screen with a menu.
        const MENU_SCREEN = 1 << 16;
        /// Hair in the color of a person's hair.
        const HAIR = 1 << 17;
        /// Skin in the color of a person's skin.
        const SKIN_TINT = 1 << 18;
        /// Triangles are split, and a texture moves the new corners.
        const DISPLACED = 1 << 19;
        /// Triangles are split, and the texture of normals moves the new corners.
        const DISPLACED_BY_NORMALS = 1 << 20;
        /// A body that can lose limbs.
        const DISMEMBERMENT = 1 << 21;
        /// The flesh where a limb is missing.
        const MEAT_CUFF = 1 << 22;
        /// The screen of the Pip-Boy.
        const PIPBOY_SCREEN = 1 << 23;
        /// Its fading, or the texture of an effect, leaves out pixels.
        const MASK = 1 << 24;
        /// Land that blends with land that is far away.
        const DISTANT_LAND_BLEND = 1 << 25;
        /// Its color comes from a palette.
        const PALETTE = 1 << 26;
        /// Many copies at once.
        const INSTANCED = 1 << 27;
        /// Many things that were combined into one. With `INSTANCED`, many copies that were.
        const COMBINED = 1 << 28;
        /// It is cut off where the detailed version of the world starts.
        const CLIP_VOLUME = 1 << 29;
        /// Bones have colors, to show which one is chosen.
        const BONE_TINT = 1 << 30;
        /// A face.
        const FACE = 1 << 31;
    }
}

/// How the triangles of a shape are stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// For itself.
    #[default]
    Single,
    /// Many copies in one.
    Instanced,
    /// Combined with others of the same cell.
    Combined,
}

/// What decides the technique, besides the features.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shape {
    /// How its triangles are stored.
    pub layout: Layout,
    /// How it mixes with what is behind it, if it does.
    pub blend: Option<Blend>,
    /// Whether it is less than solid as a whole.
    pub is_see_through: bool,
    /// Whether pixels that are not solid enough are left out.
    pub has_alpha_test: bool,
    /// Whether its corners have the data that faces need.
    pub has_face_data: bool,
    /// Whether it is grass.
    pub is_grass: bool,
    /// Whether an effect on it has a texture that leaves out pixels.
    pub has_effect_mask: bool,
    /// Whether it shows which of its bones is chosen.
    pub has_bone_tint: bool,
    /// Whether the detailed version of the world is cut out of the distant one.
    pub has_clip_volume: bool,
}

/// Whether something is drawn on another surface, close to it. The game takes what adds its color for something else, if
/// it is not blood on a weapon.
pub fn is_decal(features: Features, blend: Option<Blend>) -> bool {
    const ONE: u32 = 0;
    let has_one = blend.is_some_and(|blend| blend.source == ONE || blend.destination == ONE);
    features.intersects(Features::DECAL | Features::DYNAMIC_DECAL)
        && (!has_one || features.contains(Features::WEAPON_BLOOD))
}

impl Technique {
    /// The technique for a surface that does not bend what is behind it. If it mixes with that, it is on another surface.
    pub fn new(features: Features, shape: &Shape) -> Self {
        /// Features that lead to a part of the technique whatever else there is.
        const SIMPLE: [(Features, Technique); 15] = [
            (Features::SKINNED, Technique::SKINNED),
            (Features::VERTEX_COLORS, Technique::VERTEX_COLORS),
            (Features::LANDSCAPE, Technique::LANDSCAPE),
            (Features::DISTANT_LAND_BLEND, Technique::DISTANT_LAND_BLEND),
            (Features::DISTANT_LAND, Technique::DISTANT_LAND),
            (Features::WIND, Technique::WIND),
            (Features::GLOW_MAP, Technique::GLOW_MAP),
            (Features::MENU_SCREEN, Technique::MENU_SCREEN),
            (Features::PIPBOY_SCREEN, Technique::PIPBOY_SCREEN),
            (Features::CHARACTER_LIGHT, Technique::CHARACTER_LIGHT),
            (Features::HAIR, Technique::HAIR),
            (Features::SKIN_TINT, Technique::SKIN_TINT),
            (Features::SKEW_SPECULAR_ALPHA, Technique::MENU_SCREEN.union(Technique::DISTANT_OBJECTS)),
            (Features::MEAT_CUFF, Technique::MEAT_CUFF.union(Technique::EYE)),
            (Features::MODEL_SPACE_NORMALS, Technique::MODEL_SPACE_NORMALS),
        ];
        let mut technique = Self::TEXTURE;
        for (feature, part) in SIMPLE {
            if features.contains(feature) {
                technique |= part;
            }
        }
        let is_distant = features.intersects(Features::DISTANT_LAND | Features::DISTANT_OBJECT);
        let is_cable = features.contains(Features::WIND | Features::PIPBOY_SCREEN);
        let has_own_palette = features.intersects(Features::FACE | Features::SKIN_TINT);
        let mixes = is_decal(features, shape.blend) && (shape.blend.is_some() || shape.is_see_through);
        let others = [
            (Self::BLEND, mixes),
            (Self::NORMALS | Self::TANGENTS, !features.contains(Features::MODEL_SPACE_NORMALS)),
            (Self::CLIP_VOLUME, is_distant && shape.has_clip_volume),
            (Self::BONE_TINT, features.contains(Features::SKINNED) && shape.has_bone_tint),
            (Self::ALPHA_TEST, shape.has_alpha_test),
            (Self::FACE | Self::EYE, features.contains(Features::FACE) && shape.has_face_data),
            (
                Self::DISMEMBERMENT | Self::DISPLACED | Self::EYE,
                features.contains(Features::TESSELLATE | Features::DISMEMBERMENT),
            ),
            (Self::GRASS, shape.is_grass && !is_cable),
            (Self::PALETTE, features.contains(Features::PALETTE_COLOR) && !has_own_palette),
            (Self::MASK, shape.has_effect_mask || (shape.is_see_through && !mixes)),
            (Self::COMBINED | Self::ALPHA_TEST | Self::EYE, shape.layout == Layout::Combined),
            (Self::COMBINED | Self::INSTANCED, shape.layout == Layout::Instanced),
        ];
        for (part, is_on) in others {
            if is_on {
                technique |= part;
            }
        }
        technique
    }

    /// The number of the shader for corners in the package.
    pub fn vertex_shader(self) -> u32 {
        let mut parts = self - (Self::CHARACTER_LIGHT | Self::GLOW_MAP | Self::BLEND);
        if parts.contains(Self::MENU_SCREEN | Self::DISTANT_OBJECTS) {
            parts -= Self::MENU_SCREEN | Self::DISTANT_OBJECTS;
        }
        parts.bits()
    }

    /// The number of the shader for pixels in the package.
    pub fn pixel_shader(self) -> u32 {
        (self - (Self::NORMALS | Self::TANGENTS | Self::CHARACTER_LIGHT)).bits()
    }
}
