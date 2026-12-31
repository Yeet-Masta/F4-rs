use std::collections::HashMap;

use f4_core::maths::Sphere;
use f4_formats::{
    material::{Blend, Tiling},
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
    texture as image,
};
use wgpu::*;

use super::{
    Look, Technique,
    look::{material, pixel_geometry, reaches, technique, vertex_geometry},
};
use crate::{
    FrameBuffer, View,
    geometry_pass::{DEPTH_FORMAT, depth_view, use_world_depths},
    light::{LIGHT_FORMAT, Lights},
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pose, sampler},
    resources::{Resources, group},
    shader::{BONES, Error, Program, Result, translate},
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
pub struct Effect<'a> {
    drawing: Drawing,
    mesh: &'a Mesh,
    /// How far away it is, if what is behind it must be drawn before.
    distance: Option<f32>,
}

/// How an effect changes the picture and its depth.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Mode {
    blend: BlendMode,
    tests_depth: bool,
    writes_depth: bool,
    two_sided: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum BlendMode {
    /// It replaces what is there.
    Off,
    Standard,
    Additive,
    Multiplied,
    /// Its color was multiplied with its alpha before.
    Premultiplied,
}

impl BlendMode {
    /// The game knows only these few of all pairs of factors, and takes no other.
    fn new(look: &Look) -> Self {
        const ONE: u32 = 0;
        const ZERO: u32 = 1;
        const SOURCE_COLOR: u32 = 2;
        const DESTINATION_COLOR: u32 = 4;
        const SOURCE_ALPHA: u32 = 6;
        const ONE_MINUS_SOURCE_ALPHA: u32 = 7;
        const ONE_MINUS_DESTINATION_ALPHA: u32 = 9;
        match look.blend.map(|Blend { source, destination }| (source, destination)) {
            None if look.alpha * look.fade < 1.0 => Self::Standard,
            Some((SOURCE_ALPHA, ONE_MINUS_SOURCE_ALPHA)) => Self::Standard,
            Some((SOURCE_ALPHA | ONE, ONE) | (SOURCE_ALPHA, ONE_MINUS_DESTINATION_ALPHA)) => Self::Additive,
            Some((ZERO, SOURCE_COLOR) | (DESTINATION_COLOR, ZERO)) => Self::Multiplied,
            Some((ONE, ONE_MINUS_SOURCE_ALPHA)) => Self::Premultiplied,
            _ => Self::Off,
        }
    }

    fn state(self) -> Option<BlendState> {
        let (src_factor, dst_factor) = match self {
            Self::Off => return None,
            Self::Standard => (BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha),
            Self::Additive => (BlendFactor::SrcAlpha, BlendFactor::One),
            Self::Multiplied => (BlendFactor::Dst, BlendFactor::Zero),
            Self::Premultiplied => (BlendFactor::One, BlendFactor::OneMinusSrcAlpha),
        };
        // The picture has no alpha.
        let component = BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
        Some(BlendState { color: component, alpha: component })
    }
}

/// Draws effects.
pub struct EffectPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(Technique, u64, Mode), Pipeline>,
    frame: FrameBuffer,
    /// How to read all textures but the first.
    clamped: Sampler,
    repeated: Sampler,
}

impl<'a> EffectPass<'a> {
    /// Takes all groups of the game's shaders.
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
            pipelines: HashMap::new(),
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
    ) -> Result<Effect<'mesh>> {
        let &Material { look, two_sided, .. } = effect;
        let parts = Technique::new(look);
        if parts.contains(Technique::DECAL) {
            return Err(Error::Unsupported("an effect on the surface of something else".into()));
        }
        let shaders = self.shaders(parts)?;
        let is_see_through = look.is_see_through();
        let mode = Mode {
            blend: BlendMode::new(look),
            tests_depth: look.features.contains(crate::Features::DEPTH_TEST),
            writes_depth: !is_see_through
                && look.features.contains(crate::Features::DEPTH_TEST | crate::Features::DEPTH_WRITE),
            two_sided,
        };
        let Pipeline { pipeline, layouts, translations } = self.pipeline(mesh.layout, parts, mode)?;

        let tiled = sampler(&self.device, effect.tiling);
        let sampler = |slot| match slot {
            0 => &tiled,
            slot if slot == Slot::Palette as u32 || slot == Slot::Environment as u32 => &self.clamped,
            _ => &self.repeated,
        };
        let depth = depth_view(depth);
        let textures = effect.textures.iter().map(|&(slot, texture)| (slot as u32, texture));
        let textures: Vec<_> = textures.chain([(DEPTH_SLOT, &depth)]).collect();
        let resources = Resources { frame: &self.frame, constants: Vec::new(), textures: &textures, sampler: &sampler };
        let bind = |stage: usize, constants| {
            Resources { constants, ..resources }.bind(&self.device, &layouts[stage], &translations[stage])
        };

        let bound =
            Sphere { center: pose.place.point(mesh.bound.center), radius: mesh.bound.radius * pose.place.scale };
        let lamps = lights.lamps.iter().filter(|lamp| reaches(lamp, bound.center, bound.radius)).copied().collect();
        let near = Lights { lamps, ..*lights };
        let [vertex, pixel] = shaders;
        let [corner_material, pixel_material] = material(shaders, parts, look, view);
        let [_, bones_now] = BONES;
        let of_corners = vec![
            (group::MATERIAL, corner_material),
            (group::GEOMETRY, vertex_geometry(vertex, parts, pose.place, view)),
            (bones_now, bone_matrices(pose.bones)),
        ];
        let of_pixels = vec![
            (group::TECHNIQUE, technique(pixel, view)),
            (group::MATERIAL, pixel_material),
            (group::GEOMETRY, pixel_geometry(pixel, parts, look, pose.place, view, &near)),
        ];
        let groups = vec![bind(0, of_corners)?, bind(1, of_pixels)?];
        let ahead = view.view.row(2).truncate();
        let distance = is_see_through.then(|| ahead.dot(bound.center - view.position));
        Ok(Effect { drawing: Drawing { pipeline, groups }, mesh, distance })
    }

    /// Draws effects into a picture: first those that hide what is behind them, then the others from far to near.
    pub fn draw(&self, commands: &mut CommandEncoder, image: &Texture, depth: &Texture, effects: &[Effect<'_>]) {
        let image = image.create_view(&TextureViewDescriptor::default());
        let whole_depth = depth.create_view(&TextureViewDescriptor::default());
        let (mut see_through, solid): (Vec<_>, Vec<_>) = effects.iter().partition(|effect| effect.distance.is_some());
        see_through.sort_by(|a, b| b.distance.partial_cmp(&a.distance).unwrap_or(std::cmp::Ordering::Equal));
        for (effects, depth_ops) in
            [(solid, Some(Operations { load: LoadOp::Load, store: StoreOp::Store })), (see_through, None)]
        {
            let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &image,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &whole_depth,
                    depth_ops,
                    stencil_ops: None,
                }),
                ..RenderPassDescriptor::default()
            });
            use_world_depths(&mut pass, depth.size());
            for effect in effects {
                effect.drawing.run(&mut pass, effect.mesh);
            }
        }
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
            return Ok(pipeline.clone());
        }
        let [vertex, pixel] = self.shaders(technique)?;
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        let translations = vec![translate(&vertex, pixel.flat_inputs())?, translate(&pixel, 0)?];
        let compare = if mode.tests_depth { CompareFunction::LessEqual } else { CompareFunction::Always };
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
                depth_write_enabled: Some(mode.writes_depth),
                depth_compare: Some(compare),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            },
            depth_slot: Some(DEPTH_SLOT),
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}
