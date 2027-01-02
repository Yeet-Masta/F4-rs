//! Triangles, and the bones that move them.

pub mod extra;

use f4_core::maths::{Sphere, Transform};
use f4_core::name::Name;
use glam::Vec3;

use super::{
    Link,
    block::{Input, Read, parts},
    object::{Placed, rotation_first},
};
use crate::Result;

parts! {
    /// What all shapes have.
    pub struct Geometry {
        /// Its place.
        pub placed: Placed,
        /// The sphere around it.
        pub bound: Sphere,
        /// A [`Skin`], if bones move it.
        pub skin: Link,
        /// How it looks: a shader.
        pub shader: Link,
        /// An [`Alpha`](super::material::Alpha), if one can look through it.
        pub alpha: Link,
        /// What a vertex consists of.
        pub layout: VertexLayout,
    }

    /// What a vertex consists of, and where. The game's own code for its shaders.
    #[derive(Copy, PartialEq, Eq)]
    pub struct VertexLayout {
        /// The lowest four bits are the size of a vertex in units of four bytes.
        pub bits: u64,
    }

    /// Triangles that get simpler with the distance.
    pub struct LevelsTriShape {
        /// All triangles.
        pub shape: TriShape,
        /// How many triangles each level has.
        pub triangles: [u32; 3],
    }

    /// Triangles in groups that can be hidden, such as the parts of a body.
    pub struct SegmentedTriShape {
        /// All triangles.
        pub shape: TriShape,
        /// The groups.
        pub segments: Segments,
    }

    /// A group of triangles.
    pub struct Segment {
        /// Its first index.
        pub start: u32,
        /// How many triangles it has.
        pub triangles: u32,
        /// The group that it is a part of, or `u32::MAX`.
        pub parent: u32,
        /// How many of the next groups are parts of it.
        pub parts: u32,
    }

    /// What a group of triangles is of.
    pub struct SegmentUse {
        /// Number of the body part.
        pub slot: u32,
        /// Checksum of the bone's name.
        pub bone: u32,
        /// Where a cut can go through it.
        pub cuts: Vec<f32>,
    }

    /// Positions of vertices, for shapes that change on the processor.
    pub struct PositionData {
        /// What it is called.
        pub name: Name,
        /// The numbers, as 16-bit floats.
        pub numbers: Vec<u16>,
    }

    /// Many copies of shapes in one draw call. The triangles are in a `.csg` file.
    pub struct CombinedShapes {
        /// What it is called.
        pub name: Name,
        /// What a vertex consists of.
        pub layout: VertexLayout,
        /// How many vertices there are in total.
        pub vertices: u32,
        /// How many triangles there are in total.
        pub triangles: u32,
        /// How leaves move in the wind.
        pub leaves: [f32; 2],
        /// Where the triangles are, and the copies of them.
        pub shapes: Shared,
    }

    /// Where the triangles of a shape are.
    #[derive(Copy, PartialEq, Eq)]
    pub struct SharedShape {
        /// Checksum of the file's name.
        pub file: u32,
        /// Place in the file.
        pub offset: u32,
    }

    /// One shape and its copies.
    pub struct SharedCopies {
        /// How many vertices it has.
        pub vertices: u32,
        /// How many levels of detail it has.
        pub levels: u32,
        /// For each level, how many triangles there are, and the first index.
        pub triangles: [[u32; 2]; 3],
        /// The copies.
        pub copies: Vec<SharedCopy>,
        /// What a vertex consists of.
        pub layout: VertexLayout,
    }

    /// Which bones move a shape.
    pub struct Skin {
        /// The node with the bones.
        pub skeleton: Link,
        /// A [`SkinBones`].
        pub data: Link,
        /// The bones.
        pub bones: Vec<Link>,
        /// Factors for the size of the bones, if there are any.
        pub scales: Vec<Vec3>,
    }

    /// How a shape was fitted to its bones.
    pub struct SkinBones {
        /// One for each bone.
        pub bones: Vec<SkinBone>,
    }
}

/// Triangles.
#[derive(Clone, Debug)]
pub struct TriShape {
    /// What all shapes have.
    pub geometry: Geometry,
    /// How many vertices there are.
    pub vertex_count: u16,
    /// The vertices, for the graphics card.
    pub vertices: Vec<u8>,
    /// The three vertices of each triangle. Combined shapes have no triangles here.
    pub triangles: Vec<[u16; 3]>,
}

/// Groups of triangles.
#[derive(Clone, Debug)]
pub struct Segments {
    /// How many triangles are in groups, or twice that. The shape can have fewer or more.
    pub triangles: u32,
    /// The groups, each followed by its parts.
    pub segments: Vec<Segment>,
    /// Index of each group that is not a part of another. Empty if there are no parts.
    pub tops: Vec<u32>,
    /// What each group and part is of. Empty if there are no parts.
    pub uses: Vec<SegmentUse>,
    /// The file (`.ssf`) with the shape of cuts. Empty if there are no parts.
    pub file: Box<str>,
}

/// Shapes in a `.csg` file, and the copies of each.
#[derive(Clone, Debug)]
pub struct Shared {
    /// Where the shapes are.
    pub shapes: Vec<SharedShape>,
    /// The copies of each.
    pub copies: Vec<SharedCopies>,
}

/// One copy of a shape.
#[derive(Clone, Debug)]
pub struct SharedCopy {
    /// Which line of the palette to use.
    pub palette_scale: f32,
    /// Where it is.
    pub transform: Transform,
    /// The sphere around it.
    pub bound: Sphere,
}

/// How a shape was fitted to a bone.
#[derive(Clone, Debug)]
pub struct SkinBone {
    /// The sphere around the vertices that the bone moves.
    pub bound: Sphere,
    /// From the shape to the bone.
    pub transform: Transform,
}

/// What a vertex can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VertexPart {
    /// Its place.
    Position,
    /// Its place in the texture.
    Texture,
    /// Its place in a second texture.
    SecondTexture,
    /// Where the surface faces.
    Normal,
    /// Where the texture's horizontal axis points.
    Tangent,
    /// Its color.
    Color,
    /// Which bones move it, and how much.
    Bones,
    /// How much of each texture of the land it shows.
    Land,
    /// What eyes and faces need.
    Eye,
}

impl VertexLayout {
    /// The size of a vertex in bytes.
    pub fn size(self) -> usize {
        (self.bits & 0xf) as usize * 4
    }

    /// Where in a vertex a part of it is, in bytes. `None` if vertices do not have it.
    pub fn offset(self, part: VertexPart) -> Option<usize> {
        /// Behind the places of the parts, there is a bit for each.
        const FIRST_BIT: u32 = 44;
        let number = part as u32;
        let is_there = self.bits >> (FIRST_BIT + number) & 1 != 0;
        is_there.then(|| (self.bits >> (4 + number * 4) & 0xf) as usize * 4)
    }

    /// Whether positions are 32-bit floats. They are 16-bit floats otherwise.
    pub fn has_full_precision(self) -> bool {
        const BIT: u32 = 54;
        self.bits >> BIT & 1 != 0
    }
}

impl Read for TriShape {
    fn read(input: &mut Input) -> Result<Self> {
        let geometry: Geometry = input.read()?;
        let triangles: u32 = input.read()?;
        let vertex_count: u16 = input.read()?;
        let size: u32 = input.read()?;
        if size == 0 {
            return Ok(Self { geometry, vertex_count, vertices: Vec::new(), triangles: Vec::new() });
        }
        let vertices = usize::from(vertex_count) * geometry.layout.size();
        if size as usize != vertices + triangles as usize * 6 {
            return Err(input.invalid(format!("{size} bytes for {vertex_count} vertices and {triangles} triangles")));
        }
        Ok(Self { geometry, vertex_count, vertices: input.bytes(vertices)?.into(), triangles: input.list(triangles)? })
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        self.geometry.each_link(see);
    }
}

impl Read for Segments {
    fn read(input: &mut Input) -> Result<Self> {
        let [triangles, tops, count]: [u32; 3] = input.read()?;
        let segments = input.list(count)?;
        if tops == count {
            return Ok(Self { triangles, segments, tops: Vec::new(), uses: Vec::new(), file: Box::default() });
        }
        if input.read::<[u32; 2]>()? != [tops, count] {
            return Err(input.invalid("two different numbers of segments"));
        }
        let tops = input.list(tops)?;
        let uses = input.list(count)?;
        let length: u16 = input.read()?;
        let file = crate::reader::text(input.bytes(length.into())?).into();
        Ok(Self { triangles, segments, tops, uses, file })
    }
}

impl Read for Shared {
    fn read(input: &mut Input) -> Result<Self> {
        let shapes: Vec<SharedShape> = input.read()?;
        let copies = input.list(shapes.len() as u64)?;
        Ok(Self { shapes, copies })
    }
}

impl Read for SharedCopy {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self { palette_scale: input.read()?, transform: rotation_first(input)?, bound: input.read()? })
    }
}

impl Read for SkinBone {
    fn read(input: &mut Input) -> Result<Self> {
        Ok(Self { bound: input.read()?, transform: rotation_first(input)? })
    }
}
