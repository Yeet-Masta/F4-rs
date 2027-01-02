//! Bends the picture behind things such as hot air, glass, and somebody who is hidden by a Stealth Boy.
//!
//! These things are not seen themselves. They say for each pixel from which other place of the picture it gets its color.

use f4_core::maths::Sphere;
use f4_formats::{
    material::{Surface, Tiling},
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
};
use glam::{Vec2, Vec3};
use wgpu::*;

use super::{Step, view};
use crate::{
    Features, FrameBuffer, View,
    camera::sees,
    effect_pass,
    geometry_pass::{DEPTH_FORMAT, new_target, use_world_depths},
    layer::seen_bound,
    light::LIGHT_FORMAT,
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pipelines, Pose, sampler},
    resources::{Constants, Resources, group},
    shader::{BONES, Error, Program, Result, translate},
    surface::{bone_matrices, matrix},
};

/// How something bends what is behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// What its mesh and material can do.
    pub features: Features,
    /// How far it bends, as the material says it (`fRefractionPower`).
    pub strength: f32,
    /// How much of that is left, from 0 to 1. Surfaces bend less when they are far away, and effects do not.
    pub fade: f32,
    /// Where its texture begins.
    pub uv_offset: Vec2,
    /// How often its texture is repeated.
    pub uv_scale: Vec2,
}

impl Look {
    /// The features of what belongs to this pass, and is not drawn by others.
    pub const BENDS: Features = Features::REFRACTION.union(Features::TEMPORARY_REFRACTION);

    /// That of a mesh with these features and the material.
    pub fn of_surface(features: Features, surface: &Surface) -> Self {
        let common = &surface.common;
        Self {
            features: features.with_surface(surface),
            strength: common.refraction_power,
            fade: 1.0,
            uv_offset: common.uv_offset,
            uv_scale: common.uv_scale,
        }
    }

    /// That of an effect.
    pub fn of_effect(look: &effect_pass::Look) -> Self {
        // Colors of corners do not count, and the game always takes the directions from the mesh.
        let without = Features::VERTEX_COLORS | Features::MODEL_SPACE_NORMALS;
        Self {
            features: look.features - without,
            strength: look.environment_scale,
            fade: 1.0,
            uv_offset: look.uv_offset,
            uv_scale: look.uv_scale,
        }
    }
}

/// The number of the shader for corners of something with these features.
pub fn technique(features: Features) -> u32 {
    const BENDS: u32 = 0x200;
    const TEXTURE: u32 = 0x2;
    let bits = [
        (0x1, features.contains(Features::VERTEX_COLORS)),
        (0x4, features.contains(Features::SKINNED)),
        (0x18, !features.contains(Features::MODEL_SPACE_NORMALS)),
        (0x400, features.contains(Features::REFRACTION_FALLOFF)),
        (0x800, features.contains(Features::REFRACTION_CLAMP)),
    ];
    bits.into_iter().filter(|(_, is_on)| *is_on).fold(BENDS | TEXTURE, |all, (bit, _)| all | bit)
}

/// What shaders for corners and for pixels know about the material. The numbers of their groups are those of the
/// constants.
pub fn of_material([vertex, pixel]: [&Shader<'_>; 2], look: &Look) -> [Vec<f32>; 2] {
    const TEXTURE_TRANSFORM: usize = 1;
    const STRENGTH: usize = 1;
    let mut of_corners = Constants::new(vertex, group::MATERIAL);
    of_corners.set(TEXTURE_TRANSFORM, &[look.uv_offset.x, look.uv_offset.y, look.uv_scale.x, look.uv_scale.y]);
    let mut of_pixels = Constants::new(pixel, group::MATERIAL);
    of_pixels.set(STRENGTH, &[look.strength]);
    [of_corners.values, of_pixels.values]
}

/// What the shader for corners knows about something at a place.
pub fn of_geometry(vertex: &Shader<'_>, look: &Look, pose: Pose<'_>, view: &View) -> Vec<f32> {
    const PLACE: usize = 0;
    /// Where the camera is for the mesh, and how much is left of what it does.
    const EYE: usize = 2;
    let mut constants = Constants::new(vertex, group::GEOMETRY);
    constants.set_matrix(PLACE, matrix(pose.place));
    let has_falloff = look.features.contains(Features::REFRACTION_FALLOFF);
    let eye = if has_falloff { pose.place.inverse().point(view.position) } else { Vec3::ZERO };
    constants.set(EYE, &eye.extend(look.fade).to_array());
    constants.values
}

/// Something that bends the picture, ready to be drawn.
pub struct Bending<'a> {
    drawing: Drawing,
    mesh: &'a Mesh,
    bound: Sphere,
}

/// What a texture is like whose red and green say how a surface bends.
#[derive(Clone, Copy)]
pub struct Directions<'a> {
    /// The texture that has the color of other things.
    pub texture: &'a TextureView,
    /// What is past its edges.
    pub tiling: Tiling,
}

/// Bends pictures.
pub struct BendPass<'a> {
    device: Device,
    frame: FrameBuffer,
    /// Shaders that write where the picture is bent.
    group: &'a ShaderGroup<'a>,
    pipelines: Pipelines<(u32, u64, bool, bool)>,
    /// Moves the pixels.
    bend: Step<'a>,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels.
    smooth: Sampler,
}

impl<'a> BendPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const DIRECTIONS: usize = 6;
        const BEND: usize = 23;
        let missing = || Error::Unsupported("a package without shaders that bend pictures".into());
        let sampler = |filter| {
            device.create_sampler(&SamplerDescriptor {
                mag_filter: filter,
                min_filter: filter,
                ..SamplerDescriptor::default()
            })
        };
        Ok(Self {
            device: device.clone(),
            frame: frame.clone(),
            group: groups.get(DIRECTIONS).ok_or_else(missing)?,
            pipelines: Pipelines::default(),
            bend: Step::new(device, groups, BEND, LIGHT_FORMAT)?,
            point: sampler(FilterMode::Nearest),
            smooth: sampler(FilterMode::Linear),
        })
    }

    /// Prepares something that bends what is behind it.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it.
    pub fn prepare<'mesh>(
        &self,
        mesh: &'mesh Mesh,
        look: &Look,
        directions: Directions<'_>,
        (pose, view): (Pose<'_>, &View),
    ) -> Result<Bending<'mesh>> {
        const TEXTURE: u32 = 1;
        let [_, bones] = BONES;
        let shaders = self.shaders(technique(look.features))?;
        let Pipeline { pipeline, layouts, translations } = self.pipeline(shaders, mesh.layout, look.features)?;
        let [material_of_corners, material_of_pixels] = of_material(shaders, look);
        let of_corners = vec![
            (group::MATERIAL, material_of_corners),
            (group::GEOMETRY, of_geometry(shaders[0], look, pose, view)),
            (bones, bone_matrices(pose.bones)),
        ];
        let of_pixels = vec![(group::MATERIAL, material_of_pixels)];
        let textures = [(TEXTURE, directions.texture)];
        let sampler = sampler(&self.device, directions.tiling);
        let sampler = |_| &sampler;
        let groups = [of_corners, of_pixels].into_iter().zip(layouts.iter().zip(&translations));
        let groups = groups.map(|(constants, (layout, translation))| {
            Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler }.bind(
                &self.device,
                layout,
                translation,
            )
        });
        let drawing = Drawing { pipeline, groups: groups.collect::<Result<_>>()? };
        Ok(Bending { drawing, mesh, bound: seen_bound(mesh, pose) })
    }

    /// The shaders for corners and for pixels.
    fn shaders(&self, technique: u32) -> Result<[&'a Shader<'a>; 2]> {
        /// What does not matter for pixels: bones, tangents, and how bending gets less at the borders.
        const ONLY_FOR_CORNERS: u32 = 0x414;
        let find = |shaders: &'a [Shader<'a>], number| {
            let shader = shaders.iter().find(|shader| shader.number == number);
            shader.ok_or_else(|| Error::Unsupported(format!("something that bends without the shader {number:#x}")))
        };
        Ok([find(&self.group.vertex, technique)?, find(&self.group.pixel, technique & !ONLY_FOR_CORNERS)?])
    }

    fn pipeline(&self, shaders: [&Shader<'_>; 2], layout: VertexLayout, features: Features) -> Result<Pipeline> {
        let two_sided = features.contains(Features::TWO_SIDED);
        let hides = features.contains(Features::REFRACTION_WRITES_DEPTH);
        let key = (shaders[0].number, layout.bits, two_sided, hides);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline);
        }
        let [vertex, pixel] = [Program::read(shaders[0].code)?, Program::read(shaders[1].code)?];
        let translations = vec![translate(&vertex, pixel.flat_inputs())?, translate(&pixel, 0)?];
        let depth = DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(hides),
            depth_compare: Some(CompareFunction::LessEqual),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        };
        let state = PipelineState { layout, two_sided, targets: &[LIGHT_FORMAT.into()], depth, depth_slot: None };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }

    /// Bends the picture that [`super::FinishPass::light`] has made where things are that do this and that the camera
    /// sees, and gives the new one back.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw(
        &self,
        commands: &mut CommandEncoder,
        picture: Texture,
        depth: &Texture,
        view: &View,
        things: &[Bending<'_>],
    ) -> Result<Texture> {
        /// The shader could give a color to what is bent. But it only does where the image of directions has a certain
        /// fourth part, and that image has three.
        const NO_TINT: [f32; 4] = [0.0; 4];
        /// Stay where you are.
        const STILL: Color = Color { r: 0.5, g: 0.5, b: 0.0, a: 0.0 };
        let planes = view.planes();
        let mut things = things.iter().filter(|thing| sees(&planes, thing.bound)).peekable();
        if things.peek().is_none() {
            return Ok(picture);
        }
        let new = || new_target(&self.device, picture.width(), picture.height(), LIGHT_FORMAT);
        let (directions, bent) = (self::view(&new()), new());
        let ops = Some(Operations { load: LoadOp::Load, store: StoreOp::Store });
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &directions,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(STILL), store: StoreOp::Store },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self::view(depth),
                depth_ops: ops,
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        use_world_depths(&mut pass, depth.size());
        things.for_each(|thing| thing.drawing.run(&mut pass, thing.mesh));
        drop(pass);

        let source = self::view(&picture);
        let sources = [(0, &source, &self.smooth), (1, &directions, &self.point)];
        let on = (&self.device, &self.frame, commands);
        self.bend.run(on, &self::view(&bent), [(0, NO_TINT)], &sources, &self.point)?;
        Ok(bent)
    }
}
