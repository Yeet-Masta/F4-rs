//! Draws surfaces that one can see through.

use std::collections::HashMap;

use f4_formats::{
    material::Tiling,
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
};
use wgpu::*;

use super::{Kind, Technique, look};
use crate::{
    Features, FrameBuffer, View,
    blend::BlendMode,
    depths::{DEPTH_FORMAT, NEARER_OR_SAME},
    geometry_pass::Slot,
    layer::{Layer, bound, distance},
    light::{
        LIGHT_FORMAT, Lights,
        reach::{MOST_ON_CLEAR, lamps_on},
    },
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pipelines, Pose},
    resources::{Resources, group},
    shader::{BONES, Error, Program, Result, translate_for_picture},
    surface::{Look, bone_matrices, vertex_material},
};

/// All about the look of a surface that one can see through.
pub struct Material<'a> {
    /// How it looks.
    pub look: &'a Look,
    /// Its textures. The technique decides which it needs.
    pub textures: &'a [(Slot, &'a TextureView)],
    /// What it reflects, a cube.
    pub environment: &'a TextureView,
    /// What is past the edges of its textures.
    pub tiling: Tiling,
    /// Whether it is seen from behind too.
    pub two_sided: bool,
}

/// How a surface changes the picture.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Mode {
    blend: BlendMode,
    tests_depth: bool,
    two_sided: bool,
}

/// Prepares surfaces that one can see through.
///
/// A clone is for another thread. Shaders that one of them has made ready, both have.
#[derive(Clone)]
pub struct ForwardPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: Pipelines<(Technique, u64, Mode)>,
    frame: FrameBuffer,
    /// Stands for the shadows of the sun, which are not there yet. The constants say that there are none.
    shadows: TextureView,
    /// How to read what is not a texture of the surface.
    clamped: Sampler,
}

impl<'a> ForwardPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const SURFACES: usize = 5;
        let group = groups.get(SURFACES).ok_or_else(|| Error::Unsupported("a package without surfaces".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let shadows = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d::default(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R8Unorm,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Ok(Self {
            device: device.clone(),
            shaders: [numbered(&group.vertex), numbered(&group.pixel)],
            pipelines: Pipelines::default(),
            frame: frame.clone(),
            shadows: shadows.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2Array),
                ..TextureViewDescriptor::default()
            }),
            clamped: device.create_sampler(&SamplerDescriptor {
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..SamplerDescriptor::default()
            }),
        })
    }

    /// Prepares a surface to be drawn.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it, or one that needs something that is not there.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        material: &Material<'_>,
        pose: Pose<'_>,
        (view, lights): (&View, &Lights),
    ) -> Result<Layer<'mesh>> {
        const SHADOWS: u32 = 14;
        const ENVIRONMENT: u32 = 4;
        let &Material { look, two_sided, .. } = material;
        let technique = Technique::new(look.features);
        if matches!(technique.kind, Kind::Hair | Kind::Wind) {
            return Err(Error::Unsupported(format!("a surface to see through with {technique:?}")));
        }
        let [vertex, pixel] = self.shaders(technique)?;
        let mode = Mode {
            blend: BlendMode::new(look.blend, look.alpha),
            tests_depth: look.features.contains(Features::DEPTH_TEST),
            two_sided,
        };
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, technique, mode)?;

        let tiled = self.frame.sampler(&self.device, material.tiling);
        let is_own = |slot| material.textures.iter().any(|&(own, _)| place(own) == Some(slot));
        let sampler = |slot| if is_own(slot) { &tiled } else { &self.clamped };
        let textures = material.textures.iter().filter_map(|&(slot, texture)| Some((place(slot)?, texture)));
        let others = [(ENVIRONMENT, material.environment), (SHADOWS, &self.shadows)];
        let textures: Vec<_> = textures.chain(others).collect();
        let resources = Resources { frame: &self.frame, constants: Vec::new(), textures: &textures, sampler: &sampler };
        let bind = |stage: usize, constants| {
            Resources { constants, ..resources }.bind(&self.device, &layouts[stage], &translations[stage])
        };

        let bound = bound(mesh, pose);
        let lamps = lamps_on(&lights.lamps, bound, MOST_ON_CLEAR).into_iter().copied().collect();
        let near = Lights { lamps, masks: Vec::new(), ..*lights };
        let [_, bones_now] = BONES;
        let of_corners = vec![
            (group::MATERIAL, vertex_material(vertex, look)),
            (group::GEOMETRY, look::vertex_geometry(vertex, technique, pose.place, view)),
            (bones_now, bone_matrices(pose.bones)),
        ];
        let of_pixels = vec![
            (group::MATERIAL, look::pixel_material(pixel, technique, look)),
            (group::GEOMETRY, look::pixel_geometry(pixel, technique, look, pose.place, view, &near)),
        ];
        let groups = vec![bind(0, of_corners)?, bind(1, of_pixels)?];
        Ok(Layer { drawing: Drawing { pipeline, groups }, mesh, distance: Some(distance(view, bound)) })
    }

    fn shaders(&self, technique: Technique) -> Result<[&'a Shader<'a>; 2]> {
        let find = |stage: usize, number| {
            let shader = self.shaders[stage].get(&number).copied();
            shader.ok_or_else(|| Error::Unsupported(format!("a surface to see through with {technique:?}")))
        };
        let [vertex, pixel] = technique.shaders();
        Ok([find(0, vertex)?, find(1, pixel)?])
    }

    fn pipeline(&mut self, layout: VertexLayout, technique: Technique, mode: Mode) -> Result<Pipeline> {
        let key = (technique, layout.bits, mode);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline);
        }
        let [vertex, pixel] = self.shaders(technique)?;
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        let translations =
            vec![translate_for_picture(&vertex, pixel.flat_inputs(), None)?, translate_for_picture(&pixel, 0, None)?];
        let compare = if mode.tests_depth { NEARER_OR_SAME } else { CompareFunction::Always };
        let state = PipelineState {
            layout,
            two_sided: mode.two_sided,
            targets: &[ColorTargetState {
                format: LIGHT_FORMAT,
                blend: mode.blend.state(),
                write_mask: ColorWrites::ALL,
            }],
            depth: DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(compare),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            },
            depth_slot: None,
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}

/// The number that shaders of this pass have for a texture. It does not draw land, near or far.
fn place(slot: Slot) -> Option<u32> {
    match slot {
        Slot::Diffuse => Some(0),
        Slot::Normal => Some(1),
        Slot::SmoothSpecular => Some(2),
        Slot::Glow => Some(6),
        Slot::Palette => Some(15),
        Slot::GroundDiffuse(_)
        | Slot::GroundNormal(_)
        | Slot::GroundSmoothSpecular(_)
        | Slot::DistantNoise
        | Slot::DistantDetail => None,
    }
}
