use std::collections::HashMap;

use f4_formats::{
    material::Tiling,
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
    texture as image,
};
use glam::Vec4;
use wgpu::*;

use super::{
    Look, Technique,
    look::{material, pixel_geometry, technique, vertex_geometry},
};
use crate::{
    FrameBuffer, View,
    blend::BlendMode,
    depths::{DECAL_BIAS, DEPTH_FORMAT, NEARER_OR_SAME},
    geometry_pass::{Object, Stage, TARGET_FORMATS},
    layer::{Layer, bound, distance, seen_bound},
    light::{
        LIGHT_FORMAT, Lights,
        reach::{MOST_ON_EFFECTS, lamps_on},
    },
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pipelines, Pose},
    resources::{Resources, group},
    shader::{BONES, Error, Program, Result, translate_for_picture},
    surface::bone_matrices,
};

/// What a texture is for. The numbers are those that the pass's shaders have for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Colors.
    Base = 0,
    /// Where the surface faces.
    Normal = 1,
    /// Colors for the values of the base texture.
    Palette = 4,
    /// The environment that it reflects, a cube.
    Environment = 5,
    /// Where it reflects.
    EnvironmentMask = 7,
}

/// The depth of what is already drawn.
const DEPTH_SLOT: u32 = 3;
/// The buffer with the frames of particles.
const FRAMES: u32 = 11;

impl Slot {
    /// Whether the texture has colors, which graphics cards must convert.
    pub fn has_colors(self) -> bool {
        matches!(self, Self::Base | Self::Palette | Self::Environment)
    }

    /// What is there instead if a material names no texture, or one that cannot be read.
    pub fn substitute(self, is_named: bool) -> image::Texture {
        const SIDES_OF_CUBE: u32 = 6;
        /// Blue, green, red and how solid it is.
        const NOTHING: [u8; 4] = [0; 4];
        const BLACK: [u8; 4] = [0, 0, 0, 255];
        const PURPLE: [u8; 4] = [255, 0, 128, 255];
        const FLAT: [u8; 4] = [255, 128, 128, 255];
        const WHITE: [u8; 4] = [255; 4];
        let color = match self {
            _ if !is_named => NOTHING,
            Self::Base => PURPLE,
            Self::Normal => FLAT,
            Self::Palette | Self::Environment => BLACK,
            Self::EnvironmentMask => WHITE,
        };
        let sides = if self == Self::Environment { SIDES_OF_CUBE } else { 1 };
        let format = image::Format::Bgra8;
        image::Texture { width: 1, height: 1, levels: 1, sides, format, data: color.repeat(sides as usize) }
    }
}

/// All about the look of an effect.
pub struct Material<'a> {
    /// How it looks.
    pub look: &'a Look,
    /// Its textures. The technique decides which it needs.
    pub textures: &'a [(Slot, &'a TextureView)],
    /// What is past the edges of its base texture.
    pub tiling: Tiling,
    /// Whether it is seen from behind too.
    pub two_sided: bool,
}

/// An effect that is ready to be drawn.
pub enum Prepared<'a> {
    /// It is on the surface of something else. The geometry pass draws it, and lights fall on both.
    OnSurface(Object<'a>),
    /// It is drawn over the finished picture.
    Over(Layer<'a>),
}

/// How an effect changes the picture and its depth.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Mode {
    blend: BlendMode,
    tests_depth: bool,
    writes_depth: bool,
    two_sided: bool,
}

/// Prepares effects.
///
/// A clone is for another thread. Shaders that one of them has made ready, both have.
#[derive(Clone)]
pub struct EffectPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: Pipelines<(Technique, u64, Mode)>,
    frame: FrameBuffer,
    /// How to read all textures but the first.
    clamped: Sampler,
    repeated: Sampler,
}

impl<'a> EffectPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const EFFECTS: usize = 4;
        let group = groups.get(EFFECTS).ok_or_else(|| Error::Unsupported("a package without effects".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let sampler = |mode| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..SamplerDescriptor::default()
            })
        };
        Ok(Self {
            device: device.clone(),
            shaders: [numbered(&group.vertex), numbered(&group.pixel)],
            pipelines: Pipelines::default(),
            frame: frame.clone(),
            clamped: sampler(AddressMode::ClampToEdge),
            repeated: sampler(AddressMode::Repeat),
        })
    }

    /// Prepares an effect to be drawn. `depth` is that of what is already there.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it, or one that needs something that is not there.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        effect: &Material<'_>,
        pose: Pose<'_>,
        (view, lights): (&View, &Lights),
        depth: &Texture,
    ) -> Result<Prepared<'mesh>> {
        let &Material { look, two_sided, .. } = effect;
        let parts = Technique::new(look);
        let is_on_surface = parts.contains(Technique::DECAL);
        if is_on_surface && parts.contains(Technique::SOFT) {
            // It needs the depth of what is still being drawn.
            return Err(Error::Unsupported("an effect with soft edges on the surface of something else".into()));
        }
        let shaders = self.shaders(parts)?;
        let is_see_through = look.is_see_through();
        let mode = Mode {
            blend: BlendMode::new(look.blend, look.alpha * look.fade),
            tests_depth: look.features.contains(crate::Features::DEPTH_TEST),
            writes_depth: !is_see_through
                && look.features.contains(crate::Features::DEPTH_TEST | crate::Features::DEPTH_WRITE),
            two_sided,
        };
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, parts, mode)?;

        let tiled = self.frame.sampler(&self.device, effect.tiling);
        let sampler = |slot| match slot {
            0 => &tiled,
            slot if slot == Slot::Palette as u32 || slot == Slot::Environment as u32 => &self.clamped,
            _ => &self.repeated,
        };
        let depth = self.frame.depth_view(depth);
        let textures = effect.textures.iter().map(|&(slot, texture)| (slot as u32, texture));
        let textures: Vec<_> = textures.chain([(DEPTH_SLOT, &depth)]).collect();
        let resources = Resources { frame: &self.frame, constants: Vec::new(), textures: &textures, sampler: &sampler };
        let bind = |stage: usize, constants| {
            Resources { constants, ..resources }.bind(&self.device, &layouts[stage], &translations[stage])
        };

        let bound = bound(mesh, pose);
        let lamps = lamps_on(&lights.lamps, bound, MOST_ON_EFFECTS).into_iter().copied().collect();
        let near = Lights { lamps, masks: Vec::new(), ..*lights };
        let [vertex, pixel] = shaders;
        let [corner_material, pixel_material] = material(shaders, parts, look, view);
        let [_, bones_now] = BONES;
        let frames = look.sprites.iter().flat_map(|sprites| &sprites.frames).flat_map(Vec4::to_array).collect();
        let of_corners = vec![
            (group::MATERIAL, corner_material),
            (group::GEOMETRY, vertex_geometry(vertex, parts, pose.place, view)),
            (bones_now, bone_matrices(pose.bones)),
            (FRAMES, frames),
        ];
        let of_pixels = vec![
            (group::TECHNIQUE, technique(pixel, view)),
            (group::MATERIAL, pixel_material),
            (group::GEOMETRY, pixel_geometry(pixel, parts, look, pose.place, view, &near)),
        ];
        let groups = vec![bind(0, of_corners)?, bind(1, of_pixels)?];
        let distance = is_see_through.then(|| distance(view, bound));
        let drawing = Drawing { pipeline, groups };
        let stage = if mode.blend == BlendMode::Off { Stage::OnSurface } else { Stage::Mixed };
        Ok(if is_on_surface {
            Prepared::OnSurface(Object {
                depth: None,
                drawing,
                mesh,
                patches: Vec::new(),
                stage,
                bound: seen_bound(mesh, pose),
            })
        } else {
            Prepared::Over(Layer { drawing, mesh, distance })
        })
    }

    fn shaders(&self, technique: Technique) -> Result<[&'a Shader<'a>; 2]> {
        let find = |stage: usize, number| {
            let shader = self.shaders[stage].get(&number).copied();
            shader.ok_or_else(|| Error::Unsupported(format!("an effect with {technique:?}")))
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
        let translations = vec![
            translate_for_picture(&vertex, pixel.flat_inputs(), None)?,
            translate_for_picture(&pixel, 0, Some(DEPTH_SLOT))?,
        ];
        let compare = if mode.tests_depth { NEARER_OR_SAME } else { CompareFunction::Always };
        let is_on_surface = technique.contains(Technique::DECAL);
        let target = |(image, &format): (usize, &TextureFormat)| ColorTargetState {
            format,
            blend: mode.blend.state(),
            // Those on surfaces only change the color of these.
            write_mask: if image == 0 { ColorWrites::ALL } else { ColorWrites::empty() },
        };
        let formats: &[_] = if is_on_surface { &TARGET_FORMATS } else { &[LIGHT_FORMAT] };
        let targets: Vec<_> = formats.iter().enumerate().map(target).collect();
        let state = PipelineState {
            layout,
            two_sided: mode.two_sided,
            targets: &targets,
            depth: DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(mode.writes_depth),
                depth_compare: Some(compare),
                stencil: StencilState::default(),
                bias: if is_on_surface { DECAL_BIAS } else { DepthBiasState::default() },
            },
            depth_slot: Some(DEPTH_SLOT),
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}
