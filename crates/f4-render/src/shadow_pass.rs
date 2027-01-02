//! Shadows: images of how far away things are from a lamp or the sun. What is farther away than that gets no light.
//!
//! Lamps that shine in all directions have two images, one for each half of what is around them.

use f4_core::maths::{Frustum, Sphere, Transform};
use f4_formats::{
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
};
use glam::{Mat3, Mat4, Vec3};
use wgpu::*;

use crate::{
    Features, Frame, FrameBuffer, View,
    camera::sees,
    frame::Fog,
    geometry_pass::{Material, Slot},
    layer::bound,
    light::{CONE_WIDTH, Lamp, LampShape, SunPart},
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pipelines, Pose},
    resources::{Constants, Resources, group},
    shader::{BONES, Error, Program, Result, translate},
    surface::{Look, bone_matrices, matrix, threshold},
};

/// What there is to know about the shadows of a lamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// In a cone, how far from the lamp shadows begin.
    pub near: f32,
    /// How far things must be behind others to be in their shadow. This keeps them from having spots of their own shadow.
    pub bias: f32,
    /// Whether it is also there far from the camera.
    pub never_fades: bool,
}

/// How many pixels the images for shadows have on each side.
pub(crate) const SIZE: u32 = 2048;
/// How far from the camera lamps with shadows still are there.
pub(crate) const DISTANCE: f32 = 3000.0;
pub(crate) const FORMAT: TextureFormat = TextureFormat::Depth16Unorm;

impl Lamp {
    /// The sphere around where its light goes. The game moves its middle if a cone has another size, and keeps its radius.
    fn sphere(&self, scale: f32) -> Sphere {
        match self.shape {
            LampShape::Cone { .. } => {
                let Frustum { top, far, .. } = self.frustum();
                let middle = far * 0.5;
                let center = self.position + self.rotation.x_axis * middle * scale;
                Sphere { center, radius: middle.hypot(top * CONE_WIDTH * far) }
            }
            _ => Sphere { center: self.position, radius: self.radius },
        }
    }

    /// How many pixels of the images for shadows it uses on each side. Far away, it needs fewer.
    pub fn shadow_size(&self, from: Vec3) -> u32 {
        const HALF_AFTER: f32 = 750.0;
        const LEAST: u32 = 128;
        let Sphere { center, radius } = self.sphere(self.scale);
        let distance = (center.distance(from) - radius).max(0.0);
        ((SIZE as f32 / (distance / HALF_AFTER).exp2()) as u32).max(LEAST)
    }

    /// Whether it is there, as lamps with shadows are not when they are far away.
    pub(crate) fn is_near(&self, from: Vec3) -> bool {
        let Sphere { center, radius } = self.sphere(self.scale);
        let is_near = center.distance_squared(from) - radius * radius < DISTANCE * DISTANCE;
        is_near || self.shadow.is_some_and(|shadow| shadow.never_fades)
    }

    /// The cameras that see what throws its shadows.
    fn cameras(&self) -> Vec<View> {
        let camera = |rotation| {
            let place = Transform { rotation, translation: self.position, scale: 1.0 };
            View::new(&place, &self.frustum())
        };
        // Shaders for halves of the surroundings want distances from 0 to 1.
        let half = |rotation| {
            let camera = camera(rotation);
            View { view: Mat4::from_scale(Vec3::splat(1.0 / self.radius)) * camera.view, ..camera }
        };
        let Mat3 { x_axis: forward, y_axis: up, z_axis: right } = self.rotation;
        match self.shape {
            LampShape::Cone { .. } => vec![camera(self.rotation)],
            LampShape::HalfBall => vec![half(self.rotation)],
            LampShape::Ball | LampShape::Box { .. } => {
                vec![half(self.rotation), half(Mat3::from_cols(-forward, up, -right))]
            }
        }
    }
}

/// How the places of things become places in an image.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Projection {
    Flat,
    Half,
    /// Flat, and what is in front of the camera counts as being right at it.
    Sun,
}

/// The lower left corner of an image, with this width and height.
fn lower_left([width, height]: [u32; 2]) -> [f32; 4] {
    [0.0, SIZE as f32 - height as f32, width as f32, height as f32]
}

/// The number of the shaders for something. `None` if it throws no shadow.
fn technique(look: &Look, has_holes: bool) -> Option<u32> {
    const VERTEX_COLORS: u32 = 1;
    const TEXTURE: u32 = 2;
    const SKINNED: u32 = 4;
    const NORMALS_AND_TANGENTS: u32 = 0x18;
    const ALPHA_TEST: u32 = 0x80;
    const SHADOW: u32 = 0x4000;
    const NONE: Features = Features::TEMPORARY_REFRACTION
        .union(Features::REFRACTION)
        .union(Features::DECAL)
        .union(Features::DYNAMIC_DECAL);
    let has = |feature| look.features.contains(feature);
    if !has(Features::CAST_SHADOWS) || look.features.intersects(NONE) || look.blend.is_some() || look.alpha < 1.0 {
        return None;
    }
    let bits = [
        (VERTEX_COLORS, has(Features::VERTEX_COLORS)),
        (SKINNED, has(Features::SKINNED)),
        (NORMALS_AND_TANGENTS, !has(Features::MODEL_SPACE_NORMALS)),
        (ALPHA_TEST, has_holes),
    ];
    Some(bits.iter().filter(|(_, is_on)| *is_on).fold(SHADOW | TEXTURE, |all, (bit, _)| all | bit))
}

/// Something that throws shadows, ready to be drawn. It can be kept while others come and go.
pub struct Caster {
    /// One for each [`Projection`].
    drawings: [Drawing; 3],
    mesh: Mesh,
    bound: Sphere,
}

/// Draws the images for shadows.
///
/// A clone draws into the same images. It is for preparing things on another thread.
#[derive(Clone)]
pub struct ShadowPass<'a> {
    device: Device,
    group: &'a ShaderGroup<'a>,
    pipelines: Pipelines<(u32, Projection, u64, bool)>,
    /// Both images together, for shaders.
    pub(crate) image: TextureView,
    layers: [TextureView; 2],
    /// What the lamp sees that is drawn at the moment.
    frame: FrameBuffer,
}

impl<'a> ShadowPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>]) -> Result<Self> {
        const SHADERS: usize = 6;
        let group = groups.get(SHADERS).ok_or_else(|| Error::Unsupported("a package without shadows".into()))?;
        let images = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 2 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let layers = [0, 1].map(|layer| {
            images.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..TextureViewDescriptor::default()
            })
        });
        let image = images.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..TextureViewDescriptor::default()
        });
        let frame = FrameBuffer::new(device);
        Ok(Self { device: device.clone(), group, pipelines: Pipelines::default(), image, layers, frame })
    }

    /// The same pass with places for constants that it shares with others.
    #[must_use]
    pub(crate) fn sharing(self, frame: &FrameBuffer) -> Self {
        Self { frame: frame.beside(&self.device), ..self }
    }

    /// Prepares something at a place. The result is `None` if it throws no shadow.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it.
    pub fn prepare(
        &mut self,
        mesh: &Mesh,
        material: &Material<'_>,
        has_holes: bool,
        pose: Pose<'_>,
    ) -> Result<Option<Caster>> {
        let Some(technique) = technique(material.look, has_holes) else { return Ok(None) };
        let mut draw = |projection| self.drawing((technique, projection), mesh, material, pose);
        let drawings = [draw(Projection::Flat)?, draw(Projection::Half)?, draw(Projection::Sun)?];
        Ok(Some(Caster { drawings, mesh: mesh.clone(), bound: bound(mesh, pose) }))
    }

    fn drawing(
        &mut self,
        shader: (u32, Projection),
        mesh: &Mesh,
        material: &Material<'_>,
        pose: Pose<'_>,
    ) -> Result<Drawing> {
        const PLACE: usize = 0;
        /// Where pictures are on it.
        const TEXTURE_TRANSFORM: usize = 1;
        const LEAST_ALPHA: usize = 0;
        /// One divided by how far the image reaches, and which half is in it.
        const HALF: usize = 4;
        const PICTURE: u32 = 0;
        let look = material.look;
        let (vertex, pixel) = self.shaders(shader)?;
        let Pipeline { pipeline, layouts, translations } = self.pipeline(shader, mesh.layout, material.two_sided)?;
        let mut technique = Constants::new(vertex, group::TECHNIQUE);
        technique.set(HALF, &[1.0, 1.0]);
        let mut on_material = Constants::new(vertex, group::MATERIAL);
        on_material.set(TEXTURE_TRANSFORM, &[look.uv_offset.x, look.uv_offset.y, look.uv_scale.x, look.uv_scale.y]);
        let mut geometry = Constants::new(vertex, group::GEOMETRY);
        geometry.set_matrix(PLACE, matrix(pose.place));
        let [_, bones] = BONES;
        let mut constants = vec![vec![
            (group::TECHNIQUE, technique.values),
            (group::MATERIAL, on_material.values),
            (group::GEOMETRY, geometry.values),
            (bones, bone_matrices(pose.bones)),
        ]];
        constants.extend(pixel.map(|pixel| {
            let mut geometry = Constants::new(pixel, group::GEOMETRY);
            geometry.set(LEAST_ALPHA, &[threshold(look.alpha_threshold)]);
            vec![(group::GEOMETRY, geometry.values)]
        }));
        let color = material.textures.iter().find(|(slot, _)| *slot == Slot::Diffuse);
        let textures: Vec<_> = color.iter().map(|(_, texture)| (PICTURE, *texture)).collect();
        let sampler = self.frame.sampler(&self.device, material.tiling);
        let sampler = |_| &sampler;
        let groups =
            constants.into_iter().zip(&layouts).zip(&translations).map(|((constants, layout), translation)| {
                Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler }.bind(
                    &self.device,
                    layout,
                    translation,
                )
            });
        Ok(Drawing { groups: groups.collect::<Result<_>>()?, pipeline })
    }

    /// The shaders for corners and, if some pixels are left out, for pixels.
    fn shaders(&self, (technique, projection): (u32, Projection)) -> Result<(&'a Shader<'a>, Option<&'a Shader<'a>>)> {
        const HALF: u32 = 0x1_0000;
        const HAS_PIXELS: u32 = HALF | 0x80;
        /// What does not matter for pixels: bones and tangents.
        const ONLY_FOR_CORNERS: u32 = 0x14;
        const SUN: u32 = 0x8000;
        let projection = match projection {
            Projection::Flat => 0,
            Projection::Half => HALF,
            Projection::Sun => SUN,
        };
        let number = technique | projection;
        let find = |shaders: &'a [Shader<'a>], number| {
            let shader = shaders.iter().find(|shader| shader.number == number);
            shader.ok_or_else(|| Error::Unsupported(format!("a shadow without the shader {number:#x}")))
        };
        let pixel = (number & HAS_PIXELS != 0).then(|| find(&self.group.pixel, number & !ONLY_FOR_CORNERS));
        Ok((find(&self.group.vertex, number)?, pixel.transpose()?))
    }

    fn pipeline(&mut self, shader: (u32, Projection), layout: VertexLayout, two_sided: bool) -> Result<Pipeline> {
        /// Makes things a little farther away, the more they are seen from the side.
        const BIAS: DepthBiasState = DepthBiasState { constant: 12, slope_scale: 6.0, clamp: 0.0 };
        let key = (shader.0, shader.1, layout.bits, two_sided);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline);
        }
        let (vertex, pixel) = self.shaders(shader)?;
        let vertex = Program::read(vertex.code)?;
        let pixel = pixel.map(|pixel| Program::read(pixel.code)).transpose()?;
        let mut translations = vec![translate(&vertex, pixel.as_ref().map_or(0, Program::flat_inputs))?];
        translations.extend(pixel.map(|pixel| translate(&pixel, 0)).transpose()?);
        let depth = DepthStencilState {
            format: FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::LessEqual),
            stencil: StencilState::default(),
            bias: BIAS,
        };
        let state = PipelineState { layout, two_sided, targets: &[], depth, depth_slot: None };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }

    /// Draws the images for a lamp, in place of those of the last one.
    pub(crate) fn draw(
        &self,
        device: &Device,
        commands: &mut CommandEncoder,
        lamp: &Lamp,
        from: Vec3,
        casters: &[&Caster],
    ) {
        let Sphere { center, radius } = lamp.sphere(1.0);
        let near = |caster: &&Caster| caster.bound.center.distance(center) < caster.bound.radius + radius;
        let near: Vec<_> = casters.iter().copied().filter(near).collect();
        let size = [lamp.shadow_size(from); 2];
        let is_cone = matches!(lamp.shape, LampShape::Cone { .. });
        let projection = if is_cone { Projection::Flat } else { Projection::Half };
        for (view, layer) in lamp.cameras().iter().zip(&self.layers) {
            self.draw_image(device, commands, (layer, lower_left(size)), (view, projection), &near);
        }
    }

    /// Draws the images for the sun, in place of those of the last lamp.
    pub(crate) fn draw_sun(
        &self,
        device: &Device,
        commands: &mut CommandEncoder,
        parts: &[SunPart; 2],
        casters: &[&Caster],
    ) {
        for (part, layer) in parts.iter().zip(&self.layers) {
            let inside = casters.iter().copied().filter(|caster| part.sees(&caster.bound)).collect::<Vec<_>>();
            self.draw_image(
                device,
                commands,
                (layer, lower_left(part.size)),
                (&part.camera(), Projection::Sun),
                &inside,
            );
        }
    }

    /// Draws what a camera without a perspective sees into all of a square image of another pass.
    pub(crate) fn draw_into(
        &self,
        device: &Device,
        commands: &mut CommandEncoder,
        (image, size): (&TextureView, u32),
        view: &View,
        casters: &[&Caster],
    ) {
        let planes = view.planes();
        let inside = casters.iter().copied().filter(|caster| sees(&planes, caster.bound)).collect::<Vec<_>>();
        let whole = [0.0, 0.0, size as f32, size as f32];
        self.draw_image(device, commands, (image, whole), (view, Projection::Flat), &inside);
    }

    /// Draws an image into an area, which has its upper left corner, its width and its height.
    fn draw_image(
        &self,
        device: &Device,
        commands: &mut CommandEncoder,
        (layer, [left, top, width, height]): (&TextureView, [f32; 4]),
        (view, projection): (&View, Projection),
        casters: &[&Caster],
    ) {
        self.frame.set_later(device, commands, &Frame::still(view, Fog::default()));
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: layer,
                depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Store }),
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        pass.set_viewport(left, top, width, height, 0.0, 1.0);
        for caster in casters {
            caster.drawings[projection as usize].run(&mut pass, &caster.mesh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADOW: Option<Shadow> = Some(Shadow { near: 1.0, bias: 1.0, never_fades: false });

    #[test]
    fn far_lamps_need_smaller_images() {
        let lamp = Lamp { radius: 250.0, shadow: SHADOW, ..Lamp::default() };
        for (distance, size) in [(0.0, 2048), (250.0, 2048), (1000.0, 1024), (1750.0, 512), (2500.0, 256), (9e3, 128)] {
            assert_eq!(lamp.shadow_size(Vec3::X * distance), size, "{distance}");
        }
    }

    #[test]
    fn far_lamps_with_shadows_are_gone() {
        let endless = Some(Shadow { never_fades: true, ..SHADOW.unwrap() });
        let ball = Lamp { radius: 1.0, shadow: SHADOW, ..Lamp::default() };
        let cone = Lamp { shape: LampShape::Cone { angle: 1.0, power: 1.0 }, ..ball };
        for (lamp, near, far) in [
            (ball, true, false),
            (cone, true, false),
            (Lamp { shadow: endless, ..ball }, true, true),
            // The original has these off, near ones too.
            (Lamp { shadow: endless, ..cone }, true, true),
        ] {
            assert_eq!([2990.0, 3010.0].map(|distance| lamp.is_near(Vec3::Y * distance)), [near, far], "{lamp:?}");
        }
    }

    #[test]
    fn only_solid_things_throw_shadows() {
        use f4_formats::material::{Blend, Surface};

        let look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
        let look = Look { features: Features::CAST_SHADOWS, ..look };
        let with = |features| Look { features: Features::CAST_SHADOWS | features, ..look.clone() };
        assert_eq!(technique(&look, false), Some(0x401a));
        assert_eq!(technique(&look, true), Some(0x409a));
        assert_eq!(technique(&with(Features::SKINNED | Features::VERTEX_COLORS), false), Some(0x401f));
        assert_eq!(technique(&with(Features::MODEL_SPACE_NORMALS), false), Some(0x4002));
        let blend = Some(Blend { source: 6, destination: 7 });
        for look in [
            Look { features: Features::empty(), ..look.clone() },
            with(Features::DECAL),
            with(Features::DYNAMIC_DECAL),
            with(Features::REFRACTION),
            with(Features::TEMPORARY_REFRACTION),
            Look { blend, ..look.clone() },
            Look { alpha: 0.5, ..look.clone() },
        ] {
            assert_eq!(technique(&look, false), None);
        }
    }
}
