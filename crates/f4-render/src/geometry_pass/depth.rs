//! Draws only how far away things are, before their colors.
//!
//! Shaders of the geometry pass test the depth before they leave out pixels, so holes would hide what is behind them.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_formats::{
    nif::shape::{VertexLayout, VertexPart},
    shader::ShaderGroup,
};
use glam::Vec4;
use wgpu::*;

use super::Technique;
use crate::{
    depths::{DEPTH_FORMAT, NEARER_OR_SAME},
    frame::rows,
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pipelines},
    resources::{Resources, group},
    shader::{Error, Program, Result, translate_for_picture},
    surface::{Look, matrix},
};

/// Things that write their depth themselves. All others are in this pass.
const OTHERS: Technique = Technique::SKINNED
    .union(Technique::LANDSCAPE)
    .union(Technique::GRASS)
    .union(Technique::DISTANT_LAND)
    .union(Technique::WIND)
    .union(Technique::DISPLACED)
    .union(Technique::MEAT_CUFF)
    .union(Technique::MASK)
    .union(Technique::DISTANT_LAND_BLEND)
    .union(Technique::CLIP_VOLUME);

/// Whether this pass draws the depth of things with a technique.
pub fn is_first(technique: Technique) -> bool {
    // Things that were combined into one do it themselves, and so do many copies. Copies of combined things do not.
    let is_either = technique.contains(Technique::COMBINED) != technique.contains(Technique::INSTANCED);
    !technique.intersects(OTHERS | Technique::BLEND) && !is_either
}

/// Makes what draws the depth of things.
#[derive(Clone)]
pub struct DepthPass {
    device: Device,
    /// The shaders for things without and with holes.
    programs: Arc<[Programs; 2]>,
    pipelines: Pipelines<(bool, u64, bool, bool)>,
}

struct Programs {
    vertex: Program,
    pixel: Option<Program>,
}

impl DepthPass {
    /// Takes the groups of the game's shaders for things without and with holes.
    pub fn new(device: &Device, groups: [&ShaderGroup<'_>; 2]) -> Result<Self> {
        let programs = |group: &ShaderGroup<'_>, has_pixels: bool| match (&group.vertex[..], &group.pixel[..]) {
            ([vertex], pixels) if pixels.len() == usize::from(has_pixels) => {
                let pixel = pixels.first().map(|pixel| Program::read(pixel.code)).transpose()?;
                Ok(Programs { vertex: Program::read(vertex.code)?, pixel })
            }
            _ => Err(Error::Unsupported("a package without shaders for depth".into())),
        };
        let programs = Arc::new([programs(groups[0], false)?, programs(groups[1], true)?]);
        Ok(Self { device: device.clone(), programs, pipelines: Pipelines::default() })
    }

    /// Prepares the depth of a mesh at a place. `resources` has what its other shaders need.
    pub fn prepare(
        &mut self,
        mesh: &Mesh,
        technique: Technique,
        (two_sided, bias): (bool, DepthBiasState),
        look: &Look,
        place: &Transform,
        resources: Resources<'_>,
    ) -> Result<Drawing> {
        /// What the game adds to the least alpha of 255.
        const MORE: f32 = 0.003_921_529;
        /// Makes corners without colors solid.
        const SOLID: f32 = 10_000.0;
        let has_holes = technique.contains(Technique::ALPHA_TEST);
        let layout = mesh.layout;
        let Pipeline { pipeline, layouts, translations } = self.pipeline(layout, has_holes, (two_sided, bias))?;
        let tiling = Vec4::new(look.uv_offset.x, look.uv_offset.y, look.uv_scale.x, look.uv_scale.y);
        let of_corners = rows(matrix(place)).into_iter().chain([tiling]).flat_map(|row| row.to_array());
        let least = f32::from(look.alpha_threshold) / 255.0 + MORE;
        let of_pixels = vec![least, if has_colors(layout) { 0.0 } else { SOLID }, 0.0, 0.0];
        let constants = [of_corners.collect(), of_pixels];
        let mut groups = Vec::new();
        for ((constants, layout), translation) in constants.into_iter().zip(&layouts).zip(&translations) {
            let resources = Resources { constants: vec![(group::GEOMETRY, constants)], ..resources };
            groups.push(resources.bind(&self.device, layout, translation)?);
        }
        Ok(Drawing { pipeline, groups })
    }

    fn pipeline(
        &mut self,
        layout: VertexLayout,
        has_holes: bool,
        (two_sided, bias): (bool, DepthBiasState),
    ) -> Result<Pipeline> {
        let key = (has_holes, layout.bits, two_sided, bias.is_enabled());
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline);
        }
        let Programs { vertex, pixel } = &self.programs[usize::from(has_holes)];
        let flat = pixel.as_ref().map_or(0, Program::flat_inputs);
        let mut translations = vec![translate_for_picture(vertex, flat, None)?];
        if let Some(pixel) = pixel {
            translations.push(translate_for_picture(pixel, 0, None)?);
        }
        let depth = DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(NEARER_OR_SAME),
            stencil: StencilState::default(),
            bias,
        };
        let state = PipelineState { layout, two_sided, targets: &[], depth, depth_slot: None };
        let pipeline = Pipeline::new(&self.device, vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}

/// Whether corners have colors. The game takes colors that are the first part of a vertex for missing.
fn has_colors(layout: VertexLayout) -> bool {
    layout.offset(VertexPart::Color).is_some_and(|offset| offset != 0)
}
