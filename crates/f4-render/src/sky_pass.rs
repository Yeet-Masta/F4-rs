//! Draws the sky behind everything else.

use std::collections::HashMap;

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
    texture::{Format, Texture as Image},
};
use glam::{Vec2, Vec3, Vec4, Vec4Swizzles};
use wgpu::*;

use crate::{
    FrameBuffer, View,
    blend::BlendMode,
    depths::{DEPTH_FORMAT, NEARER_OR_SAME, use_world_depths},
    frame::{linear, rows},
    geometry_pass::new_target,
    layer::Layer,
    light::LIGHT_FORMAT,
    mesh::{Drawing, Mesh, Pipeline, PipelineState},
    resources::{Constants, Resources, group},
    shader::{Error, Program, Result, translate_for_picture},
    surface::matrix,
    texture::upload,
};

/// What something in the sky is. The numbers are those of the game's shaders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The color of the sky itself.
    Dome = 1,
    /// Stars.
    Stars = 3,
    /// The sun.
    Sun = 4,
    /// A layer of clouds.
    Clouds = 5,
    /// The light around the sun. Nothing hides parts of it.
    Glare = 8,
}

/// What is drawn where the sun is not hidden, to count it.
const COUNT: u32 = 0;
/// The format of the image with what is counted.
const COUNT_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// How something in the sky looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// What it is.
    pub kind: Kind,
    /// The colors that the red, the green and the blue of a corner stand for, and how much they hide.
    pub colors: [Vec4; 3],
    /// How far its texture has moved.
    pub offset: Vec2,
    /// A factor for its brightness from the look of the whole image (`IMGS`). Nothing changes if it is 0.
    pub image_strength: f32,
}

/// The constants of the shaders for corners and for pixels. `place` is relative to the camera.
pub fn constants([vertex, pixel]: [&Shader<'_>; 2], look: &Look, place: &Transform, view: &View) -> [Vec<f32>; 2] {
    const PLACE_IN_PICTURE: usize = 0;
    const WORLD: usize = 1;
    const COLORS: usize = 2;
    const OFFSET: usize = 4;
    const NUMBERS: usize = 0;
    let mut of_corners = Constants::new(vertex, group::GEOMETRY);
    let world = matrix(place);
    of_corners.set_matrix(PLACE_IN_PICTURE, view.combined() * world);
    let [x, y, z, _] = rows(world).map(|row| row.to_array());
    of_corners.set(WORLD, [x, y, z].as_flattened());
    let colors = look.colors.map(|color| linear(color.xyz()).extend(color.w).to_array());
    of_corners.set(COLORS, colors.as_flattened());
    of_corners.set(OFFSET, &look.offset.to_array());
    let mut of_pixels = Constants::new(pixel, group::GEOMETRY);
    let strength = if look.kind == Kind::Glare { 0.0 } else { look.image_strength };
    of_pixels.set(NUMBERS, &[0.0, strength]);
    [of_corners.values, of_pixels.values]
}

/// Prepares what there is in the sky.
pub struct SkyPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(u32, u64), Pipeline>,
    frame: FrameBuffer,
    /// Shades that are different for pixels next to each other. They hide the steps between colors.
    pattern: TextureView,
    smooth: Sampler,
    sharp: Sampler,
}

/// The side of the pattern in pixels.
const PATTERN: u32 = 8;

/// The values of the pattern: each square of 2, 4 or 8 pixels has all shades in about the same amount.
fn pattern() -> impl Iterator<Item = u8> {
    let pixels = (0..PATTERN).flat_map(|y| (0..PATTERN).map(move |x| (x, y)));
    pixels.map(|(x, y)| {
        let parts = (0..PATTERN.ilog2()).map(|bit| ((x ^ y) >> bit & 1) * 2 + (y >> bit & 1));
        parts.fold(0, |value, part| value * 4 + part as u8)
    })
}

impl<'a> SkyPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If there are none for the sky.
    pub fn new(device: &Device, queue: &Queue, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const SKY: usize = 3;
        let group = groups.get(SKY).ok_or_else(|| Error::Unsupported("a package without a sky".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let sampler = |filter| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: AddressMode::Repeat,
                address_mode_v: AddressMode::Repeat,
                mag_filter: filter,
                min_filter: filter,
                ..SamplerDescriptor::default()
            })
        };
        let data = pattern().flat_map(|value| [value; 4]).collect();
        let (width, height) = (PATTERN, PATTERN);
        let pattern = Image { width, height, levels: 1, sides: 1, format: Format::Bgra8, data };
        Ok(Self {
            device: device.clone(),
            shaders: [numbered(&group.vertex), numbered(&group.pixel)],
            pipelines: HashMap::new(),
            frame: frame.clone(),
            pattern: upload(device, queue, &pattern, false),
            smooth: sampler(FilterMode::Linear),
            sharp: sampler(FilterMode::Nearest),
        })
    }

    /// Prepares something in the sky to be drawn. Its place is relative to the camera, which the sky moves with.
    ///
    /// The sky is only seen where nothing else was drawn before.
    ///
    /// # Errors
    ///
    /// If it needs a texture and there is none.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh Mesh,
        look: &Look,
        texture: Option<&TextureView>,
        place: &Transform,
        view: &View,
    ) -> Result<Layer<'mesh>> {
        let drawing = self.drawing(look.kind as u32, mesh.layout, (look, texture), place, view)?;
        Ok(Layer { drawing, mesh, distance: None })
    }

    /// Draws the middle of the sun in black into a new white image, where nothing in `depth` hides it.
    ///
    /// # Errors
    ///
    /// If the game's shaders for it cannot be used.
    pub fn draw_visible_sun(
        &mut self,
        commands: &mut CommandEncoder,
        sun: &Mesh,
        place: &Transform,
        view: &View,
        depth: &Texture,
    ) -> Result<Texture> {
        /// How much of the sun counts.
        const MIDDLE: f32 = 0.04;
        let look = Look { kind: Kind::Sun, colors: [Vec4::ZERO; 3], offset: Vec2::ZERO, image_strength: 0.0 };
        let place = Transform { scale: place.scale * MIDDLE, ..*place };
        let drawing = self.drawing(COUNT, sun.layout, (&look, None), &place, view)?;
        let image = new_target(&self.device, depth.width(), depth.height(), COUNT_FORMAT);
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &image.create_view(&TextureViewDescriptor::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::WHITE), store: StoreOp::Store },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &depth.create_view(&TextureViewDescriptor::default()),
                depth_ops: None,
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        use_world_depths(&mut pass, depth.size());
        drawing.run(&mut pass, sun);
        drop(pass);
        Ok(image)
    }

    fn drawing(
        &mut self,
        number: u32,
        layout: VertexLayout,
        (look, texture): (&Look, Option<&TextureView>),
        place: &Transform,
        view: &View,
    ) -> Result<Drawing> {
        const BASE: u32 = 0;
        const PATTERN: u32 = 2;
        let missing = || Error::Unsupported(format!("a sky without the shader {number}"));
        let find = |stage: usize| self.shaders[stage].get(&number).copied().ok_or_else(missing);
        let shaders = [find(0)?, find(1)?];
        let Pipeline { pipeline, layouts, translations } = self.pipeline(number, shaders, layout)?;
        let textures: Vec<_> =
            texture.map(|texture| (BASE, texture)).into_iter().chain([(PATTERN, &self.pattern)]).collect();
        let sampler = |slot| if slot == PATTERN { &self.sharp } else { &self.smooth };
        let of_stages = constants(shaders, look, place, view);
        let groups =
            of_stages.into_iter().zip(layouts.iter().zip(&translations)).map(|(numbers, (layout, translation))| {
                let constants = vec![(group::GEOMETRY, numbers)];
                let resources = Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler };
                resources.bind(&self.device, layout, translation)
            });
        Ok(Drawing { pipeline, groups: groups.collect::<Result<_>>()? })
    }

    fn pipeline(&mut self, number: u32, shaders: [&Shader<'_>; 2], layout: VertexLayout) -> Result<Pipeline> {
        const GLARE: u32 = Kind::Glare as u32;
        const CLOUDS: u32 = Kind::Clouds as u32;
        const DOME: u32 = Kind::Dome as u32;
        let key = (number, layout.bits);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline.clone());
        }
        let [vertex, pixel] = [Program::read(shaders[0].code)?, Program::read(shaders[1].code)?];
        let translations =
            vec![translate_for_picture(&vertex, pixel.flat_inputs(), None)?, translate_for_picture(&pixel, 0, None)?];
        let blend = match number {
            COUNT | DOME => BlendMode::Off,
            CLOUDS => BlendMode::Standard,
            _ => BlendMode::Additive,
        };
        let target = ColorTargetState {
            format: if number == COUNT { COUNT_FORMAT } else { LIGHT_FORMAT },
            blend: blend.state(),
            write_mask: ColorWrites::ALL,
        };
        let state = PipelineState {
            layout,
            two_sided: false,
            targets: &[target],
            depth: DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(if number == GLARE { CompareFunction::Always } else { NEARER_OR_SAME }),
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

/// A square that shows the sun or its glare from the front. `half` is half of its side.
pub fn square(device: &Device, half: f32) -> Mesh {
    /// The place with 32 bits at 0, the place in the texture at 4, and the color at 5, in units of 4 bytes.
    const LAYOUT: VertexLayout = VertexLayout { bits: 6 | 4 << 8 | 5 << 24 | 1 << 44 | 1 << 45 | 1 << 49 | 1 << 54 };
    /// The number 1 with 16 bits.
    const ONE: u16 = 0x3c00;
    /// Red stands for the first color.
    const RED: [u8; 4] = [255, 0, 0, 255];
    let corners = [[0, 0], [0, ONE], [ONE, 0], [ONE, ONE]].into_iter().flat_map(|[right, down]| {
        let side = |is_far| if is_far { half } else { -half };
        let place = [side(right == ONE), side(down == 0), 0.0, 1.0].map(f32::to_le_bytes);
        let in_texture = [right, down].map(u16::to_le_bytes);
        [place.as_flattened(), in_texture.as_flattened(), &RED].concat()
    });
    let bound = Sphere { center: Vec3::ZERO, radius: half * 2.0_f32.sqrt() };
    Mesh::from_corners(device, &corners.collect::<Vec<_>>(), &[[0, 1, 2], [2, 1, 3]], LAYOUT, bound)
}

/// A factor for the size of the glare when so many pixels of the middle of the sun are there to see.
///
/// The original takes up to a fourth of a second to get there.
pub fn glare_size(pixels: usize) -> f32 {
    /// More do not count.
    const MOST: usize = 1500;
    /// With less there is none.
    const LEAST: f32 = 0.25;
    let size = (pixels.min(MOST) as f32 / MOST as f32).powi(2);
    if size < LEAST { 0.0 } else { size }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_has_all_shades_everywhere() {
        let values: Vec<_> = pattern().collect();
        assert_eq!(values[..8], [0, 32, 8, 40, 2, 34, 10, 42]);
        assert_eq!(values.iter().step_by(8).copied().collect::<Vec<_>>(), [0, 48, 12, 60, 3, 51, 15, 63]);
        let mut sorted = values;
        sorted.sort_unstable();
        assert_eq!(sorted, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn hidden_suns_have_no_glare() {
        assert_eq!([0, 749, 750, 1500, 9000].map(glare_size), [0.0, 0.0, 0.25, 1.0, 1.0]);
    }
}
