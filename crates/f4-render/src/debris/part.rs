//! What there is to draw of a model of debris, and how it looks.

use f4_core::maths::Transform;
use f4_formats::{
    material::{Surface, Tiling},
    nif::{
        Block, Link, Nif,
        material::{Alpha, Feature, LightingShader, TextureSet},
        shape::TriShape,
    },
};

use crate::{
    Features,
    geometry_pass::{Shape, Slot, Technique},
    surface::{Environment, Look, Special},
};

/// Triangles of a model.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    /// The triangles.
    pub shape: &'a TriShape,
    /// Where they are in the model.
    pub place: Transform,
    shader: &'a LightingShader,
    alpha: Option<&'a Alpha>,
    textures: Option<&'a TextureSet>,
}

/// How a part of a model looks.
#[derive(Clone, Debug)]
pub struct Paint {
    /// Which shaders to use for a single one.
    pub technique: Technique,
    /// How it looks.
    pub look: Look,
    /// The files of its textures. Names can be empty, for which [`Slot::substitute`] has something.
    pub textures: [(Slot, String); 5],
    /// What is past the edges of its textures.
    pub tiling: Tiling,
    /// Whether it is seen from behind too.
    pub two_sided: bool,
}

/// What the game draws of a model for many pieces at once. Parts that bones move, that one can see through, that sway in
/// the wind, or that are effects are left out. The game's own models have none of these.
///
/// As for how debris moves, it does not matter where the root of the mesh is.
pub fn parts(model: &Nif) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    for &root in &model.roots {
        add(model, root, None, model.blocks.len(), &mut parts);
    }
    parts
}

/// Adds what hangs on a block. `parent` is nothing for the root. Files with mistakes can have nodes in themselves, so
/// `deepest` says how many levels there can be below.
fn add<'a>(model: &'a Nif, link: Link, parent: Option<&Transform>, deepest: usize, parts: &mut Vec<Part<'a>>) {
    let Some((block, deepest)) = model.get(link).zip(deepest.checked_sub(1)) else { return };
    let Some(placed) = block.placed() else { return };
    let place = parent.map_or(Transform::IDENTITY, |parent| *parent * placed.transform);
    parts.extend(block.shape().and_then(|shape| part(model, shape, place)));
    for &child in block.node().iter().flat_map(|node| &node.children) {
        add(model, child, Some(&place), deepest, parts);
    }
}

fn part<'a>(model: &'a Nif, shape: &'a TriShape, place: Transform) -> Option<Part<'a>> {
    const BLENDS: u16 = 1 << 0;
    let geometry = &shape.geometry;
    let Some(Block::BSLightingShaderProperty(shader)) = model.get(geometry.shader) else { return None };
    let alpha = match model.get(geometry.alpha) {
        Some(Block::NiAlphaProperty(alpha)) => Some(&**alpha),
        _ => None,
    };
    let textures = match model.get(shader.surface.textures) {
        Some(Block::BSShaderTextureSet(textures)) => Some(&**textures),
        _ => None,
    };
    let sways = Features::from_bits_retain(shader.surface.shader.flags).contains(Features::WIND);
    let is_clear = alpha.is_some_and(|alpha| alpha.flags & BLENDS != 0);
    let is_plain = geometry.skin.0.is_none() && !sways && !is_clear;
    is_plain.then_some(Part { shape, place, shader, alpha, textures })
}

impl Part<'_> {
    /// The name of its material file. It is empty if the mesh itself says how it looks, as in all of the game's own models.
    pub fn material(&self) -> &str {
        &self.shader.surface.shader.object.name
    }

    /// How it looks. `surface` is what its material file says, if it has one.
    pub fn paint(&self, surface: Option<&Surface>) -> Paint {
        const TESTS_ALPHA: u16 = 1 << 9;
        let features = Features::from_bits_retain(self.shader.surface.shader.flags);
        let (mut look, has_holes, reflection, textures, tiling) = match surface {
            Some(surface) => {
                let (common, parts) = (&surface.common, &surface.parts);
                let reflection = parts.specular_color * parts.specular_scale;
                (Look::new(features, surface), common.alpha_test, reflection, textures_of(surface), common.tiling)
            }
            None => {
                let own = &self.shader.surface;
                let has_holes = self.alpha.is_some_and(|alpha| alpha.flags & TESTS_ALPHA != 0);
                let reflection = own.specular_color * own.specular_scale;
                (self.own_look(features), has_holes, reflection, self.own_textures(), self.own_tiling())
            }
        };
        look.features = look.features.fit_to(self.shape.geometry.layout, false, reflection);
        let technique = Technique::new(look.features, &Shape { has_alpha_test: has_holes, ..Shape::default() });
        Paint { technique, two_sided: look.features.contains(Features::TWO_SIDED), look, textures, tiling }
    }

    fn own_look(&self, features: Features) -> Look {
        let LightingShader { surface, back_light_power, palette_scale, wetness, feature, .. } = self.shader;
        let special = match *feature {
            Feature::Environment { scale, screen_space, wet_screen_space } => {
                Special::Environment(Environment { scale, screen_space, wet_screen_space })
            }
            Feature::Skin(tint) => Special::Skin(tint),
            // Shaders for solid things need no numbers for these.
            Feature::Plain(_)
            | Feature::Hair(_)
            | Feature::Parallax { .. }
            | Feature::Layers { .. }
            | Feature::Snow(_)
            | Feature::Eye { .. } => Special::Nothing,
        };
        Look {
            features,
            uv_offset: surface.shader.uv_offset,
            uv_scale: surface.shader.uv_scale,
            alpha: surface.alpha,
            blend: None,
            alpha_threshold: self.alpha.map_or(0, |alpha| alpha.threshold),
            emissive: surface.emissive_color * surface.emissive_scale,
            smoothness: surface.smoothness,
            specular_scale: surface.specular_scale,
            back_light_power: back_light_power.unwrap_or(0.0),
            subsurface_rolloff: surface.subsurface_rolloff,
            // The game fills in what is missing only if the mesh names another material for that.
            wetness: *wetness,
            special,
            palette_scale: *palette_scale,
        }
    }

    fn own_textures(&self) -> [(Slot, String); 5] {
        // The place of a texture in the list decides what it is for.
        [(Slot::Diffuse, 0), (Slot::Normal, 1), (Slot::SmoothSpecular, 7), (Slot::Glow, 2), (Slot::Palette, 3)].map(
            |(slot, place)| {
                let file = self.textures.and_then(|set| set.textures.get(place));
                (slot, file.map_or_else(String::new, |file| file.0.to_string()))
            },
        )
    }

    fn own_tiling(&self) -> Tiling {
        const V: u32 = 1 << 0;
        const U: u32 = 1 << 1;
        let mode = self.shader.surface.texture_clamp;
        Tiling { u: mode & U != 0, v: mode & V != 0 }
    }
}

fn textures_of(surface: &Surface) -> [(Slot, String); 5] {
    let parts = &surface.parts;
    [
        (Slot::Diffuse, &parts.diffuse_texture),
        (Slot::Normal, &parts.normal_texture),
        (Slot::SmoothSpecular, &parts.smooth_specular_texture),
        (Slot::Glow, &parts.glow_texture),
        (Slot::Palette, &parts.palette_texture),
    ]
    .map(|(slot, file)| (slot, file.0.to_string()))
}
