//! Draws the flesh and the torn skin where a limb was cut.

use std::{collections::HashMap, fmt::Write as _};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::{Blend, Tiling},
    nif::shape::{VertexLayout, VertexPart},
    shader::{Shader, ShaderGroup},
};
use glam::{Mat3, Vec3, Vec4};
use wgpu::*;

use super::{Blade, Pieces, Section};
use crate::{
    Features, FrameBuffer, View,
    blend::BlendMode,
    depths::{DECAL_BIAS, DEPTH_FORMAT, FROM_PLACE, NEARER_OR_SAME},
    geometry_pass::{Material, Object, Stage as When, TARGET_FORMATS, Technique},
    layer::seen_bound,
    mesh::{Drawing, Mesh, Pipeline, PipelineState, Pose, sampler},
    resources::{Resources, buffer, group},
    shader::{
        BONES, Binding, BindingKind, Component, DEPTH_FROM_PLACE, Dimension, Error, Program, Result, Stage,
        Translation, translate_for_picture,
    },
    surface::{Look, bone_matrices, pixel_geometry, vertex_geometry, vertex_material},
};

/// What shows at one of the two ends of a cut, on the graphics card.
pub struct EndMesh {
    /// The divided triangles. They have no more triangles if the limb was not hit here.
    flesh: Mesh,
    /// The corners that they were made from.
    corners: Buffer,
    cuff: Mesh,
    end: End,
}

/// One of the two ends of a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// That of the body.
    Body,
    /// That of the limb.
    Limb,
}

/// Where a cut is, and how its flesh looks.
#[derive(Clone, Copy, Debug)]
pub struct Wound {
    /// Which of the bones of the shape was cut.
    pub bone: usize,
    /// From the shape to that bone.
    pub fitted: Transform,
    /// The plane, in the space of the shape.
    pub blade: Blade,
    /// The middle of the limb there. All shapes on a body share it, so that their flesh is one.
    pub section: Section,
    /// How far the flesh stands out, in game units.
    pub depth: f32,
}

/// The textures of flesh or torn skin.
#[derive(Clone, Copy, Debug)]
pub struct Flesh<'a> {
    /// Its color.
    pub color: &'a TextureView,
    /// Where it faces.
    pub normal: &'a TextureView,
    /// Strength of its reflections and smoothness.
    pub shine: &'a TextureView,
    /// How far it stands out. Torn skin does not need it.
    pub height: &'a TextureView,
}

/// Corners that are closer to the plane than this are in it. The original does not say so for the limb, and so pulls
/// its last ring of corners into the middle too.
const IN_PLANE: f32 = 1e-4;

impl End {
    /// How far a corner is from the plane on its own side, from how far it is on that of the body.
    fn distance(self, on_body: f32) -> f32 {
        match self {
            Self::Body => on_body,
            Self::Limb => -on_body,
        }
    }
}

/// A corner of a small triangle: those of the large one around it, how much it has of each, and which of these are in
/// the middle of the bone instead.
type SmallCorner = ([u32; 3], [f32; 3], [f32; 3]);

impl EndMesh {
    /// Takes the triangles for an end. Each that reaches the middle is divided into `tessellation` rows, as far as there
    /// are numbers for the corners.
    pub fn new(device: &Device, pieces: &Pieces, end: End, tessellation: f32) -> Self {
        let Pieces { layout, corners, .. } = pieces;
        let (flesh, cuff) = match end {
            End::Body => (&pieces.body_end, &pieces.body_cuff),
            End::Limb => (&pieces.limb_end, &pieces.limb_cuff),
        };
        let (small, triangles) = divided(flesh, &distances(*layout, corners), end, tessellation);
        let small: Vec<u8> = small
            .iter()
            .flat_map(|(corners, parts, middle)| [*corners, parts.map(f32::to_bits), middle.map(f32::to_bits)])
            .flat_map(|numbers| numbers.map(u32::to_ne_bytes))
            .flatten()
            .collect();
        // Bones move an end, and it does not know what each of them moves, so it is drawn wherever the camera looks.
        let bound = Sphere::default();
        // The buffers cannot be empty.
        let padded = if corners.is_empty() { &[0; 4][..] } else { corners };
        Self {
            flesh: Mesh::from_corners(device, &small, &triangles, *layout, bound),
            corners: buffer(device, padded, BufferUsages::STORAGE),
            cuff: Mesh::from_corners(device, corners, cuff, *layout, bound),
            end,
        }
    }
}

/// How far each corner is from the plane on the side of the body.
fn distances(layout: VertexLayout, corners: &[u8]) -> Vec<f32> {
    let Some(place) = layout.offset(VertexPart::Eye) else { return Vec::new() };
    let distance = |corner: &[u8]| Some(f32::from_le_bytes(*corner.get(place..)?.first_chunk()?));
    corners.chunks_exact(layout.size().max(1)).map(|corner| distance(corner).unwrap_or(0.0)).collect()
}

/// Divides those triangles of an end that reach the middle of the bone, and leaves out those that are flat there, and
/// those that would have no more numbers for their corners.
fn divided(
    triangles: &[[u16; 3]],
    distances: &[f32],
    end: End,
    tessellation: f32,
) -> (Vec<SmallCorner>, Vec<[u16; 3]>) {
    let distance = |corner: u16| end.distance(distances.get(usize::from(corner)).copied().unwrap_or(0.0));
    let in_middle = |corner| f32::from(distance(corner) < -IN_PLANE);
    let fitting = triangles.iter().take(usize::from(u16::MAX) / 3);
    let triangles = fitting.map(|&triangle| (triangle.map(u32::from), triangle.map(in_middle)));
    // Two corners in the same place make a line.
    let triangles: Vec<_> = triangles.filter(|(_, middle)| middle.iter().sum::<f32>() < 2.0).collect();
    let (whole, flesh): (Vec<_>, Vec<_>) = triangles.into_iter().partition(|(_, middle)| *middle == [0.0; 3]);
    let rows = rows(tessellation, whole.len(), flesh.len());
    let (mut corners, mut small) = (Vec::new(), Vec::new());
    for (triangles, rows) in [(whole, 1), (flesh, rows)] {
        for (numbers, middle) in triangles {
            let first = corners.len() as u16;
            corners.extend(places(rows).map(|parts| (numbers, parts, middle)));
            small.extend(rows_of_triangles(rows).map(|triangle| triangle.map(|corner| first + corner)));
        }
    }
    (corners, small)
}

/// How many rows each triangle of flesh gets, so that 16 bits are enough for the numbers of all corners.
fn rows(tessellation: f32, whole: usize, flesh: usize) -> u16 {
    /// The most that Direct3D could make for the game's shaders.
    const MOST: f32 = 16.0;
    let wanted = tessellation.clamp(1.0, MOST).ceil() as u16;
    let fits = |rows: &u16| whole * corner_count(1) + flesh * corner_count(*rows) <= usize::from(u16::MAX);
    (1..=wanted).rev().find(fits).unwrap_or(1)
}

fn corner_count(rows: u16) -> usize {
    let rows = usize::from(rows);
    (rows + 1) * (rows + 2) / 2
}

/// How much each corner has of the three of the large triangle, row by row from the first of these.
fn places(rows: u16) -> impl Iterator<Item = [f32; 3]> {
    (0..=rows).flat_map(move |row| {
        (0..=row).map(move |column| [rows - row, row - column, column].map(|part| f32::from(part) / f32::from(rows)))
    })
}

/// The small triangles between these corners, which turn the same way as the large one.
fn rows_of_triangles(rows: u16) -> impl Iterator<Item = [u16; 3]> {
    (0..rows).flat_map(|row| {
        let (above, below) = (row * (row + 1) / 2, (row + 1) * (row + 2) / 2);
        let upright = (0..=row).map(move |column| [above + column, below + column, below + column + 1]);
        let others = (0..row).map(move |column| [above + column, below + column + 1, above + column + 1]);
        upright.chain(others)
    })
}

/// Draws the ends of limbs into the images of the geometry pass.
pub struct Ends<'a> {
    device: Device,
    frame: FrameBuffer,
    /// The game's shaders for corners and pixels, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    /// For flesh, and then for torn skin.
    pipelines: [HashMap<(Technique, u64, bool), Pipeline>; 2],
    /// For the corners of flesh.
    corner_layout: BindGroupLayout,
}

/// The registers of textures that only ends have.
const FLESH_SLOTS: [u32; 3] = [9, 10, 11];
const HEIGHT_SLOT: u32 = 7;
/// How many numbers of four bytes a corner of the flesh has.
const SMALL_CORNER: u64 = 9;

impl<'a> Ends<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If the group of the geometry pass is missing.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const COLORS: usize = 8;
        let group = groups.get(COLORS).ok_or_else(|| Error::Unsupported("a package without colors".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let ty = BufferBindingType::Storage { read_only: true };
        let corner_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        Ok(Self {
            device: device.clone(),
            frame: frame.clone(),
            shaders: [numbered(&group.vertex), numbered(&group.pixel)],
            pipelines: [HashMap::new(), HashMap::new()],
            corner_layout,
        })
    }

    /// Prepares an end to be drawn as it is now, and as it was in the last frame. `material` is that of the shape that
    /// was cut, `flesh` and `cuff` are the textures of the flesh and of the torn skin. What an end does not have is left
    /// out.
    ///
    /// Torn skin depends on where the camera is, so this has to be done for each frame.
    ///
    /// # Errors
    ///
    /// If the game has no shaders for such a material.
    pub fn prepare<'mesh>(
        &mut self,
        mesh: &'mesh EndMesh,
        material: &Material<'_>,
        [flesh, cuff]: [Option<Flesh<'_>>; 2],
        wound: &Wound,
        view: &View,
        poses: [Pose<'_>; 2],
    ) -> Result<Vec<Object<'mesh>>> {
        let mut objects = Vec::new();
        let axes = Axes::new(wound, poses[0]);
        if let Some(flesh) = flesh.filter(|_| !mesh.flesh.is_empty()) {
            objects.push(self.flesh(mesh, material, flesh, (wound, &axes), view, poses)?);
        }
        if let Some(cuff) = cuff.filter(|_| !mesh.cuff.is_empty()) {
            objects.push(self.cuff(mesh, material, cuff, &axes, poses)?);
        }
        Ok(objects)
    }

    fn flesh<'mesh>(
        &mut self,
        mesh: &'mesh EndMesh,
        material: &Material<'_>,
        flesh: Flesh<'_>,
        (wound, axes): (&Wound, &Axes),
        view: &View,
        [now, before]: [Pose<'_>; 2],
    ) -> Result<Object<'mesh>> {
        let look = solid(material.look);
        let technique = self.technique(material.technique, FLESH)?;
        let shader = self.pixel_shader(technique)?;
        let layout = mesh.flesh.layout;
        let key = (technique, layout.bits, material.two_sided);
        let Pipeline { pipeline, layouts, translations } = match self.pipelines[0].get(&key) {
            Some(pipeline) => pipeline.clone(),
            None => {
                let pipeline = self.flesh_pipeline(shader, material.two_sided)?;
                self.pipelines[0].entry(key).or_insert(pipeline).clone()
            }
        };
        let [bones_before, bones_now] = BONES;
        let of_corners = vec![
            (group::GEOMETRY, axes.for_corners(mesh.end, wound, layout, &look)),
            (bones_before, bone_matrices(before.bones)),
            (bones_now, bone_matrices(now.bones)),
        ];
        let of_pixels = flesh_pixels(shader, technique, &look, (axes, mesh.end), view);
        let bind = self.binder(material, flesh, &layouts, &translations);
        let mut groups = vec![bind(0, of_corners)?, bind(1, vec![(group::GEOMETRY, of_pixels)])?];
        groups.push(self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.corner_layout,
            entries: &[BindGroupEntry { binding: 0, resource: mesh.corners.as_entire_binding() }],
        }));
        let bound = seen_bound(&mesh.flesh, now);
        let drawing = Drawing { pipeline, groups };
        Ok(Object { depth: None, drawing, mesh: &mesh.flesh, patches: Vec::new(), stage: When::Solid, bound })
    }

    fn cuff<'mesh>(
        &mut self,
        mesh: &'mesh EndMesh,
        material: &Material<'_>,
        cuff: Flesh<'_>,
        axes: &Axes,
        [now, before]: [Pose<'_>; 2],
    ) -> Result<Object<'mesh>> {
        let look = torn(material.look);
        let technique = self.technique(material.technique, CUFF)?;
        let pixel = self.pixel_shader(technique)?;
        let vertex = self.vertex_shader(technique)?;
        let layout = mesh.cuff.layout;
        let key = (technique, layout.bits, material.two_sided);
        let Pipeline { pipeline, layouts, translations } = match self.pipelines[1].get(&key) {
            Some(pipeline) => pipeline.clone(),
            None => {
                let pipeline = self.cuff_pipeline([vertex, pixel], layout, material.two_sided)?;
                self.pipelines[1].entry(key).or_insert(pipeline).clone()
            }
        };
        let [bones_before, bones_now] = BONES;
        let of_corners = vec![
            (group::GEOMETRY, cuff_corners(vertex, mesh.end, [now.place, before.place])),
            (group::MATERIAL, vertex_material(vertex, &look)),
            (bones_before, bone_matrices(before.bones)),
            (bones_now, bone_matrices(now.bones)),
        ];
        let of_pixels = cuff_pixels(pixel, technique, &look, axes);
        let bind = self.binder(material, cuff, &layouts, &translations);
        let groups = vec![bind(0, of_corners)?, bind(1, vec![(group::GEOMETRY, of_pixels)])?];
        let bound = seen_bound(&mesh.cuff, now);
        let drawing = Drawing { pipeline, groups };
        Ok(Object { depth: None, drawing, mesh: &mesh.cuff, patches: Vec::new(), stage: When::Mixed, bound })
    }
}

impl<'a> Ends<'a> {
    /// The part of a technique that the game has shaders for, for ends with these additional parts.
    fn technique(&self, of_shape: Technique, more: Technique) -> Result<Technique> {
        /// What the shaders can do for the surface of an end.
        const KEPT: Technique = Technique::VERTEX_COLORS
            .union(Technique::TEXTURE)
            .union(Technique::SKINNED)
            .union(Technique::NORMALS)
            .union(Technique::TANGENTS);
        /// Of these, the game has shaders for one at most.
        const SPECIAL: [Technique; 3] = [Technique::SKIN_TINT, Technique::PALETTE, Technique::GLOW_MAP];

        let kept = of_shape & KEPT | more;
        let special = SPECIAL.into_iter().filter(|special| of_shape.contains(*special));
        let mut wanted = special.map(|special| kept | special).chain([kept]);
        let exists = |technique: &Technique| {
            self.pixel_shader(*technique).is_ok()
                && (!more.contains(Technique::MEAT_CUFF) || self.vertex_shader(*technique).is_ok())
        };
        let has_bones = kept.contains(Technique::SKINNED | Technique::NORMALS | Technique::TANGENTS);
        let found = if has_bones { wanted.find(exists) } else { None };
        found.ok_or_else(|| Error::Unsupported(format!("the end of a limb with {of_shape:?}")))
    }

    fn vertex_shader(&self, technique: Technique) -> Result<&'a Shader<'a>> {
        self.shader(0, technique.vertex_shader())
    }

    fn pixel_shader(&self, technique: Technique) -> Result<&'a Shader<'a>> {
        self.shader(1, technique.pixel_shader())
    }

    fn shader(&self, stage: usize, number: u32) -> Result<&'a Shader<'a>> {
        let shader = self.shaders[stage].get(&number).copied();
        shader.ok_or_else(|| Error::Unsupported(format!("a package without the shader {number:#x}")))
    }

    fn flesh_pipeline(&self, pixel: &Shader<'_>, two_sided: bool) -> Result<Pipeline> {
        let program = Program::read(pixel.code)?;
        let translations = vec![flesh_shader(&program)?, translate_for_picture(&program, 0, None)?];
        let device = &self.device;
        let module = |translation: &Translation| {
            let source = ShaderSource::Wgsl(translation.source.as_str().into());
            device.create_shader_module(ShaderModuleDescriptor { label: None, source })
        };
        let modules: Vec<_> = translations.iter().map(module).collect();
        let layouts: Vec<_> = translations
            .iter()
            .zip([Stage::Vertex, Stage::Pixel])
            .map(|(translation, stage)| {
                let entries: Vec<_> = translation.bindings.iter().map(|binding| binding.layout(stage)).collect();
                device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries })
            })
            .collect();
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&layouts[0]), Some(&layouts[1]), Some(&self.corner_layout)],
            ..PipelineLayoutDescriptor::default()
        });
        let corners = VertexBufferLayout {
            array_stride: SMALL_CORNER * 4,
            step_mode: VertexStepMode::Vertex,
            attributes: &vertex_attr_array![0 => Uint32x3, 1 => Float32x3, 2 => Float32x3],
        };
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &modules[0],
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[Some(corners)],
            },
            fragment: Some(FragmentState {
                module: &modules[1],
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &targets(&program, None, ColorWrites::ALL).map(Some),
            }),
            primitive: PrimitiveState {
                front_face: FrontFace::Ccw,
                cull_mode: (!two_sided).then_some(Face::Back),
                ..PrimitiveState::default()
            },
            depth_stencil: Some(depth(true, DepthBiasState::default())),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Pipeline { pipeline, layouts, translations })
    }

    fn cuff_pipeline(
        &self,
        [vertex, pixel]: [&Shader<'_>; 2],
        layout: VertexLayout,
        two_sided: bool,
    ) -> Result<Pipeline> {
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        let translations =
            vec![translate_for_picture(&vertex, pixel.flat_inputs(), None)?, translate_for_picture(&pixel, 0, None)?];
        let targets = targets(&pixel, BlendMode::Standard.state(), ColorWrites::COLOR);
        let depth = depth(false, DECAL_BIAS);
        let state = PipelineState { layout, two_sided, targets: &targets, depth, depth_slot: None };
        Pipeline::new(&self.device, &vertex, translations, state)
    }

    /// Gives the shaders of an end for corners (0) and for pixels (1) their constants and textures.
    fn binder<'b>(
        &'b self,
        material: &'b Material<'_>,
        flesh: Flesh<'b>,
        layouts: &'b [BindGroupLayout],
        translations: &'b [Translation],
    ) -> impl Fn(usize, Vec<(u32, Vec<f32>)>) -> Result<BindGroup> + 'b {
        let own = sampler(&self.device, material.tiling);
        let repeated = sampler(&self.device, Tiling { u: true, v: true });
        let of_surface = material.textures.iter().map(|&(slot, texture)| (slot.number(), texture));
        let of_flesh = FLESH_SLOTS.into_iter().zip([flesh.color, flesh.normal, flesh.shine]);
        let textures: Vec<_> = of_flesh.chain([(HEIGHT_SLOT, flesh.height)]).chain(of_surface).collect();
        move |stage, constants| {
            let is_flesh = |slot: u32| slot == HEIGHT_SLOT || FLESH_SLOTS.contains(&slot);
            let sampler = |slot| if is_flesh(slot) { &repeated } else { &own };
            let resources = Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler };
            resources.bind(&self.device, &layouts[stage], &translations[stage])
        }
    }
}

/// What the technique of flesh has beyond that of the surface.
const FLESH: Technique = Technique::DISMEMBERMENT.union(Technique::DISPLACED).union(Technique::EYE);
/// The same for torn skin.
const CUFF: Technique = Technique::MEAT_CUFF.union(Technique::BLEND).union(Technique::EYE);

/// The look of a surface that ends in flesh. The flesh itself is always solid.
fn solid(look: &Look) -> Look {
    let features = look.features | Features::TESSELLATE | Features::DISMEMBERMENT;
    Look { features, blend: None, alpha: 1.0, ..look.clone() }
}

/// The look of torn skin, which lies on the surface that was cut.
fn torn(look: &Look) -> Look {
    const SOURCE_ALPHA: u32 = 6;
    const ONE_MINUS_SOURCE_ALPHA: u32 = 7;
    let features = look.features | Features::DYNAMIC_DECAL | Features::MEAT_CUFF;
    let blend = Some(Blend { source: SOURCE_ALPHA, destination: ONE_MINUS_SOURCE_ALPHA });
    Look { features, blend, ..look.clone() }
}

fn depth(is_written: bool, bias: DepthBiasState) -> DepthStencilState {
    DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(is_written),
        depth_compare: Some(NEARER_OR_SAME),
        stencil: StencilState::default(),
        bias,
    }
}

/// The images of the pass. What the shader does not write stays as it was.
fn targets(pixel: &Program, blend: Option<BlendState>, writes: ColorWrites) -> [ColorTargetState; 6] {
    std::array::from_fn(|image| {
        let is_written = pixel.outputs.iter().any(|output| output.register as usize == image);
        let write_mask = if is_written { writes } else { ColorWrites::empty() };
        ColorTargetState { format: TARGET_FORMATS[image], blend, write_mask }
    })
}

/// Our shader for the corners of flesh, with the output that a shader for pixels wants.
fn flesh_shader(pixel: &Program) -> Result<Translation> {
    const SOURCE: &str = include_str!("end.wgsl");
    /// How many vectors the constants of an end have, and those of a frame.
    const END: u32 = 7;
    const FRAME: u32 = 47;
    /// How many vectors the places of bones have.
    const OF_BONES: u32 = 768;

    let mut fields = "struct Output {\n    @invariant @builtin(position) position: vec4<f32>,\n".to_owned();
    let mut values = String::new();
    let mut registers: Vec<u32> = Vec::new();
    for input in pixel.inputs.iter().filter(|input| input.system.is_none()) {
        let value = match (input.name.as_str(), input.index) {
            // Both share a register.
            ("TEXCOORD", 0 | 4) => "vec4<f32>(texture, picture)",
            ("TEXCOORD", 1) => "vec4<f32>(frame[0].xyz * surface, 0.0)",
            ("TEXCOORD", 2) => "vec4<f32>(frame[1].xyz * surface, 0.0)",
            ("TEXCOORD", 3) => "vec4<f32>(frame[2].xyz * surface, 0.0)",
            ("TEXCOORD", 5) => "vec4<f32>(0.0, flesh, 0.0, 0.0)",
            ("COLOR", 0) => "color",
            ("POSITION", 1) => "now",
            ("POSITION", 2) => "before",
            (name, index) => return Err(Error::Unsupported(format!("flesh with {name}{index}"))),
        };
        let register = input.register;
        if !registers.contains(&register) {
            registers.push(register);
            let _ = writeln!(fields, "    @location({register}) value{register}: vec4<f32>,");
            let _ = writeln!(values, "    output.value{register} = {value};");
        }
    }
    let bind = |slot, kind: BindingKind| Binding { number: kind.first() + slot, slot, kind };
    let (dimension, component) = (Dimension::D2, Component::Float);
    Ok(Translation {
        source: format!("{fields}}}\n{SOURCE}{DEPTH_FROM_PLACE}{values}    return output;\n}}\n"),
        bindings: vec![
            bind(group::GEOMETRY, BindingKind::Constants(END)),
            bind(BONES[0], BindingKind::Constants(OF_BONES)),
            bind(BONES[1], BindingKind::Constants(OF_BONES)),
            bind(12, BindingKind::Constants(FRAME)),
            bind(FROM_PLACE, BindingKind::Constants(1)),
            bind(HEIGHT_SLOT, BindingKind::Texture { dimension, component, is_depth: false }),
            bind(HEIGHT_SLOT, BindingKind::Sampler { compares: false }),
        ],
    })
}

/// The bone that was cut, in the world.
#[derive(Clone, Copy, Debug)]
pub struct Axes {
    /// The direction of the bone, away from the body.
    pub along: Vec3,
    /// Its second axis, along which the picture of the flesh goes to the right.
    pub tangent: Vec3,
    /// Its third axis, along which that picture goes down.
    pub binormal: Vec3,
    /// The middle of the limb in the plane of the cut.
    pub center: Vec3,
}

impl Axes {
    /// Where the bone is if those of the shape are at these places.
    pub fn new(wound: &Wound, now: Pose<'_>) -> Self {
        let shape = now.bones.get(wound.bone).copied().unwrap_or_default();
        let bone: Mat3 = shape.rotation * wound.fitted.rotation.transpose();
        let (center, place) = (shape.point(wound.section.center), shape.point(wound.blade.place));
        let along = bone.x_axis;
        let center = center - along * (center - place).dot(along);
        Self { along, tangent: bone.y_axis, binormal: bone.z_axis, center }
    }

    /// The direction out of an end.
    pub fn outward(&self, end: End) -> Vec3 {
        match end {
            End::Body => self.along,
            End::Limb => -self.along,
        }
    }

    /// The constants of our shader for the corners of flesh.
    fn for_corners(&self, end: End, wound: &Wound, layout: VertexLayout, look: &Look) -> Vec<f32> {
        use VertexPart::{Bones, Color, Normal, Tangent, Texture};
        let texture = Vec4::new(look.uv_offset.x, look.uv_offset.y, look.uv_scale.x, look.uv_scale.y);
        let vectors = [
            texture,
            self.outward(end).extend(wound.depth),
            self.binormal.extend(0.0),
            self.tangent.extend(0.0),
            self.center.extend(wound.section.width),
        ];
        let places = [Normal, Tangent, Texture, Color, Bones].map(|part| layout.offset(part).unwrap_or(0));
        // The buffer has numbers with fractions, of which these only borrow the bits.
        let places = places.into_iter().chain([layout.size()]).map(|place| f32::from_bits(place as u32 / 4));
        vectors.iter().flat_map(|vector| vector.to_array()).chain(places).chain([0.0; 2]).collect()
    }

    /// From directions in the texture of the flesh to those in the picture: one row for each of the latter.
    fn seen_by(&self, end: End, view: &View) -> [Vec3; 3] {
        let axes = [self.tangent, self.binormal, self.outward(end)];
        [0, 1, 2].map(|row| {
            let direction = view.view.row(row).truncate();
            Vec3::from(axes.map(|axis| direction.dot(axis)))
        })
    }
}

/// Sets a constant of a shader if it has it.
fn set(shader: &Shader<'_>, constants: &mut [f32], number: usize, values: &[f32]) {
    const UNUSED: u8 = 0xff;
    let place = shader.constants[number];
    if place != UNUSED
        && let Some(room) = constants.get_mut(usize::from(place)..usize::from(place) + values.len())
    {
        room.copy_from_slice(values);
    }
}

/// The constants of the shader for the pixels of flesh.
pub fn flesh_pixels(
    shader: &Shader<'_>,
    technique: Technique,
    look: &Look,
    (axes, end): (&Axes, End),
    view: &View,
) -> Vec<f32> {
    const AXES: usize = 13;
    let mut constants = pixel_geometry(shader, technique, look, false);
    let axes = axes.seen_by(end, view);
    let rows: Vec<_> = axes.iter().flat_map(|row| row.extend(0.0).to_array()).chain(Vec4::W.to_array()).collect();
    set(shader, &mut constants, AXES, &rows);
    constants
}

/// The constants of the shader for the corners of torn skin. `places` are those of the shape now and before.
pub fn cuff_corners(shader: &Shader<'_>, end: End, [now, before]: [&Transform; 2]) -> Vec<f32> {
    const PLANE: usize = 10;
    let mut constants = vertex_geometry(shader, now, before);
    // The shader does not read the direction of the plane, which the original has here too.
    set(shader, &mut constants, PLANE, &[0.0, 0.0, 0.0, end.distance(1.0)]);
    constants
}

/// The constants of the shader for the pixels of torn skin, which goes around the limb.
///
/// The original also sets the axes that flesh needs. These shaders have no room for them, so it overwrites how they
/// mirror what is around them.
pub fn cuff_pixels(shader: &Shader<'_>, technique: Technique, look: &Look, axes: &Axes) -> Vec<f32> {
    const BINORMAL: usize = 14;
    const TANGENT: usize = 15;
    let mut constants = pixel_geometry(shader, technique, look, false);
    set(shader, &mut constants, BINORMAL, &axes.binormal.to_array());
    set(shader, &mut constants, TANGENT, &axes.tangent.to_array());
    constants
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangles_are_divided_into_rows() {
        let places: Vec<_> = places(2).collect();
        let expected =
            [[1.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.5, 0.0, 0.5], [0.0, 1.0, 0.0], [0.0, 0.5, 0.5], [0.0, 0.0, 1.0]];
        assert_eq!(places, expected);
        let small: Vec<_> = rows_of_triangles(2).collect();
        assert_eq!(small, [[0, 1, 2], [1, 3, 4], [2, 4, 5], [1, 4, 2]]);
        assert_eq!((corner_count(1), corner_count(2), corner_count(16)), (3, 6, 153));
        assert_eq!(rows_of_triangles(16).count(), 256);
        assert!(rows_of_triangles(16).flatten().all(|corner| usize::from(corner) < 153));
    }

    #[test]
    fn there_are_numbers_for_all_corners() {
        assert_eq!([0.0, 1.0, 2.5, 16.0, 99.0, f32::NAN].map(|wanted| rows(wanted, 9, 9)), [1, 1, 3, 16, 16, 1]);
        // 428 triangles with 153 corners are 65,484, and 51 more fit.
        assert_eq!([(17, 428), (18, 428), (0, 429)].map(|(whole, flesh)| rows(16.0, whole, flesh)), [16, 15, 15]);
    }

    #[test]
    fn only_what_reaches_the_middle_is_divided() {
        // Two on the body, one in the plane, and two on the limb.
        let distances = [1.0, 2.0, 1e-6, -1.0, -2.0];
        let triangles = [[0, 1, 2], [1, 2, 3], [2, 3, 4], [2, 3, 2]];
        let middles = |end| {
            let (corners, small) = divided(&triangles, &distances, end, 2.0);
            let firsts: Vec<_> = corners.iter().map(|(numbers, _, middle)| (*numbers, *middle)).collect();
            (firsts[0], firsts[3], corners.len(), small.len())
        };
        // That of the body ends in the third corner of the second triangle, and the third one is flat.
        let (whole, flesh) = (([0, 1, 2], [0.0; 3]), ([1, 2, 3], [0.0, 0.0, 1.0]));
        assert_eq!(middles(End::Body), (whole, flesh, 3 + 6 + 6, 1 + 4 + 4));
        // For the limb, the first is flat and the corner in the plane stays there.
        let (corners, _) = divided(&triangles, &distances, End::Limb, 1.0);
        let corners: Vec<_> = corners.iter().step_by(3).map(|(numbers, _, middle)| (*numbers, *middle)).collect();
        assert_eq!(corners, [([2, 3, 4], [0.0; 3]), ([2, 3, 2], [0.0; 3]), ([1, 2, 3], [1.0, 0.0, 0.0])]);
    }

    #[test]
    fn the_flesh_is_in_the_plane() {
        // A bone that points to y in the world, of a shape that is fitted to it 2 units further.
        let bone = Transform {
            rotation: Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2),
            translation: Vec3::new(10.0, 0.0, 0.0),
            scale: 1.0,
        };
        let fitted = Transform { translation: Vec3::X * 2.0, ..Transform::IDENTITY };
        let blade = Blade { place: Vec3::X * 3.0, to_body: Vec3::NEG_X, bone: Mat3::IDENTITY };
        let section = Section { center: Vec3::new(4.0, 1.0, 1.0), width: 2.0 };
        let wound = Wound { bone: 0, fitted, blade, section, depth: 3.0 };
        let axes = Axes::new(&wound, Pose { place: &bone, bones: &[bone * fitted] });
        assert!(axes.along.abs_diff_eq(Vec3::Y, 1e-6) && axes.tangent.abs_diff_eq(Vec3::NEG_X, 1e-6), "{axes:?}");
        assert!(axes.center.abs_diff_eq(Vec3::new(9.0, 5.0, 1.0), 1e-5), "{axes:?}");
        assert_eq!(axes.outward(End::Limb), -axes.outward(End::Body));
    }
}
