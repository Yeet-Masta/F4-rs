use std::{collections::HashMap, ptr};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
    texture as image,
};
use glam::{Mat3, Vec3, Vec4};
use wgpu::*;

use super::moving::{Moving, Outliner};
use crate::{
    Frame, FrameBuffer,
    blend::BlendMode,
    camera::sees,
    depths::{self, BEHIND_OR_SAME, DEPTH_FORMAT, FROM_PLACE, use_world_depths},
    geometry_pass::{TARGET_FORMATS, Targets},
    light::{Lamp, LampShape},
    mesh::{Pipeline, PipelineState},
    resources::{Constants, Given, Group, Stretch, buffer, bytes, group, new_buffer},
    shader::{Binding, BindingKind, Error, Program, Result, Stage, translate, translate_for_picture},
};

/// What a texture is for. The numbers are those that the pass's shaders have for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// How high it is, for marks with a [`Relief`].
    Height = 2,
    /// Colors, and how solid they are.
    Color = 9,
    /// Where the surface faces.
    Normal = 11,
    /// Strength of reflections and smoothness.
    SmoothSpecular = 12,
}

impl Slot {
    /// Whether the texture has colors, which graphics cards must convert.
    pub fn has_colors(self) -> bool {
        self == Self::Color
    }

    /// The one pixel that is there instead if a mark names no texture, or one that cannot be read.
    pub fn substitute(self) -> image::Texture {
        /// Blue, green, red and how solid it is.
        const NOTHING: [u8; 4] = [0; 4];
        const BLACK: [u8; 4] = [0, 0, 0, 255];
        const FLAT: [u8; 4] = [255, 128, 128, 255];
        const WHITE: [u8; 4] = [255; 4];
        let color = match self {
            Self::Height => WHITE,
            Self::Color => NOTHING,
            Self::Normal => FLAT,
            Self::SmoothSpecular => BLACK,
        };
        image::Texture { width: 1, height: 1, levels: 1, sides: 1, format: image::Format::Bgra8, data: color.to_vec() }
    }
}

/// How marks look, without their textures.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// How deep they look, if they have a texture for it.
    pub relief: Option<Relief>,
    /// Whether they darken the color of what they are on, and do not hide it.
    pub multiplies: bool,
}

/// How deep something flat looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Relief {
    /// How deep it is, where 1 is a tenth of its width.
    pub scale: f32,
    /// How many steps are taken to find what one sees. There are at least 16 and at most 72.
    pub steps: u8,
    /// Whether it throws shadows on itself.
    pub has_shadows: bool,
}

/// All about the look of marks. Those with the same one are drawn together if they follow each other.
#[derive(Clone, Copy, Debug)]
pub struct Material<'a> {
    /// How they look.
    pub look: Look,
    /// Their textures. Only a [`Relief`] needs [`Slot::Height`].
    pub textures: &'a [(Slot, &'a TextureView)],
}

/// A mark of a hit.
#[derive(Clone, Copy, Debug)]
pub struct Mark<'a> {
    /// What it looks like.
    pub material: &'a Material<'a>,
    /// The middle of its box, as the thing sees it that it is on.
    pub place: Vec3,
    /// How the box is turned: the picture is in the plane of x and y, and z points into the surface.
    pub rotation: Mat3,
    /// The size of the box in the world.
    pub size: Vec3,
    /// Which quarter of its picture it shows, from the top left in rows, or else all of it.
    pub quarter: Option<u8>,
    /// How visible it is, from 0 to 1.
    pub visibility: f32,
    /// The number of the thing that it is on, if that moves.
    pub on: Option<usize>,
    /// Where the light goes that throws shadows in its [`Relief`]. It has no shadows if this is zero.
    pub light: Vec3,
}

/// Where the light goes at a place in a room, for the shadows of a [`Relief`]: that of the closest lamp which reaches it.
/// Outside, it is that of the sun.
pub fn light_from_lamps(lamps: &[Lamp], place: Vec3) -> Vec3 {
    let all_around = lamps.iter().filter(|lamp| lamp.shape == LampShape::Ball);
    let ways = all_around.map(|lamp| (place - lamp.position, lamp.radius));
    let reaching = ways.filter(|(way, radius)| way.length_squared() < radius * radius);
    let closest = reaching.min_by(|(a, _), (b, _)| a.length_squared().total_cmp(&b.length_squared()));
    closest.map_or(Vec3::ZERO, |(way, _)| way.normalize_or_zero())
}

/// The numbers of the shaders for corners and pixels.
pub fn shaders(look: &Look, world_is_wet: bool) -> [u32; 2] {
    const DRAWS_MESH: u32 = 1 << 4;
    const MARK: u32 = 1 << 12;
    const WET: u32 = 1 << 17;
    const RELIEF: u32 = 1 << 18;
    const RELIEF_SHADOWS: u32 = 1 << 19;
    let mut pixel = MARK;
    if world_is_wet {
        pixel |= WET;
    }
    if let Some(relief) = look.relief {
        pixel |= if relief.has_shadows { RELIEF | RELIEF_SHADOWS } else { RELIEF };
    }
    [MARK | DRAWS_MESH, pixel]
}

/// How many numbers the first shader needs to know where a mark is.
const PLACEMENT: usize = 40;

/// What the first shader needs to know about a mark on a thing that is at a place. `number` is that of the thing, and 0 if
/// it does not move.
pub fn placement(mark: &Mark<'_>, thing: Option<(&Transform, u8)>) -> [u32; PLACEMENT] {
    /// Stands for the whole picture.
    const WHOLE: u32 = 255;
    let &Mark { place, rotation, size, quarter, visibility, light, .. } = mark;
    let (at, number) = thing.map_or((&Transform::IDENTITY, 0), |(at, number)| (at, number));
    let axes = |rotation: Mat3| rotation.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]);
    // The shader turns and moves the box with the thing, but forgets that the thing can be larger.
    let place = place * at.scale;
    let has_shadows = mark.material.look.relief.is_some_and(|relief| relief.has_shadows);
    let light = if has_shadows { light } else { Vec3::ZERO };

    let mut numbers = [0; PLACEMENT];
    let mut start = 0;
    let mut add = |part: &[u32]| {
        numbers[start..start + part.len()].copy_from_slice(part);
        start += part.len();
    };
    let bits = |part: &[f32]| part.iter().map(|number| number.to_bits()).collect::<Vec<_>>();
    add(&bits(axes(at.rotation).as_flattened()));
    add(&bits(&at.translation.extend(at.scale).to_array()));
    add(&bits(axes(rotation).as_flattened()));
    add(&bits(&place.to_array()));
    add(&bits(&size.to_array()));
    add(&[visibility.to_bits(), number.into(), quarter.map_or(WHOLE, u32::from)]);
    add(&bits(&light.to_array()));
    numbers
}

/// The constants of the shader for corners. `first` is the number of the first mark that is drawn.
pub fn vertex_geometry(shader: &Shader, first: u32) -> Vec<f32> {
    const FIRST: usize = 1;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    // It is a whole number for the shader.
    constants.set(FIRST, &[f32::from_bits(first)]);
    constants.values
}

/// The constants of the shader for pixels. The image has this many pixels, and `seconds` is how long the game has run.
pub fn pixel_geometry(shader: &Shader, look: &Look, [width, height]: [u32; 2], seconds: f32) -> Vec<f32> {
    const PIXEL: usize = 0;
    const SHINE: usize = 1;
    const PART_OF_IMAGE: usize = 5;
    const RELIEF: usize = 6;
    const RAIN: usize = 8;
    const DEEPEST: f32 = 0.1;
    const LEAST_STEPS: f32 = 16.0;
    const MOST_STEPS: f32 = 72.0;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    let (width, height) = (width as f32, height as f32);
    constants.set(PIXEL, &[1.0 / width, 1.0 / height, width, height]);
    // The second number is that of an environment to reflect. No mark of the game has one.
    constants.set(SHINE, &[1.0, 0.0]);
    constants.set(PART_OF_IMAGE, &[1.0; 4]);
    if let Some(relief) = look.relief {
        constants.set(RELIEF, &[relief.scale * DEEPEST, f32::from(relief.steps).clamp(LEAST_STEPS, MOST_STEPS)]);
    }
    constants.set(RAIN, &[-1.0, -1.0, 0.0, seconds]);
    constants.values
}

/// Gives a shader what it needs of what there is.
fn bind<'r>(
    (device, frame): (&Device, &FrameBuffer),
    layout: &BindGroupLayout,
    bindings: &[Binding],
    give: impl Fn(Binding) -> Option<Given<'r>>,
) -> Result<Group> {
    let given = bindings.iter().map(|&binding| {
        let missing = || Error::Unsupported(format!("a mark without {:?} in {}", binding.kind, binding.slot));
        Ok((binding.number, give(binding).ok_or_else(missing)?))
    });
    Ok(frame.group(device, layout, &given.collect::<Result<Vec<_>>>()?))
}

/// Constants for the graphics card, and at least as many as the shader has.
fn constant_bytes(mut numbers: Vec<f32>, bindings: &[Binding], slot: u32) -> Vec<u8> {
    let sizes = bindings.iter().filter(|binding| binding.slot == slot).map(|binding| match binding.kind {
        BindingKind::Constants(vectors) => vectors as usize * 4,
        _ => 0,
    });
    numbers.resize(sizes.fold(numbers.len().max(4), usize::max), 0.0);
    bytes(&numbers)
}

/// Finds out where boxes are in the picture, and how to get from there into them.
struct Placer {
    pipeline: ComputePipeline,
    layout: BindGroupLayout,
    bindings: Vec<Binding>,
    /// Has the result for the last picture, and room for that of the next one.
    result: Buffer,
}

impl Placer {
    /// How many bytes it writes for each mark.
    const RESULT: u64 = 224;
    /// How many marks it works on at once.
    const AT_ONCE: u32 = 64;

    fn new(device: &Device, shader: &Shader) -> Result<Self> {
        let translation = translate(&Program::read(shader.code)?, 0)?;
        let source = ShaderSource::Wgsl(translation.source.into());
        let module = device.create_shader_module(ShaderModuleDescriptor { label: None, source });
        let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(Stage::Compute)).collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: None,
            compilation_options: PipelineCompilationOptions::default(),
            cache: None,
        });
        let result = Self::result(device, Self::AT_ONCE);
        Ok(Self { pipeline, layout, bindings: translation.bindings, result })
    }

    /// Room for what it writes about so many marks.
    fn result(device: &Device, marks: u32) -> Buffer {
        let size = u64::from(marks) * Self::RESULT;
        let usage = BufferUsages::STORAGE;
        new_buffer(device, &BufferDescriptor { label: None, size, usage, mapped_at_creation: false })
    }

    /// Where the marks are, for the other shaders.
    fn run(
        &mut self,
        (device, buffer): (&Device, &FrameBuffer),
        commands: &mut CommandEncoder,
        frame: &Frame,
        places: &[[u32; PLACEMENT]],
    ) -> Result<Buffer> {
        let count = places.len() as u32;
        let view = &frame.view;
        let count_bits = f32::from_bits(count);
        let constants = [&view.view.to_cols_array()[..], &view.position.extend(0.0).to_array(), &[count_bits]].concat();
        let constants = constant_bytes(constants, &self.bindings, 0);
        let places: Vec<u8> = places.as_flattened().iter().flat_map(|number| number.to_ne_bytes()).collect();
        if self.result.size() < u64::from(count) * Self::RESULT {
            self.result = Self::result(device, count.next_power_of_two());
        }
        let group = bind((device, buffer), &self.layout, &self.bindings, |binding| match binding.kind {
            BindingKind::Constants(_) => Some(Given::Bytes(constants.clone())),
            BindingKind::Buffer => Some(Given::Bytes(places.clone())),
            BindingKind::StorageBuffer => Some(Given::Buffer(&self.result)),
            _ => None,
        })?;
        let mut pass = commands.begin_compute_pass(&ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group.ready(), &[]);
        pass.dispatch_workgroups(count.div_ceil(Self::AT_ONCE), 1, 1);
        drop(pass);
        Ok(self.result.clone())
    }
}

/// A box with sides of length 1 around the origin.
struct UnitBox {
    corners: Buffer,
    triangles: Buffer,
}

impl UnitBox {
    /// Places with four numbers of 32 bits each.
    const LAYOUT: VertexLayout = VertexLayout { bits: 4 | 1 << 44 | 1 << 54 };
    /// The sides as one sees them from inside.
    const TRIANGLES: [[u16; 3]; 12] = [
        [0, 2, 4],
        [2, 6, 4],
        [1, 5, 3],
        [3, 5, 7],
        [0, 4, 1],
        [1, 4, 5],
        [2, 3, 6],
        [3, 7, 6],
        [0, 1, 2],
        [1, 3, 2],
        [4, 6, 5],
        [5, 6, 7],
    ];

    fn new(device: &Device) -> Self {
        let side = |corner: u16, bit: u16| if corner >> bit & 1 == 0 { -0.5_f32 } else { 0.5 };
        let corners: Vec<f32> =
            (0..8).flat_map(|corner| [side(corner, 0), side(corner, 1), side(corner, 2), 1.0]).collect();
        let triangles: Vec<u8> =
            Self::TRIANGLES.as_flattened().iter().flat_map(|corner| corner.to_ne_bytes()).collect();
        Self {
            corners: buffer(device, &bytes(&corners), BufferUsages::VERTEX),
            triangles: buffer(device, &triangles, BufferUsages::INDEX),
        }
    }

    fn draw(&self, pass: &mut RenderPass<'_>, count: u32) {
        pass.set_vertex_buffer(0, self.corners.slice(..));
        pass.set_index_buffer(self.triangles.slice(..), IndexFormat::Uint16);
        pass.draw_indexed(0..Self::TRIANGLES.as_flattened().len() as u32, 0, 0..count);
    }
}

/// The images that marks change: color, normal, environment and material.
const CHANGED: usize = 4;

/// Draws marks on walls and on things that bones do not move.
pub struct MarkPass<'a> {
    device: Device,
    /// Has the places for constants.
    frame: FrameBuffer,
    placer: Placer,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<([u32; 2], bool), Pipeline>,
    unit_box: UnitBox,
    outliner: Outliner,
    /// Reads pixels as they are.
    point: Sampler,
    smooth: Sampler,
    repeated: Sampler,
}

impl<'a> MarkPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If a shader that it always needs is missing or cannot be translated.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>]) -> Result<Self> {
        const COMPOSITES: usize = 10;
        const PLACES: usize = 13;
        let group = |number| groups.get(number).ok_or_else(|| Error::Unsupported("a package without marks".into()));
        let placer = group(PLACES)?.compute.first();
        let placer = placer.ok_or_else(|| Error::Unsupported("a package without places of marks".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let composites = group(COMPOSITES)?;
        let sampler = |address, filter, anisotropy_clamp| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: if anisotropy_clamp > 1 { MipmapFilterMode::Linear } else { MipmapFilterMode::Nearest },
                anisotropy_clamp,
                ..SamplerDescriptor::default()
            })
        };
        Ok(Self {
            device: device.clone(),
            frame: FrameBuffer::new(device),
            placer: Placer::new(device, placer)?,
            shaders: [numbered(&composites.vertex), numbered(&composites.pixel)],
            pipelines: HashMap::new(),
            unit_box: UnitBox::new(device),
            outliner: Outliner::new(device),
            point: sampler(AddressMode::ClampToEdge, FilterMode::Nearest, 1),
            smooth: sampler(AddressMode::ClampToEdge, FilterMode::Linear, 16),
            repeated: sampler(AddressMode::Repeat, FilterMode::Linear, 1),
        })
    }

    /// The same pass with places for constants that it shares with the others of a picture. Without them, each picture
    /// makes buffers of its own.
    #[must_use]
    pub fn sharing(self, frame: &FrameBuffer) -> Self {
        Self { frame: frame.clone(), ..self }
    }

    /// Draws marks on what is in the images of the geometry pass. Later ones are over earlier ones.
    ///
    /// `moving` has everything that moves, also if it has no marks. So marks on walls are not on what stands before
    /// them, and the marks on a thing are on nothing else. `seconds` is how long the game has run, which moves drops of rain.
    ///
    /// # Errors
    ///
    /// If the game has no shader for a mark, or one that needs a texture that is not there.
    pub fn draw(
        &mut self,
        commands: &mut CommandEncoder,
        targets: &Targets,
        (frame, seconds): (&Frame, f32),
        marks: &[Mark<'_>],
        moving: &[Moving<'_>],
    ) -> Result<()> {
        let planes = frame.view.planes();
        let seen: Vec<(&Mark<'_>, Sphere)> = marks
            .iter()
            .filter_map(|mark| Some((mark, bound(mark, moving)?)))
            .filter(|(mark, bound)| mark.visibility > 0.0 && sees(&planes, *bound))
            .collect();
        if seen.is_empty() {
            return Ok(());
        }
        let numbers = self.outliner.draw((&self.frame, commands), targets, &frame.view, moving, &seen);
        let marks: Vec<(&Mark<'_>, u8)> =
            seen.iter().map(|(mark, _)| (*mark, mark.on.map_or(0, |on| numbers[on]))).collect();
        let places = marks.iter().map(|&(mark, number)| placement(mark, mark.on.map(|on| (moving[on].place, number))));
        let places = self.placer.run((&self.device, &self.frame), commands, frame, &places.collect::<Vec<_>>())?;
        let normals = self.copy_normals(commands, targets);
        let constants: Vec<_> = frame.constants().iter().map(Vec4::to_array).collect();
        let image = Image {
            size: [targets.depth.width(), targets.depth.height()],
            frame: self.frame.stretch(&self.device, &bytes(constants.as_flattened())),
            from_place: self.frame.stretch(&self.device, &bytes(&depths::from_place(&frame.view).to_array())),
            normals: normals.create_view(&TextureViewDescriptor::default()),
            depth: self.frame.depth_view(&targets.depth),
            places,
            seconds,
            is_wet: frame.wetness > 0.0,
        };

        let same =
            |(a, on): &(&Mark<'_>, u8), (b, other): &(&Mark<'_>, u8)| ptr::eq(a.material, b.material) && on == other;
        let mut first = 0;
        let mut drawings = Vec::new();
        for run in marks.chunk_by(same) {
            let (mark, number) = run[0];
            let (pipeline, groups) = self.prepare(mark.material, &image, first)?;
            drawings.push((pipeline, groups, number, run.len() as u32));
            first += run.len() as u32;
        }
        let views =
            [0, 1, 2, 3].map(|image: usize| targets.images[image].create_view(&TextureViewDescriptor::default()));
        let attachments: [_; CHANGED] = views.each_ref().map(|view| {
            Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
            })
        });
        let whole_depth = targets.depth.create_view(&TextureViewDescriptor::default());
        let mut pass = commands.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &attachments,
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &whole_depth,
                depth_ops: None,
                stencil_ops: None,
            }),
            ..RenderPassDescriptor::default()
        });
        use_world_depths(&mut pass, targets.depth.size());
        for (pipeline, groups, number, count) in &drawings {
            pass.set_pipeline(pipeline);
            for (place, group) in (0..).zip(groups) {
                pass.set_bind_group(place, group.ready(), &[]);
            }
            pass.set_stencil_reference((*number).into());
            self.unit_box.draw(&mut pass, *count);
        }
        Ok(())
    }

    /// Marks need to know where the surface below them faces while they change that.
    fn copy_normals(&self, commands: &mut CommandEncoder, targets: &Targets) -> Texture {
        let normals = &targets.images[1];
        let copy = self.device.create_texture(&TextureDescriptor {
            label: None,
            size: normals.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: normals.format(),
            usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        commands.copy_texture_to_texture(normals.as_image_copy(), copy.as_image_copy(), normals.size());
        copy
    }

    fn prepare(&mut self, material: &Material<'_>, image: &Image, first: u32) -> Result<(RenderPipeline, [Group; 2])> {
        /// Where the shaders have what does not change during a frame, and what this function gives them.
        const FRAME: u32 = 12;
        const NORMALS: u32 = 1;
        let Material { look, textures } = material;
        let numbers = shaders(look, image.is_wet);
        let [vertex, pixel] = self.shaders(numbers)?;
        let Pipeline { pipeline, layouts, translations } = self.pipeline(numbers, look.multiplies)?;
        let constants = [vertex_geometry(vertex, first), pixel_geometry(pixel, look, image.size, image.seconds)];
        let texture = |slot| match slot {
            NORMALS => Some(&image.normals),
            DEPTH_SLOT => Some(&image.depth),
            slot => textures.iter().find(|(known, _)| *known as u32 == slot).map(|(_, texture)| *texture),
        };
        let sampler = |slot| match slot {
            NORMALS | DEPTH_SLOT => &self.point,
            slot if slot == Slot::Height as u32 => &self.repeated,
            _ => &self.smooth,
        };
        let bind = |stage: usize, constants: Vec<f32>| {
            let bindings = &translations[stage].bindings;
            let constants = constant_bytes(constants, bindings, group::GEOMETRY);
            bind((&self.device, &self.frame), &layouts[stage], bindings, |binding| match binding.kind {
                BindingKind::Constants(_) if binding.slot == FRAME => Some(Given::Stretch(&image.frame)),
                BindingKind::Constants(_) if binding.slot == FROM_PLACE => Some(Given::Stretch(&image.from_place)),
                BindingKind::Constants(_) => Some(Given::Bytes(constants.clone())),
                BindingKind::Buffer => Some(Given::Buffer(&image.places)),
                BindingKind::Texture { .. } => texture(binding.slot).map(Given::Texture),
                BindingKind::Sampler { .. } => Some(Given::Sampler(sampler(binding.slot))),
                BindingKind::StorageTexture | BindingKind::StorageBuffer => None,
            })
        };
        let [of_corners, of_pixels] = constants;
        Ok((pipeline, [bind(0, of_corners)?, bind(1, of_pixels)?]))
    }

    fn shaders(&self, numbers: [u32; 2]) -> Result<[&'a Shader<'a>; 2]> {
        let find = |stage: usize| {
            let (shaders, number) = (&self.shaders[stage], numbers[stage]);
            shaders.get(&number).copied().ok_or_else(|| Error::Unsupported(format!("a mark with {number:#x}")))
        };
        Ok([find(0)?, find(1)?])
    }

    fn pipeline(&mut self, numbers: [u32; 2], multiplies: bool) -> Result<Pipeline> {
        let key = (numbers, multiplies);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline.clone());
        }
        let [vertex, pixel] = self.shaders(numbers)?;
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        let translations = vec![
            translate_for_picture(&vertex, pixel.flat_inputs(), None)?,
            translate_for_picture(&pixel, 0, Some(DEPTH_SLOT))?,
        ];
        // The original also multiplies where the surface faces and how it shines, and so spoils both.
        let of_color = if multiplies { BlendMode::Multiplied } else { BlendMode::Standard };
        let targets = [0, 1, 2, 3].map(|image: usize| ColorTargetState {
            format: TARGET_FORMATS[image],
            blend: if image == 0 { of_color } else { BlendMode::Standard }.state(),
            write_mask: ColorWrites::COLOR,
        });
        let on_same = StencilFaceState { compare: CompareFunction::Equal, ..StencilFaceState::IGNORE };
        let state = PipelineState {
            layout: UnitBox::LAYOUT,
            two_sided: false,
            targets: &targets,
            // Only the far sides of a box are drawn, where something is in front of them. So the camera can be in it. The
            // original draws the near sides of most boxes, with the same result.
            depth: DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(BEHIND_OR_SAME),
                stencil: StencilState { front: on_same, back: on_same, read_mask: !0, write_mask: 0 },
                bias: DepthBiasState::default(),
            },
            depth_slot: Some(DEPTH_SLOT),
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}

/// The depth of what is already drawn.
const DEPTH_SLOT: u32 = 7;

/// What all marks in a picture have in common.
struct Image {
    size: [u32; 2],
    /// What the shaders know about the frame.
    frame: Stretch,
    /// What gives the depths of corners.
    from_place: Stretch,
    normals: TextureView,
    depth: TextureView,
    /// Where the marks are.
    places: Buffer,
    seconds: f32,
    is_wet: bool,
}

/// The sphere around the box of a mark in the world. Nothing if it is on a thing that is not there.
fn bound(mark: &Mark<'_>, moving: &[Moving<'_>]) -> Option<Sphere> {
    let center = match mark.on {
        None => mark.place,
        Some(on) => moving.get(on)?.place.point(mark.place),
    };
    Some(Sphere { center, radius: mark.size.length() / 2.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_are_seen_from_inside() {
        let side = |corner: u16, bit: u16| f32::from(corner >> bit & 1) - 0.5;
        for triangle in UnitBox::TRIANGLES {
            let [a, b, c] = triangle.map(|corner| Vec3::new(side(corner, 0), side(corner, 1), side(corner, 2)));
            let out = (b - a).cross(c - a);
            assert!(out.dot(a) < 0.0, "{triangle:?}");
        }
        // Each of the six sides has two.
        let sides = UnitBox::TRIANGLES.map(|triangle| {
            let [all, any] =
                [triangle.iter().fold(7, |all, corner| all & corner), triangle.iter().fold(0, |a, b| a | b)];
            [all, !any & 7]
        });
        assert!(
            [[1, 0], [2, 0], [4, 0], [0, 1], [0, 2], [0, 4]]
                .iter()
                .all(|side| { sides.iter().filter(|other| *other == side).count() == 2 })
        );
    }

    #[test]
    fn the_closest_lamp_throws_shadows() {
        let lamp = |x: f32, radius: f32| Lamp { position: Vec3::X * x, radius, ..Lamp::default() };
        let cone = LampShape::Cone { angle: 1.0, power: 1.0 };
        let lamps = [lamp(50.0, 100.0), lamp(-10.0, 5.0), lamp(-20.0, 30.0), Lamp { shape: cone, ..lamp(1.0, 9.0) }];
        // The closest two do not reach it, or do not shine all around.
        assert_eq!(light_from_lamps(&lamps, Vec3::ZERO), Vec3::X);
        assert_eq!(light_from_lamps(&lamps[..2], Vec3::ZERO), -Vec3::X);
        assert_eq!(light_from_lamps(&lamps, Vec3::Z * 1000.0), Vec3::ZERO);
    }
}
