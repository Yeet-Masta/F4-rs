//! Darkens corners and places where things touch, as less light from all sides gets there.
//!
//! For each pixel of an image of half the size, a few others near it say whether something is in front of its surface.
//! As these are few, the result is mixed with that of the last pictures, and then blurred where it is equally far away.

use f4_core::settings::settings;
use f4_formats::shader::ShaderGroup;
use wgpu::*;

use crate::{
    View,
    geometry_pass::{Targets, depth_view},
    resources::{buffer, bytes},
    shader::{Binding, BindingKind, Error, Program, Result, STORAGE_FORMAT, Stage, translate},
};

settings! {
    /// How dark corners are.
    pub struct CornerLook {
        /// Whether they are dark at all.
        is_on: bool = Preferences("bSAOEnable:Display", true),
        /// How far something can be from a surface to darken it, in game units.
        radius: f32 = Ini("fSAORadius:Display", 108.2),
        /// How far in front of a surface it must be at least.
        bias: f32 = Ini("fSAOBias:Display", 0.6),
        /// How much it darkens.
        strength: f32 = Ini("fSAOIntensity:Display", 7.1),
    }
}

/// What the image with the distances consists of.
const DISTANCE_FORMAT: TextureFormat = TextureFormat::R32Float;
/// What the other images consist of: how much light there is, and the distance as two numbers.
const CORNER_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
/// How often the image with the distances gets smaller, with itself. Places far from a pixel are looked up in small ones.
const LEVELS: u32 = 5;

/// The size of the image that says how dark corners are, for a picture with this size.
pub fn half(size: [u32; 2]) -> [u32; 2] {
    size.map(|pixels| pixels / 2)
}

/// The constant for distances from the camera, for the shader that computes them from depths.
pub fn distances(view: &View) -> [f32; 4] {
    let [near, far] = view.depths;
    [near * far, near - far, far, 0.0]
}

/// The constants for the shader that looks for corners, for a picture with this size. The places where it looks are turned
/// by the angle, which should be another one from 0 to half a turn in each picture.
pub fn corners(size: [u32; 2], view: &View, look: &CornerLook, angle: f32) -> [[f32; 4]; 4] {
    let scale = [view.projection.x_axis.x, view.projection.y_axis.y];
    let [width, height] = half(size).map(|pixels| pixels as f32);
    let [exact_width, exact_height] = size.map(|pixels| pixels as f32 * 0.5);
    [
        [-2.0 / (width * scale[0]), -2.0 / (height * scale[1]), 1.0 / scale[0], 1.0 / scale[1]],
        [angle, look.radius, look.bias, look.strength],
        [exact_width, exact_height, 1.0 / exact_width, 1.0 / exact_height],
        // The parts of this and of the last image that the game draws into, which are less than all when it is slow.
        [1.0; 4],
    ]
}

/// The constant for the shaders that blur, for a picture with this size.
pub fn blur(size: [u32; 2]) -> [f32; 4] {
    let [width, height] = half(size).map(|pixels| pixels as f32);
    [width, height, 1.0 / width, 1.0 / height]
}

/// How many groups of threads each of the five shaders needs for a picture with this size: for distances, for smaller
/// images of them, for corners, and for blur to the sides and up and down.
pub fn threads(size: [u32; 2]) -> [[u32; 2]; 5] {
    /// How many pixels a group of the first two and of the third has in each direction.
    const SMALL: u32 = 8;
    const LARGE: u32 = 16;
    /// How many pixels a group blurs to the sides, and up and down.
    const BLURRED: [u32; 2] = [960, 540];
    let small = half(size);
    let [width, height] = small;
    [
        small.map(|pixels| pixels.div_ceil(SMALL)),
        size.map(|pixels| (pixels / 8).div_ceil(SMALL)),
        small.map(|pixels| pixels.div_ceil(LARGE)),
        [width.div_ceil(BLURRED[0]), height],
        [width, height.div_ceil(BLURRED[1])],
    ]
}

/// A shader that computes images without drawing.
struct Computation {
    pipeline: ComputePipeline,
    layout: BindGroupLayout,
    bindings: Vec<Binding>,
}

/// What a [`Computation`] reads and writes, in the order of their places.
struct Images<'a> {
    read: &'a [&'a TextureView],
    written: &'a [&'a TextureView],
}

impl Computation {
    /// Takes the shader of a group, which writes images with this format.
    fn new(device: &Device, groups: &[ShaderGroup<'_>], group: usize, format: TextureFormat) -> Result<Self> {
        let shader = groups.get(group).and_then(|group| group.compute.first());
        let missing = || Error::Unsupported(format!("a package without shaders in group {group}"));
        let translation = translate(&Program::read(shader.ok_or_else(missing)?.code)?, 0)?;
        let source = with_format(&translation.source, format)?;
        let entries: Vec<_> = translation
            .bindings
            .iter()
            .map(|binding| {
                // The first image that each of them reads has distances or depths, which cannot be smoothed.
                let mut entry = binding.layout_with_depth(Stage::Compute, Some(0));
                if let BindingType::StorageTexture { format: written, .. } = &mut entry.ty {
                    *written = format;
                }
                entry
            })
            .collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let module = device
            .create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(source.into()) });
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: None,
            compilation_options: PipelineCompilationOptions::default(),
            cache: None,
        });
        Ok(Self { pipeline, layout, bindings: translation.bindings })
    }

    fn run(
        &self,
        device: &Device,
        pass: &mut ComputePass<'_>,
        constants: &[f32],
        images: &Images<'_>,
        samplers: [&Sampler; 2],
        [columns, rows]: [u32; 2],
    ) -> Result<()> {
        let constants = buffer(device, &bytes(constants), BufferUsages::UNIFORM);
        let missing = || Error::Unsupported("a shader for corners that needs something else".to_owned());
        let [exact, smooth] = samplers;
        let entries = self.bindings.iter().map(|&Binding { number, slot, kind }| {
            let image = |list: &[&'_ TextureView]| list.get(slot as usize).copied().cloned().ok_or_else(missing);
            Ok((
                number,
                match kind {
                    BindingKind::Constants(_) => Bound::Constants,
                    BindingKind::Texture { .. } => Bound::Image(image(images.read)?),
                    BindingKind::StorageTexture => Bound::Image(image(images.written)?),
                    BindingKind::Sampler { .. } => Bound::Sampler(if slot == LAST { smooth } else { exact }),
                    BindingKind::Buffer | BindingKind::StorageBuffer => return Err(missing()),
                },
            ))
        });
        let entries = entries.collect::<Result<Vec<_>>>()?;
        let entries: Vec<_> = entries
            .iter()
            .map(|(binding, bound)| BindGroupEntry {
                binding: *binding,
                resource: match bound {
                    Bound::Constants => constants.as_entire_binding(),
                    Bound::Image(image) => BindingResource::TextureView(image),
                    Bound::Sampler(sampler) => BindingResource::Sampler(sampler),
                },
            })
            .collect();
        let descriptor = BindGroupDescriptor { label: None, layout: &self.layout, entries: &entries };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &device.create_bind_group(&descriptor), &[]);
        pass.dispatch_workgroups(columns, rows, 1);
        Ok(())
    }
}

/// Where the shader for corners finds the result for the last picture, which it reads between pixels.
const LAST: u32 = 2;

/// What is bound to a place.
enum Bound<'a> {
    Constants,
    Image(TextureView),
    Sampler(&'a Sampler),
}

/// A translated shader that writes images with another format than [`STORAGE_FORMAT`]. It reads between distances itself,
/// as not all graphics cards can do that for numbers with 32 bits.
fn with_format(source: &str, format: TextureFormat) -> Result<String> {
    const USUAL: &str = "rgba16float";
    const SAMPLED: &str = "textureSampleLevel(t0, s0, ";
    const BETWEEN: &str = "\
fn between(place: vec2<f32>, level: f32) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(t0, u32(level)));
    let exact = place * vec2<f32>(size) - 0.5;
    let part = exact - floor(exact);
    let first = clamp(vec2<i32>(floor(exact)), vec2<i32>(0), size - 1);
    let last = clamp(vec2<i32>(floor(exact)) + 1, vec2<i32>(0), size - 1);
    let above = mix(textureLoad(t0, first, u32(level)), textureLoad(t0, vec2<i32>(last.x, first.y), u32(level)), part.x);
    let below = mix(textureLoad(t0, vec2<i32>(first.x, last.y), u32(level)), textureLoad(t0, last, u32(level)), part.x);
    return mix(above, below, part.y);
}
";
    debug_assert_eq!(STORAGE_FORMAT, TextureFormat::Rgba16Float);
    let name = match format {
        DISTANCE_FORMAT => "r32float",
        CORNER_FORMAT => "rgba8unorm",
        _ => return Err(Error::Unsupported(format!("images of {format:?} for corners"))),
    };
    let source = source.replace(USUAL, name);
    if source.contains(SAMPLED) { Ok(source.replace(SAMPLED, "between(") + BETWEEN) } else { Ok(source) }
}

/// The images for pictures of one size.
struct Sizes {
    size: [u32; 2],
    /// How far away things are, in the size of the picture and in smaller ones.
    distances: TextureView,
    levels: [TextureView; LEVELS as usize],
    /// How much light there is in this and in the last picture, before the blur. They change places each time.
    corners: [TextureView; 2],
    half_blurred: TextureView,
    blurred: TextureView,
}

impl Sizes {
    fn new(device: &Device, commands: &mut CommandEncoder, size: [u32; 2]) -> Self {
        let image = |[width, height]: [u32; 2], mip_level_count, format, more| {
            device.create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING | more,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let whole = |image: &Texture| image.create_view(&TextureViewDescriptor::default());
        let distances = image(size, LEVELS, DISTANCE_FORMAT, TextureUsages::empty());
        let levels = std::array::from_fn(|level| {
            distances.create_view(&TextureViewDescriptor {
                base_mip_level: level as u32,
                mip_level_count: Some(1),
                ..TextureViewDescriptor::default()
            })
        });
        let small = |more| whole(&image(half(size), 1, CORNER_FORMAT, more));
        let corners = [(); 2].map(|()| small(TextureUsages::RENDER_ATTACHMENT));
        // Nothing is dark before the first picture, and all is far away.
        let clear = Operations { load: LoadOp::Clear(Color::WHITE), store: StoreOp::Store };
        let attachments = corners
            .each_ref()
            .map(|view| Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: clear }));
        drop(commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &attachments,
            ..RenderPassDescriptor::default()
        }));
        let [half_blurred, blurred] = [TextureUsages::empty(), TextureUsages::COPY_SRC].map(small);
        Self { size, distances: whole(&distances), levels, corners, half_blurred, blurred }
    }
}

/// Finds out how dark corners are.
pub struct CornerPass {
    device: Device,
    /// Computes distances from depths, and the first smaller images of them.
    distances: Computation,
    /// Computes the other smaller images.
    smaller: Computation,
    corners: Computation,
    to_the_sides: Computation,
    up_and_down: Computation,
    /// Reads a pixel as it is.
    point: Sampler,
    /// Reads between pixels.
    smooth: Sampler,
    sizes: Option<Sizes>,
}

/// Where the image of the speed of things is among those of the geometry pass.
const SPEED: usize = 5;
/// Where the image of the directions of surfaces is there.
const NORMAL: usize = 1;

impl CornerPass {
    /// Takes all groups of the game's shaders. One of them has groups of 972 threads, which the device must allow.
    ///
    /// # Errors
    ///
    /// If a shader is missing or cannot be translated.
    pub fn new(device: &Device, groups: &[ShaderGroup<'_>]) -> Result<Self> {
        // The game numbers these groups as it makes their objects.
        const DISTANCES: usize = 130;
        const SMALLER: usize = 131;
        const CORNERS: usize = 132;
        const TO_THE_SIDES: usize = 133;
        const UP_AND_DOWN: usize = 134;
        let computation = |group, format| Computation::new(device, groups, group, format);
        let sampler = |filter| {
            device.create_sampler(&SamplerDescriptor {
                mag_filter: filter,
                min_filter: filter,
                ..SamplerDescriptor::default()
            })
        };
        Ok(Self {
            distances: computation(DISTANCES, DISTANCE_FORMAT)?,
            smaller: computation(SMALLER, DISTANCE_FORMAT)?,
            corners: computation(CORNERS, CORNER_FORMAT)?,
            to_the_sides: computation(TO_THE_SIDES, CORNER_FORMAT)?,
            up_and_down: computation(UP_AND_DOWN, CORNER_FORMAT)?,
            point: sampler(FilterMode::Nearest),
            smooth: sampler(FilterMode::Linear),
            sizes: None,
            device: device.clone(),
        })
    }

    /// Finds out how dark corners are in what the geometry pass has drawn. See [`corners`] for the angle.
    ///
    /// The image has [`half`] the size. Its red says how much light there is, from 0 to 1. There is no image if corners are
    /// not to be dark, or if the picture is so small that it cannot get smaller four times.
    ///
    /// # Errors
    ///
    /// If a shader needs something that it did not need in the game.
    pub fn draw(
        &mut self,
        commands: &mut CommandEncoder,
        drawn: &Targets,
        view: &View,
        look: &CornerLook,
        angle: f32,
    ) -> Result<Option<TextureView>> {
        let size = [drawn.depth.width(), drawn.depth.height()];
        if !look.is_on || size.iter().any(|&pixels| pixels >> (LEVELS - 1) == 0) {
            return Ok(None);
        }
        if self.sizes.as_ref().is_none_or(|sizes| sizes.size != size) {
            self.sizes = Some(Sizes::new(&self.device, commands, size));
        }
        let Some(sizes) = &mut self.sizes else { return Ok(None) };
        sizes.corners.swap(0, 1);
        let Sizes { distances, levels, corners: [corners, last], half_blurred, blurred, .. } = &*sizes;
        let [first, second, third, fourth, fifth] = levels;
        let [normal, speed] =
            [NORMAL, SPEED].map(|image| drawn.images[image].create_view(&TextureViewDescriptor::default()));
        let depth = depth_view(&drawn.depth);
        let [threads_for_distances, threads_for_smaller, threads_for_corners, sides, up_and_down] = threads(size);

        let mut pass = commands.begin_compute_pass(&ComputePassDescriptor::default());
        let samplers = [&self.point, &self.smooth];
        let mut run = |step: &Computation, constants: &[f32], read: &[_], written: &[_], threads| {
            step.run(&self.device, &mut pass, constants, &Images { read, written }, samplers, threads)
        };
        let constants = self::distances(view);
        run(&self.distances, &constants, &[&depth], &[first, second, third], threads_for_distances)?;
        run(&self.smaller, &constants, &[third], &[fourth, fifth], threads_for_smaller)?;
        let constants = self::corners(size, view, look, angle);
        let images = [distances, &normal, last, &speed];
        run(&self.corners, constants.as_flattened(), &images, &[corners], threads_for_corners)?;
        let constants = blur(size);
        run(&self.to_the_sides, &constants, &[corners], &[half_blurred], sides)?;
        run(&self.up_and_down, &constants, &[half_blurred], &[blurred], up_and_down)?;
        Ok(Some(blurred.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_of_threads_cover_an_image() {
        assert_eq!(threads([1920, 1080]), [[120, 68], [30, 17], [60, 34], [1, 540], [960, 1]]);
        assert_eq!(threads([1922, 1082]), [[121, 68], [30, 17], [61, 34], [2, 541], [961, 2]]);
    }
}
