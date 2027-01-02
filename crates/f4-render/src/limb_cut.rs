//! Cuts limbs off: divides the triangles of a shape at a plane, and makes flesh and torn skin where it was cut.
//!
//! The game does this on the graphics card, with a shader (`DismemberCS`) that runs on a single thread. [`Cutter`] runs
//! the same shader and reads back what it made, as only that says how many triangles there are. [`Ends`] draws the ends.
//!
//! An end has all triangles that the plane divides, with both their halves. The corners on the other side of the plane
//! move to the middle of the bone when it is drawn, which closes the hole.

mod ends;

use std::{iter, ops::Range, sync::mpsc};

use f4_core::maths::Transform;
use f4_formats::{
    nif::shape::{VertexLayout, VertexPart},
    shader::ShaderGroup,
};
use glam::{Mat3, Vec3};
use wgpu::*;

pub use self::ends::{Axes, End, EndMesh, Ends, Flesh, Wound, cuff_corners, cuff_pixels, flesh_pixels};
use crate::{
    resources::buffer,
    shader::{self, Program, Stage, translate},
};

/// Why nothing could be cut.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The game's shader cannot be used.
    #[error(transparent)]
    Shader(#[from] shader::Error),
    /// The game's shader cannot read the corners of the shape.
    #[error("only shapes that bones move, and whose corners have 16 bits for each number, can be cut")]
    Corners,
    /// The segment has more triangles than the game's shader can count.
    #[error("{0} triangles are too many for a segment that is cut")]
    TooMany(usize),
    /// The graphics card did not give back what it made.
    #[error("the graphics card did not answer: {0}")]
    NoAnswer(String),
}

/// What becomes of some triangles of a limb that is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// They are divided at the plane.
    Divided,
    /// Each stays whole, and goes to the side where it is.
    Sorted,
    /// They stay with the body.
    Body,
    /// They go with the limb.
    Limb,
}

/// Where a limb is cut off, in the space of something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blade {
    /// A place in the plane of the cut.
    pub place: Vec3,
    /// The direction of the plane, which points to the body.
    pub to_body: Vec3,
    /// How the bone is turned in the skeleton at rest. This is the same in all spaces.
    pub bone: Mat3,
}

impl Blade {
    /// The same in the space of a shape, if this one is in that of the skeleton at rest. `origin` is the place of the
    /// shape in that skeleton.
    #[must_use]
    pub fn in_shape(&self, origin: &Transform) -> Self {
        let back = origin.inverse();
        Self { place: back.point(self.place), to_body: back.rotation * self.to_body, bone: self.bone }
    }
}

/// A shape that a limb is cut off.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// What a corner consists of.
    pub layout: VertexLayout,
    /// The corners of the whole shape.
    pub corners: &'a [u8],
    /// The triangles of the whole shape.
    pub triangles: &'a [[u16; 3]],
}

/// What a cut made of the triangles of one segment.
#[derive(Clone, Debug, PartialEq)]
pub struct Pieces {
    /// Whole triangles that stay with the body, with the corners of the shape.
    pub body: Vec<[u16; 3]>,
    /// Whole triangles that go with the limb, with the corners of the shape.
    pub limb: Vec<[u16; 3]>,
    /// What a new corner consists of: the same as before, and how far it is from the plane on the side of the body.
    pub layout: VertexLayout,
    /// New corners, for all that follows.
    pub corners: Vec<u8>,
    /// Divided triangles for the end that stays with the body.
    pub body_end: Vec<[u16; 3]>,
    /// Divided triangles for the end of the limb.
    pub limb_end: Vec<[u16; 3]>,
    /// Triangles near the plane, for the torn skin of the body.
    pub body_cuff: Vec<[u16; 3]>,
    /// Triangles near the plane, for the torn skin of the limb.
    pub limb_cuff: Vec<[u16; 3]>,
    /// The bone at the plane, if it divided anything.
    pub section: Option<Section>,
}

/// The middle of a limb where it is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// The middle of all divided triangles.
    pub center: Vec3,
    /// How thick the limb is there, about.
    pub width: f32,
}

/// The most triangles of a segment whose indices the shader can count with 16 bits.
const MOST_TRIANGLES: usize = u16::MAX as usize / 3;
/// The most parts of a segment that the shader has room for.
const MOST_PARTS: usize = 12;
/// How many numbers the shader is told.
const TOLD: usize = 84;

/// Runs the game's shader that cuts.
pub struct Cutter {
    device: Device,
    queue: Queue,
    pipeline: ComputePipeline,
    layout: BindGroupLayout,
    /// The number of each of its buffers.
    bindings: Vec<shader::Binding>,
}

/// The shader's registers of what it reads and writes.
mod slot {
    use crate::shader::BindingKind::{self, Buffer, Constants, StorageBuffer};

    /// What [`told`](super::told) gives.
    pub const TOLD: (BindingKind, u32) = (Constants(21), 0);
    pub const OLD_TRIANGLES: (BindingKind, u32) = (Buffer, 0);
    pub const OLD_CORNERS: (BindingKind, u32) = (Buffer, 1);
    pub const COUNTS: (BindingKind, u32) = (StorageBuffer, 0);
    pub const CORNERS: (BindingKind, u32) = (StorageBuffer, 1);
    pub const BODY: (BindingKind, u32) = (StorageBuffer, 2);
    pub const BODY_END: (BindingKind, u32) = (StorageBuffer, 3);
    pub const LIMB: (BindingKind, u32) = (StorageBuffer, 4);
    pub const LIMB_END: (BindingKind, u32) = (StorageBuffer, 5);
    pub const BODY_CUFF: (BindingKind, u32) = (StorageBuffer, 6);
    pub const LIMB_CUFF: (BindingKind, u32) = (StorageBuffer, 7);
}

impl Cutter {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If the shader that cuts is missing or cannot be translated.
    pub fn new(device: &Device, queue: &Queue, groups: &[ShaderGroup<'_>]) -> shader::Result<Self> {
        const GROUP: usize = 183;
        let code = groups.get(GROUP).and_then(|group| group.compute.first());
        let code = code.ok_or_else(|| shader::Error::Unsupported("a package without a shader that cuts".into()))?;
        let shader::Translation { source, bindings } = translate(&Program::read(code.code)?, 0)?;
        let source = ShaderSource::Wgsl(source.into());
        let module = device.create_shader_module(ShaderModuleDescriptor { label: None, source });
        let entries: Vec<_> = bindings.iter().map(|binding| binding.layout(Stage::Compute)).collect();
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
        Ok(Self { device: device.clone(), queue: queue.clone(), pipeline, layout, bindings })
    }

    /// Cuts a segment. `parts` are its triangles with what becomes of them, from the body to the end of the limb. The
    /// game's shader has room for 12, and the others stay with the body.
    ///
    /// This waits for the graphics card.
    ///
    /// # Errors
    ///
    /// If the shader cannot read the shape, or the graphics card does not answer.
    pub fn cut(&self, source: &Source<'_>, parts: &[(Range<usize>, Side)], blade: &Blade) -> Result<Pieces, Error> {
        let has = |part| source.layout.offset(part).is_some();
        if !has(VertexPart::Bones) || !has(VertexPart::Position) || source.layout.has_full_precision() {
            return Err(Error::Corners);
        }
        // The game's shader counts from the start of the shape, and so cuts the wrong triangles of large ones.
        let first = parts.iter().map(|(range, _)| range.start).min().unwrap_or(0);
        let last = parts.iter().map(|(range, _)| range.end).max().unwrap_or(0);
        let triangles = source.triangles.get(first..last).unwrap_or_default();
        if triangles.len() > MOST_TRIANGLES {
            return Err(Error::TooMany(triangles.len()));
        }
        let parts: Vec<_> = parts.iter().map(|(range, side)| (range.start - first..range.end - first, *side)).collect();
        let layout = divided_layout(source.layout);
        let told = told(source.layout, triangles.len() * 3, &parts, blade);
        let answers = self.run(source.corners, triangles, layout, &told)?;
        answers.pieces(layout, blade)
    }

    /// Runs the shader and waits for what it made.
    fn run(
        &self,
        corners: &[u8],
        triangles: &[[u16; 3]],
        layout: VertexLayout,
        told: &[u32; TOLD],
    ) -> Result<Answers, Error> {
        /// The shader makes at most this many new corners of a triangle, and puts each into at most one list.
        const MOST_CORNERS: usize = 12;
        /// It reads and writes this many bytes at once.
        const AT_ONCE: usize = 16;

        let Self { device, queue, .. } = self;
        let padded = |mut bytes: Vec<u8>| {
            bytes.resize(bytes.len().next_multiple_of(AT_ONCE).max(AT_ONCE), 0);
            bytes
        };
        let indices = triangles.as_flattened().iter().flat_map(|index| index.to_ne_bytes()).collect();
        let (indices, old_corners) = (padded(indices), padded(corners.to_vec()));
        let most_corners = triangles.len().max(1) * MOST_CORNERS;
        let empty = |size: usize| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size: size.next_multiple_of(AT_ONCE) as u64,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let list = || empty(most_corners * size_of::<u16>());
        let counts = bytes(&Counts::NOTHING);
        let buffers = [
            (slot::TOLD, buffer(device, &bytes(told), BufferUsages::UNIFORM)),
            (slot::OLD_TRIANGLES, buffer(device, &indices, BufferUsages::STORAGE)),
            (slot::OLD_CORNERS, buffer(device, &old_corners, BufferUsages::STORAGE)),
            (slot::COUNTS, buffer(device, &counts, BufferUsages::STORAGE | BufferUsages::COPY_SRC)),
            (slot::CORNERS, empty(most_corners * layout.size())),
            (slot::BODY, empty(indices.len())),
            (slot::LIMB, list()),
            (slot::BODY_END, list()),
            (slot::LIMB_END, list()),
            (slot::BODY_CUFF, list()),
            (slot::LIMB_CUFF, list()),
        ];
        let entries = self.bindings.iter().map(|binding| {
            let (_, buffer) = buffers.iter().find(|(place, _)| *place == (binding.kind, binding.slot))?;
            Some(BindGroupEntry { binding: binding.number, resource: buffer.as_entire_binding() })
        });
        let entries: Option<Vec<_>> = entries.collect();
        let entries = entries.ok_or_else(|| shader::Error::Unsupported("another shader that cuts".into()))?;
        let group =
            device.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.layout, entries: &entries });

        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let mut pass = commands.begin_compute_pass(&ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
        drop(pass);
        let [.., counts, corners, body, limb, body_end, limb_end, body_cuff, limb_cuff] = &buffers;
        let wanted = [counts, corners, body, limb, body_end, limb_end, body_cuff, limb_cuff];
        let copies = wanted.map(|(_, buffer)| {
            let copy = device.create_buffer(&BufferDescriptor {
                label: None,
                size: buffer.size(),
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            commands.copy_buffer_to_buffer(buffer, 0, &copy, 0, buffer.size());
            copy
        });
        queue.submit([commands.finish()]);
        let [counts, corners, lists @ ..] = self.read(&copies)?;
        Ok(Answers { counts: Counts(numbers(&counts)), corners, lists })
    }

    /// The contents of buffers, as soon as the graphics card is done with them.
    fn read<const N: usize>(&self, buffers: &[Buffer; N]) -> Result<[Vec<u8>; N], Error> {
        let no_answer = |error: &dyn std::fmt::Display| Error::NoAnswer(error.to_string());
        let (sender, receiver) = mpsc::channel();
        for buffer in buffers {
            let sender = sender.clone();
            // Nobody listens any more if another buffer has failed.
            buffer.slice(..).map_async(MapMode::Read, move |result| drop(sender.send(result)));
        }
        drop(sender);
        self.device.poll(PollType::wait_indefinitely()).map_err(|error| no_answer(&error))?;
        for result in receiver {
            result.map_err(|error| no_answer(&error))?;
        }
        let mut contents = [const { Vec::new() }; N];
        for (contents, buffer) in iter::zip(&mut contents, buffers) {
            *contents = buffer.slice(..).get_mapped_range().map_err(|error| no_answer(&error))?.to_vec();
        }
        Ok(contents)
    }
}

/// What a corner consists of that the shader makes: what the others do, and how far it is from the plane.
fn divided_layout(old: VertexLayout) -> VertexLayout {
    const SIZE: u64 = 0xf;
    const PLACE_OF_DISTANCE: u32 = 36;
    const HAS_DISTANCE: u64 = 1 << 52;
    let size = old.bits & SIZE;
    let others = old.bits & !(SIZE | SIZE << PLACE_OF_DISTANCE);
    VertexLayout { bits: others | HAS_DISTANCE | (size + 1) | size << PLACE_OF_DISTANCE }
}

/// What the shader is told. `indices` is how many there are in the list that it gets.
///
/// What is too large for its place is cut off, as in the original.
pub fn told(
    layout: VertexLayout,
    indices: usize,
    parts: &[(Range<usize>, Side)],
    &Blade { place, to_body, bone }: &Blade,
) -> [u32; TOLD] {
    use VertexPart::{Bones, Color, Eye, Normal, SecondTexture, Tangent, Texture};

    let divided = divided_layout(layout);
    let offset = |layout: VertexLayout, part| layout.offset(part).unwrap_or(0) as u32;
    let vectors = [bone.row(0), bone.row(1), bone.row(2), place, to_body].map(|row| row.extend(0.0));
    let of_corners = [
        layout.size() as u32,
        offset(layout, Normal),
        offset(layout, Tangent),
        offset(layout, Texture),
        offset(layout, SecondTexture),
        offset(layout, Color),
        offset(layout, Bones),
        offset(divided, Eye),
    ];
    let of_parts = parts.iter().take(MOST_PARTS).flat_map(|(range, side)| {
        let triangles = ((range.start * 3) as u32) << 16 | u32::from(range.len() as u16);
        let is = |wanted| u32::from(*side == wanted);
        [triangles, is(Side::Sorted), is(Side::Body), is(Side::Limb)]
    });
    let numbers = vectors.iter().flat_map(|vector| vector.to_array()).map(f32::to_bits);
    let numbers = numbers.chain(of_corners).chain([divided.size() as u32, 0, 0, 0]);
    // The first is always 1, and the shader does not read it.
    let numbers = numbers.chain([1, parts.len().min(MOST_PARTS) as u32, indices as u32, 0]).chain(of_parts);
    let mut told = [0; TOLD];
    told.iter_mut().zip(numbers).for_each(|(told, number)| *told = number);
    told
}

/// How much the shader made, as it says itself.
struct Counts([u32; 28]);

impl Counts {
    /// What the shader wants to find before. It grows a box from here, and there is no bone with the number 255.
    const NOTHING: [u32; 28] = {
        let mut counts = [0; 28];
        let mut axis = 0;
        while axis < 3 {
            counts[axis] = f32::MAX.to_bits();
            counts[4 + axis] = f32::MIN.to_bits();
            axis += 1;
        }
        counts[15] = 255;
        counts
    };

    /// The box around all divided triangles, where the axes are those of the turned bone.
    fn bounds(&self) -> [Vec3; 2] {
        let corner = |start: usize| Vec3::from([0, 1, 2].map(|axis| f32::from_bits(self.0[start + axis])));
        [corner(0), corner(4)]
    }

    /// How many indices the lists for the end of the body, the limb, its end, and the torn skin of both have.
    fn indices(&self) -> [usize; 5] {
        [9, 10, 11, 12, 13].map(|place| self.0[place] as usize)
    }

    fn corners(&self) -> usize {
        self.0[24] as usize
    }

    fn section(&self, blade: &Blade) -> Option<Section> {
        let [least, most] = self.bounds();
        let size = most - least;
        (size.min_element() >= 0.0)
            .then(|| Section { center: blade.bone.transpose() * (least + size * 0.5), width: (size.y + size.z) * 0.5 })
    }
}

/// What the graphics card has written.
struct Answers {
    counts: Counts,
    corners: Vec<u8>,
    /// Triangles of the body, the limb, the ends of both, and the torn skin of both.
    lists: [Vec<u8>; 6],
}

impl Answers {
    fn pieces(self, layout: VertexLayout, blade: &Blade) -> Result<Pieces, Error> {
        let Self { counts, mut corners, lists: [body, limb, body_end, limb_end, body_cuff, limb_cuff] } = self;
        let [of_body_end, of_limb, of_limb_end, of_body_cuff, of_limb_cuff] = counts.indices();
        let too_much = || Error::NoAnswer("it says that it made more than there is room for".into());
        let take = |list: &[u8], count: usize| Some(triangles(list.get(..count * size_of::<u16>())?));
        let size = counts.corners() * layout.size();
        if size > corners.len() {
            return Err(too_much());
        }
        corners.truncate(size);
        // Those that leave the body have no corners there any more.
        let body = triangles(&body).into_iter().filter(|triangle| *triangle != [0; 3]).collect();
        Ok(Pieces {
            body,
            limb: take(&limb, of_limb).ok_or_else(too_much)?,
            layout,
            corners,
            body_end: take(&body_end, of_body_end).ok_or_else(too_much)?,
            limb_end: take(&limb_end, of_limb_end).ok_or_else(too_much)?,
            body_cuff: take(&body_cuff, of_body_cuff).ok_or_else(too_much)?,
            limb_cuff: take(&limb_cuff, of_limb_cuff).ok_or_else(too_much)?,
            section: counts.section(blade),
        })
    }
}

fn triangles(bytes: &[u8]) -> Vec<[u16; 3]> {
    let (triangles, _) = bytes.as_chunks::<6>();
    triangles.iter().map(|[a, b, c, d, e, f]| [[*a, *b], [*c, *d], [*e, *f]].map(u16::from_ne_bytes)).collect()
}

fn bytes(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_ne_bytes()).collect()
}

/// The first numbers of some bytes. What is missing is 0.
fn numbers<const N: usize>(bytes: &[u8]) -> [u32; N] {
    let mut numbers = [0; N];
    let (fours, _) = bytes.as_chunks();
    numbers.iter_mut().zip(fours).for_each(|(number, four)| *number = u32::from_ne_bytes(*four));
    numbers
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    /// That of the bodies of people: 32 bytes with a texture at 8, a normal at 12, a tangent at 16 and bones at 20.
    const BODY: VertexLayout = VertexLayout { bits: 0x0005_b000_5043_0208 };

    fn blade() -> Blade {
        Blade { place: Vec3::new(1.0, 2.0, 3.0), to_body: Vec3::NEG_X, bone: Mat3::from_rotation_z(FRAC_PI_2) }
    }

    #[test]
    fn new_corners_have_their_distance_at_the_end() {
        let new = divided_layout(BODY);
        assert_eq!(new.bits, 0x0015_b080_5043_0209);
        assert_eq!((new.size(), new.offset(VertexPart::Eye)), (36, Some(32)));
    }

    #[test]
    fn the_shader_gets_its_numbers_where_it_wants_them() {
        let parts = [(0..5, Side::Body), (5..7, Side::Divided), (7..8, Side::Sorted), (8..300, Side::Limb)];
        let told = told(BODY, 900, &parts, &blade());
        let vector = |row: usize| Vec3::from([0, 1, 2].map(|column| f32::from_bits(told[row * 4 + column])));
        // The rows of a matrix that turns x to y.
        assert!(vector(0).abs_diff_eq(Vec3::NEG_Y, 1e-6) && vector(1).abs_diff_eq(Vec3::X, 1e-6));
        assert_eq!([vector(2), vector(3), vector(4)], [Vec3::Z, Vec3::new(1.0, 2.0, 3.0), Vec3::NEG_X]);
        assert_eq!(told[20..36], [32, 12, 16, 8, 0, 0, 20, 32, 36, 0, 0, 0, 1, 4, 900, 0]);
        let expected =
            [[5, 0, 1, 0], [15 << 16 | 2, 0, 0, 0], [21 << 16 | 1, 1, 0, 0], [24 << 16 | 292, 0, 0, 1], [0; 4]];
        assert_eq!(told[36..56], *expected.as_flattened());
    }

    #[test]
    fn a_blade_is_the_same_in_another_space() {
        let origin = Transform { translation: Vec3::Z * 3.0, scale: 2.0, rotation: Mat3::from_rotation_z(FRAC_PI_2) };
        let moved = blade().in_shape(&origin);
        assert!(moved.place.abs_diff_eq(Vec3::new(1.0, -0.5, 0.0), 1e-6), "{moved:?}");
        assert!(moved.to_body.abs_diff_eq(Vec3::Y, 1e-6), "{moved:?}");
        assert_eq!(moved.bone, blade().bone);
    }

    /// Lists with room for two triangles, and two corners. `counts` are those of the lists and then of the corners.
    fn answers(counts: [u32; 5], corners: u32) -> Answers {
        let mut numbers = Counts::NOTHING;
        numbers[9..14].copy_from_slice(&counts);
        numbers[24] = corners;
        let list: Vec<u8> = [0_u16, 1, 2, 0, 0, 0].iter().flat_map(|index| index.to_ne_bytes()).collect();
        Answers { counts: Counts(numbers), corners: vec![0; 72], lists: [(); 6].map(|()| list.clone()) }
    }

    #[test]
    fn lists_end_where_the_shader_says() {
        let layout = divided_layout(BODY);
        let pieces = answers([3, 0, 6, 0, 3], 1).pieces(layout, &blade()).unwrap();
        // What has left the body is empty there.
        assert_eq!(pieces.body, [[0, 1, 2]]);
        let counts = [&pieces.body_end, &pieces.limb, &pieces.limb_end, &pieces.body_cuff, &pieces.limb_cuff];
        assert_eq!(counts.map(Vec::len), [1, 0, 2, 0, 1]);
        assert_eq!((pieces.corners.len(), pieces.section), (36, None));
        for wrong in [answers([9, 0, 0, 0, 0], 1), answers([0, 0, 0, 0, 9], 1), answers([0; 5], 3)] {
            assert!(matches!(wrong.pieces(layout, &blade()), Err(Error::NoAnswer(_))));
        }
    }

    #[test]
    fn the_middle_is_that_of_the_box_around_the_cut() {
        let mut counts = Counts::NOTHING;
        for (place, number) in [(0, 1.0_f32), (1, 2.0), (2, 3.0), (4, 2.0), (5, 6.0), (6, 9.0)] {
            counts[place] = number.to_bits();
        }
        let section = Counts(counts).section(&blade()).unwrap();
        assert!(section.center.abs_diff_eq(Vec3::new(4.0, -1.5, 6.0), 1e-6), "{section:?}");
        assert_eq!(section.width, 5.0);
    }
}
