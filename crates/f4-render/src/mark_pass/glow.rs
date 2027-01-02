//! What magic lays over somebody: a texture with a color, and another color at the edges. Holes in it can grow.

use std::collections::HashMap;

use bitflags::bitflags;
use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::Blend,
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
};
use glam::{Mat4, Vec2, Vec4};
use wgpu::*;

use crate::{
    Features, FrameBuffer, View,
    blend::BlendMode,
    depths::{DECAL_BIAS, DEPTH_FORMAT, NEARER_OR_SAME},
    layer::{Layer, bound, distance},
    light::LIGHT_FORMAT,
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pose},
    resources::{Constants, Resources, group},
    shader::{BONES, Error, Program, Result, translate_for_picture},
    surface::{bone_matrices, matrix, threshold},
};

/// What a texture is for. The numbers are those that the pass's shaders have for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// What is laid over the surface. If there is a texture with holes, that takes its place.
    Fill = 0,
    /// Where the surface faces. Only those need it whose normals are those of the whole model.
    Normal = 1,
    /// The color of the surface, which says where it has holes itself.
    Surface = 2,
    /// Colors for the values of the first texture.
    Palette = 4,
}

bitflags! {
    /// What a glow does, with the bits that records of effect shaders have for it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Kind: u32 {
        /// Its color comes from a palette.
        const PALETTE_COLOR = 1 << 1;
        /// How solid it is comes from a palette.
        const PALETTE_ALPHA = 1 << 2;
        /// It covers all alike, whatever its texture says.
        const IGNORES_ALPHA = 1 << 6;
        /// Its texture is laid on from outside.
        const PROJECTS_TEXTURE = 1 << 7;
        /// It is also where the surface has holes.
        const IGNORES_HOLES = 1 << 8;
        /// It is lit.
        const IS_LIT = 1 << 9;
        /// It is drawn after all that is behind it.
        const HAS_ALPHA = 1 << 11;
    }
}

/// How a glow looks at a moment, without its textures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// What it does.
    pub kind: Kind,
    /// How it mixes with what is behind it.
    pub blend: Option<Blend>,
    /// The color all over it, as screens show it, and how strong it is.
    pub fill: Vec4,
    /// A factor for that color.
    pub fill_scale: f32,
    /// The color at its edges, and how strong it is. Negative colors make the edges darker.
    pub edge: Vec4,
    /// How narrow the edges are.
    pub edge_falloff: f32,
    /// Moves the texture.
    pub uv_offset: Vec2,
    /// Stretches the texture.
    pub uv_scale: Vec2,
    /// Where the texture with the holes is more solid than this, there is a hole. Nothing if there is no such texture.
    pub hole_size: Option<u8>,
}

/// What a glow has to know about the surface that it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// What the surface has and does.
    pub features: Features,
    /// Pixels that are less solid than this are left out.
    pub alpha_threshold: Option<u8>,
    /// The sphere around all of the body, for textures that are laid on from outside.
    pub body: Sphere,
}

/// All about a glow on a surface.
#[derive(Clone, Copy, Debug)]
pub struct Material<'a> {
    /// How it looks.
    pub look: Look,
    /// What is below it.
    pub surface: Surface,
    /// Its textures, and those of the surface. The shader decides which it needs.
    pub textures: &'a [(Slot, &'a TextureView)],
}

/// How colors are mixed, from the two factors that a record has as numbers of Direct3D. Nothing if there are no such
/// factors.
pub fn blend(source: u32, destination: u32) -> Option<Blend> {
    let factor = |number: u32| match number {
        // Zero, one, then the colors and how solid they are, each followed by what is left to one.
        1 => Some(1),
        2 => Some(0),
        3 => Some(2),
        4 => Some(3),
        5..=8 => Some(number + 1),
        9 => Some(4),
        10 => Some(5),
        11 => Some(10),
        _ => None,
    };
    Some(Blend { source: factor(source)?, destination: factor(destination)? })
}

/// What the shaders of a glow can do, as their number.
pub fn technique(look: &Look, surface: &Surface) -> u32 {
    const VERTEX_COLORS: u32 = 1 << 0;
    const SKINNED: u32 = 1 << 1;
    const TEXTURE: u32 = 1 << 2;
    const ADDITIVE: u32 = 1 << 5;
    const GLOW: u32 = 1 << 9;
    const LIGHTING: u32 = 1 << 10;
    const PROJECTED_TEXTURE: u32 = 1 << 11;
    const PALETTE_COLOR: u32 = 1 << 13;
    const PALETTE_ALPHA: u32 = 1 << 14;
    const IGNORES_ALPHA: u32 = 1 << 15;
    const ALPHA_TEST: u32 = 1 << 17;
    const NORMALS: u32 = 1 << 23;
    /// The factor for mixing that keeps all of what is there.
    const ONE: u32 = 0;
    let Look { kind, blend, .. } = look;
    let parts = [
        (VERTEX_COLORS, surface.features.contains(Features::VERTEX_COLORS)),
        (SKINNED, surface.features.contains(Features::SKINNED)),
        (NORMALS, !surface.features.contains(Features::MODEL_SPACE_NORMALS)),
        (PALETTE_COLOR, kind.contains(Kind::PALETTE_COLOR)),
        (PALETTE_ALPHA, kind.contains(Kind::PALETTE_ALPHA)),
        (IGNORES_ALPHA, kind.contains(Kind::IGNORES_ALPHA)),
        (PROJECTED_TEXTURE, kind.contains(Kind::PROJECTS_TEXTURE)),
        (ALPHA_TEST, surface.alpha_threshold.is_some() && !kind.contains(Kind::IGNORES_HOLES)),
        (LIGHTING, kind.contains(Kind::IS_LIT)),
        (ADDITIVE, blend.is_some_and(|blend| blend.destination == ONE)),
    ];
    parts.iter().filter(|(_, is_on)| *is_on).fold(GLOW | TEXTURE, |technique, (part, _)| technique | part)
}

/// The numbers of the shaders for corners and pixels.
fn shaders(technique: u32) -> [u32; 2] {
    const ONLY_FOR_PIXELS: u32 = 0x4800_e000;
    const ONLY_FOR_CORNERS: u32 = 0x2004_0000;
    [technique & !ONLY_FOR_PIXELS, technique & !ONLY_FOR_CORNERS]
}

/// A color as shaders compute with it. Those that make things darker are negative.
fn linear(color: Vec4) -> Vec4 {
    let part = color.truncate();
    (crate::frame::linear(part.abs()) * part.signum()).extend(color.w)
}

/// The constants of the shader for corners.
pub fn vertex_geometry(shader: &Shader, look: &Look, surface: &Surface, place: &Transform, view: &View) -> Vec<f32> {
    const PLACE_IN_PICTURE: usize = 0;
    const WORLD: usize = 1;
    const EYE: usize = 4;
    const TEXTURE_TRANSFORM: usize = 8;
    const BODY: usize = 10;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    let has_bones = surface.features.contains(Features::SKINNED);
    let from_camera = if has_bones {
        Mat4::IDENTITY
    } else {
        matrix(&Transform { translation: place.translation - view.position, ..*place })
    };
    if !has_bones {
        constants.set_matrix(PLACE_IN_PICTURE, view.combined() * from_camera);
    }
    constants.set_matrix(WORLD, from_camera);
    // Also with bones, the shader compares this with corners that no bone has moved.
    let eye = place.inverse().point(view.position);
    constants.set(EYE, &eye.extend(1.0).to_array());
    constants.set(TEXTURE_TRANSFORM, &[look.uv_offset.x, look.uv_offset.y, look.uv_scale.x, look.uv_scale.y]);
    let Sphere { center, radius } = surface.body;
    constants.set(BODY, &[center.z - radius, radius * 2.0, view.position.z]);
    constants.values
}

/// The constants of the shader for pixels.
pub fn pixel_geometry(shader: &Shader, look: &Look, surface: &Surface) -> Vec<f32> {
    const FILL: usize = 0;
    const THRESHOLDS: usize = 1;
    const EDGE: usize = 2;
    const SHAPE: usize = 3;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    let fill = linear(look.fill);
    if look.kind.contains(Kind::PALETTE_COLOR) {
        // The factor is for the colors of the palette.
        constants.set(FILL, &fill.to_array());
        constants.set(SHAPE, &[look.edge_falloff, 0.0, look.fill_scale]);
    } else {
        constants.set(FILL, &(fill * look.fill_scale).to_array());
        constants.set(SHAPE, &[look.edge_falloff]);
    }
    constants.set(EDGE, &linear(look.edge).to_array());
    constants
        .set(THRESHOLDS, &[surface.alpha_threshold.map_or(0.0, threshold), look.hole_size.map_or(1.0, hole_threshold)]);
    constants.values
}

/// Holes are where the texture has more than this.
fn hole_threshold(size: u8) -> f32 {
    f32::from(size) / 255.0 + 1.0 / 255.0
}

/// Prepares glows.
pub struct GlowPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(u32, u64, BlendMode), Pipeline>,
    frame: FrameBuffer,
    repeated: Sampler,
    /// For the colors of a palette.
    clamped: Sampler,
}

impl<'a> GlowPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If the shaders for effects are missing.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const EFFECTS: usize = 4;
        let group = groups.get(EFFECTS).ok_or_else(|| Error::Unsupported("a package without effects".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let sampler = |mode, mipmap_filter, anisotropy_clamp| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter,
                anisotropy_clamp,
                ..SamplerDescriptor::default()
            })
        };
        Ok(Self {
            device: device.clone(),
            shaders: [numbered(&group.vertex), numbered(&group.pixel)],
            pipelines: HashMap::new(),
            frame: frame.clone(),
            repeated: sampler(AddressMode::Repeat, MipmapFilterMode::Linear, 16),
            clamped: sampler(AddressMode::ClampToEdge, MipmapFilterMode::Nearest, 1),
        })
    }

    /// Prepares a glow on a mesh to be drawn over the finished picture. Its pose is that of the mesh. Its edges need the
    /// place in that also if the mesh has bones.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it, or one that needs something that is not there.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        glow: &Material<'_>,
        pose: Pose<'_>,
        view: &View,
    ) -> Result<Layer<'mesh>> {
        let Material { look, surface, textures } = glow;
        let technique = technique(look, surface);
        let [vertex, pixel] = self.shaders(technique)?;
        let blend = BlendMode::new(look.blend, 1.0);
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, technique, blend)?;
        let sampler = |slot| if slot == Slot::Palette as u32 { &self.clamped } else { &self.repeated };
        let textures: Vec<_> = textures.iter().map(|&(slot, texture)| (slot as u32, texture)).collect();
        let [_, bones] = BONES;
        let of_corners = vec![
            (group::GEOMETRY, vertex_geometry(vertex, look, surface, pose.place, view)),
            (bones, bone_matrices(pose.bones)),
        ];
        let of_pixels = vec![(group::GEOMETRY, pixel_geometry(pixel, look, surface))];
        let bind = |stage: usize, constants| {
            let resources = Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler };
            resources.bind(&self.device, &layouts[stage], &translations[stage])
        };
        let groups = vec![bind(0, of_corners)?, bind(1, of_pixels)?];
        let distance = look.kind.contains(Kind::HAS_ALPHA).then(|| distance(view, bound(mesh, pose)));
        Ok(Layer { drawing: Drawing { pipeline, groups }, mesh, distance })
    }

    fn shaders(&self, technique: u32) -> Result<[&'a Shader<'a>; 2]> {
        let numbers = shaders(technique);
        let find = |stage: usize| {
            let shader = self.shaders[stage].get(&numbers[stage]).copied();
            shader.ok_or_else(|| Error::Unsupported(format!("a glow with {technique:#x}")))
        };
        Ok([find(0)?, find(1)?])
    }

    fn pipeline(&mut self, layout: VertexLayout, technique: u32, blend: BlendMode) -> Result<Pipeline> {
        let key = (technique, layout.bits, blend);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline.clone());
        }
        let [vertex, pixel] = self.shaders(technique)?;
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        let translations =
            vec![translate_for_picture(&vertex, pixel.flat_inputs(), None)?, translate_for_picture(&pixel, 0, None)?];
        let state = PipelineState {
            layout,
            two_sided: false,
            targets: &[ColorTargetState { format: LIGHT_FORMAT, blend: blend.state(), write_mask: ColorWrites::ALL }],
            depth: DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(NEARER_OR_SAME),
                stencil: StencilState::default(),
                bias: DECAL_BIAS,
            },
            depth_slot: None,
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_edges_stay_dark() {
        let color = linear(Vec4::new(-1.0, -0.5, 0.5, 0.7));
        // A half to the power of 2.2.
        assert!(color.abs_diff_eq(Vec4::new(-1.0, -0.217_638, 0.217_638, 0.7), 1e-5), "{color}");
    }
}
