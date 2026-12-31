//! Which version of the shaders of the forward pass fits a surface.

use bitflags::bitflags;

use crate::Features;

/// What makes a surface special. The game has only one of these for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Nothing.
    #[default]
    Plain = 0,
    /// It reflects its environment.
    Environment = 1,
    /// It has a texture for its own light.
    Glow = 2,
    /// A face.
    Face = 4,
    /// Skin that has the color of a person.
    Skin = 5,
    /// Hair.
    Hair = 6,
    /// Land.
    Landscape = 8,
    /// It has several layers.
    Layers = 11,
    /// It moves with the wind.
    Wind = 12,
    /// An object that is far away.
    DistantObject = 13,
    /// A texture is projected onto it.
    ProjectedTexture = 14,
    /// An eye.
    Eye = 16,
    /// Land that is far away.
    DistantLand = 18,
    /// Land that blends with land that is far away.
    DistantLandBlend = 19,
}

bitflags! {
    /// What else a surface has.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Parts: u32 {
        /// Corners have colors.
        const VERTEX_COLORS = 1 << 0;
        /// It moves with bones.
        const SKINNED = 1 << 1;
        /// Its normals are relative to the object and not to the surface.
        const MODEL_SPACE_NORMALS = 1 << 2;
        /// A texture is projected onto it.
        const PROJECTED_TEXTURE = 1 << 3;
        /// Its reflections are stretched.
        const ANISOTROPIC = 1 << 4;
        /// It shows the screen of a Pip-Boy.
        const PIPBOY_SCREEN = 1 << 5;
        /// Its color comes from a palette.
        const PALETTE = 1 << 6;
        /// It shows a menu.
        const MENU_SCREEN = 1 << 7;
    }
}

/// Which version of the pass's shaders fits a surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Technique {
    /// What makes it special.
    pub kind: Kind,
    /// What else it has.
    pub parts: Parts,
}

impl Technique {
    /// The technique for a surface with these features.
    pub fn new(features: Features) -> Self {
        /// The last one that a surface has decides.
        const KINDS: [(Features, Kind); 13] = [
            (Features::ENVIRONMENT, Kind::Environment),
            (Features::GLOW_MAP, Kind::Glow),
            (Features::FACE, Kind::Face),
            (Features::SKIN_TINT, Kind::Skin),
            (Features::HAIR, Kind::Hair),
            (Features::LANDSCAPE, Kind::Landscape),
            (Features::DISTANT_LAND_BLEND, Kind::DistantLandBlend),
            (Features::DISTANT_LAND, Kind::DistantLand),
            (Features::DISTANT_OBJECT, Kind::DistantObject),
            (Features::LAYERS, Kind::Layers),
            (Features::WIND, Kind::Wind),
            (Features::PROJECTED_TEXTURE, Kind::ProjectedTexture),
            (Features::EYE_REFLECTION, Kind::Eye),
        ];
        const PARTS: [(Features, Parts); 8] = [
            (Features::VERTEX_COLORS, Parts::VERTEX_COLORS),
            (Features::SKINNED, Parts::SKINNED),
            (Features::MODEL_SPACE_NORMALS, Parts::MODEL_SPACE_NORMALS),
            (Features::PROJECTED_TEXTURE, Parts::PROJECTED_TEXTURE),
            (Features::ANISOTROPIC, Parts::ANISOTROPIC),
            (Features::PIPBOY_SCREEN, Parts::PIPBOY_SCREEN),
            (Features::MENU_SCREEN, Parts::MENU_SCREEN),
            (Features::PALETTE_COLOR, Parts::PALETTE),
        ];
        let kind =
            KINDS.iter().rfind(|(feature, _)| features.contains(*feature)).map_or(Kind::Plain, |&(_, kind)| kind);
        let mut parts: Parts =
            PARTS.iter().filter(|(feature, _)| features.contains(*feature)).map(|&(_, part)| part).collect();
        if features.intersects(Features::FACE | Features::SKIN_TINT) {
            parts -= Parts::PALETTE;
        }
        Self { kind, parts }
    }

    /// The number that the game has for it.
    pub fn number(self) -> u32 {
        (self.kind as u32) << 8 | self.parts.bits()
    }

    /// The numbers of the shaders for corners and for pixels in the package.
    pub fn shaders(self) -> [u32; 2] {
        const OF_CORNERS: Parts = Parts::VERTEX_COLORS
            .union(Parts::SKINNED)
            .union(Parts::MODEL_SPACE_NORMALS)
            .union(Parts::PROJECTED_TEXTURE);
        // Pixels have a color from the corners in any case.
        let mut of_pixels = self.parts | Parts::VERTEX_COLORS;
        if !self.parts.contains(Parts::MODEL_SPACE_NORMALS) {
            of_pixels -= Parts::SKINNED;
        }
        [self.parts & OF_CORNERS, of_pixels].map(|parts| Self { parts, ..self }.number())
    }

    /// Whether its shaders compute light relative to the camera, and not to the object.
    pub(super) fn is_in_world(self) -> bool {
        self.parts.contains(Parts::SKINNED) || matches!(self.kind, Kind::Environment | Kind::Layers | Kind::Eye)
    }
}
