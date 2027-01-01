//! Meshes of triangles, which files have in few bytes.
//!
//! They are divided into sections of up to 128 pieces. Most corners belong to a section, whose box they are measured in
//! with 32 bits. Those on the border of sections are shared and have 64 bits for the box of the whole mesh. A piece is a
//! triangle, two of them, or a solid shape.

use std::{ops::Range, sync::Arc};

use f4_core::maths::Transform;
use f4_formats::Result;
use f4_physics::{
    Bounds, METER, Shape,
    shape::{Mesh, Part, Triangle},
};
use glam::Vec3;

use super::{
    fields::{Fields, invalid},
    shape::Surfaces,
};

/// What sections share.
struct Tables<'a> {
    tree: Fields<'a>,
    /// Four corners for each piece.
    pieces: Vec<[u8; 4]>,
    /// Corners in the box of their section.
    packed: Vec<u32>,
    /// Corners in the box of the whole mesh.
    shared: Vec<u64>,
    /// Places in `shared`, and what is needed to read solid pieces.
    shared_places: Vec<u16>,
    /// Which surface the pieces have.
    runs: Vec<Run>,
    /// Turns what `shared` has into places.
    grid: Grid,
}

/// Pieces of a section, one after another, with the same surface.
#[derive(Clone, Copy)]
struct Run {
    surface: u16,
    first: u8,
    count: u8,
}

/// Steps along each axis in which corners are measured.
#[derive(Clone, Copy)]
struct Grid {
    origin: Vec3,
    step: Vec3,
}

/// A part of a mesh.
struct Section<'a> {
    fields: Fields<'a>,
    grid: Grid,
    first_packed: usize,
    /// Corners from this number on are shared.
    first_shared_corner: usize,
    /// Where the places of its shared corners start.
    first_shared_place: usize,
    /// Where the shared corners start that it can name.
    page: usize,
    pieces: Range<usize>,
    runs: Range<usize>,
}

/// Four numbers that stand for a piece.
enum Piece {
    /// Nothing is there.
    None,
    Triangle([u8; 3]),
    /// Two triangles that share the line between the first and the third corner.
    Quad([u8; 4]),
    /// Where its description is among the shared places, and its node in the tree of the section.
    Solid(u8, u8),
}

/// The corners that a mesh has so far, and the places there of those from the file.
struct Corners {
    points: Vec<Vec3>,
    packed: Vec<Option<u32>>,
    shared: Vec<Option<u32>>,
}

impl Grid {
    /// The highest numbers that fit into 11, 11 and 10 bits.
    const IN_32_BITS: [u32; 3] = [0x7ff, 0x7ff, 0x3ff];
    /// The same for 21, 21 and 22 bits.
    const IN_64_BITS: [u32; 3] = [0x1f_ffff, 0x1f_ffff, 0x3f_ffff];
    /// The same for 5, 5 and 6 bits.
    const IN_16_BITS: [u32; 3] = [0x1f, 0x1f, 0x3f];

    /// A grid whose highest numbers are at the far end of a box.
    fn of(bounds: Bounds, highest: [u32; 3]) -> Self {
        let highest = Vec3::from_array(highest.map(|number| number as f32));
        Self { origin: bounds.min, step: (bounds.max - bounds.min) * highest.recip() }
    }

    fn at(self, numbers: [u32; 3]) -> Vec3 {
        self.origin + Vec3::from_array(numbers.map(|number| number as f32)) * self.step
    }

    fn at_32_bits(self, corner: u32) -> Vec3 {
        let [x, y, z] = Self::IN_32_BITS;
        self.at([corner & x, corner >> 11 & y, corner >> 22 & z])
    }

    fn at_64_bits(self, corner: u64) -> Vec3 {
        let [x, y, z] = Self::IN_64_BITS;
        self.at([corner as u32 & x, (corner >> 21) as u32 & y, (corner >> 42) as u32 & z])
    }

    fn at_16_bits(self, corner: u16) -> Vec3 {
        let [x, y, z] = Self::IN_16_BITS;
        let corner = u32::from(corner);
        self.at([corner & x, corner >> 5 & y, corner >> 10 & z])
    }
}

impl From<[u8; 4]> for Piece {
    fn from(corners: [u8; 4]) -> Self {
        const NONE: [u8; 4] = [0xde, 0xad, 0xde, 0xad];
        match corners {
            NONE => Self::None,
            [place, node, c, d] if node == c && c == d => Self::Solid(place, node),
            [a, b, c, d] if c == d => Self::Triangle([a, b, c]),
            _ => Self::Quad(corners),
        }
    }
}

/// Reads a mesh. The surfaces of its triangles are added to `surfaces`.
pub fn read<'a>(shape: Fields<'a>, surfaces: &mut Surfaces<'a>) -> Result<Mesh> {
    let tables = Tables::read(shape.link("data")?.link("meshTree")?)?;
    let radius = shape.real("convexRadius")? * METER;
    let mut corners = Corners {
        points: Vec::new(),
        packed: vec![None; tables.packed.len()],
        shared: vec![None; tables.shared.len()],
    };
    let mut mesh = Mesh { radius, ..Mesh::default() };
    for section in tables.tree.structs("sections")? {
        let section = Section::read(section?)?;
        let invalid = || invalid(&section.fields.0, "its pieces do not fit together");
        let pieces = tables.pieces.get(section.pieces.clone()).ok_or_else(invalid)?;
        for (index, &piece) in pieces.iter().enumerate() {
            let triangles = match Piece::from(piece) {
                Piece::None => continue,
                Piece::Triangle(corners) => [Some(corners), None],
                Piece::Quad([a, b, c, d]) => [Some([a, b, c]), Some([a, c, d])],
                Piece::Solid(place, node) => {
                    let solid = tables.solid(&section, place, node, radius)?;
                    let material = tables.surface(&section, index).ok_or_else(invalid)?;
                    let material = surfaces.listed(material)?.unwrap_or(0);
                    mesh.solids.push(Part { shape: Arc::new(solid), place: Transform::IDENTITY, material });
                    continue;
                }
            };
            let material = surfaces.listed(tables.surface(&section, index).ok_or_else(invalid)?)?.unwrap_or(0);
            for triangle in triangles.into_iter().flatten() {
                let corners = triangle.map(|corner| corners.place(&tables, &section, corner));
                let [Some(a), Some(b), Some(c)] = corners else { return Err(invalid()) };
                mesh.triangles.push(Triangle { corners: [a, b, c], material });
            }
        }
    }
    mesh.points = corners.points;
    Ok(mesh)
}

impl<'a> Tables<'a> {
    fn read(tree: Fields<'a>) -> Result<Self> {
        let run = |[low, high, first, count]: [u8; 4]| Run { surface: u16::from_le_bytes([low, high]), first, count };
        Ok(Self {
            tree,
            pieces: tree.numbers("primitives", |corners| corners)?,
            packed: tree.numbers("packedVertices", u32::from_le_bytes)?,
            shared: tree.numbers("sharedVertices", u64::from_le_bytes)?,
            shared_places: tree.numbers("sharedVerticesIndex", u16::from_le_bytes)?,
            runs: tree.numbers("primitiveDataRuns", run)?,
            grid: Grid::of(bounds(tree.link("domain")?)?, Grid::IN_64_BITS),
        })
    }

    /// The number of a piece's surface.
    fn surface(&self, section: &Section, piece: usize) -> Option<u16> {
        let has_it = |run: &&Run| piece.checked_sub(run.first.into()).is_some_and(|piece| piece < run.count.into());
        self.runs.get(section.runs.clone())?.iter().find(has_it).map(|run| run.surface)
    }

    /// Reads a solid piece.
    fn solid(&self, section: &Section, place: u8, node: u8, radius: f32) -> Result<Shape> {
        let invalid = |problem: &str| invalid(&section.fields.0, problem);
        let cut_off = || invalid("a solid piece that is cut off");
        let first = (section.first_shared_place + usize::from(place)).checked_sub(section.first_shared_corner);
        let description = first.and_then(|first| self.shared_places.get(first..)).ok_or_else(cut_off)?;
        let [head, first_corner, rest @ ..] = description else { return Err(cut_off()) };
        let [kind, count] = head.to_le_bytes();
        let has_radius = kind >> 6 != 0;
        let radius = match rest {
            _ if !has_radius => radius,
            // The upper half of a number with 32 bits.
            [half, ..] => f32::from_bits(u32::from(*half) << 16) * METER,
            [] => return Err(cut_off()),
        };

        let count = usize::from(count);
        let corners = self.shared.get(section.page + usize::from(*first_corner)..).ok_or_else(cut_off)?;
        let in_node = |highest| section.bounds_of(node.into()).map(|bounds| Grid::of(bounds, highest));
        // Smaller corners are put into numbers with 64 bits, from the highest bits down.
        let small = |index: usize, per_number: usize| {
            let bits = u64::BITS as usize / per_number;
            corners.get(index / per_number).map(|corners| corners >> ((per_number - 1 - index % per_number) * bits))
        };
        let points: Option<Vec<Vec3>> = match kind >> 4 & 3 {
            0 => {
                corners.get(..count).map(|corners| corners.iter().map(|&corner| self.grid.at_64_bits(corner)).collect())
            }
            1 => {
                let grid = in_node(Grid::IN_32_BITS)?;
                (0..count).map(|index| small(index, 2).map(|corner| grid.at_32_bits(corner as u32))).collect()
            }
            2 => {
                let grid = in_node(Grid::IN_16_BITS)?;
                (0..count).map(|index| small(index, 4).map(|corner| grid.at_16_bits(corner as u16))).collect()
            }
            _ => return Err(invalid("corners that are stored in another way")),
        };
        let mut points = points.ok_or_else(cut_off)?;
        for point in &mut points {
            *point *= METER;
        }
        match (kind & 0xf, &points[..]) {
            (0, &[center, ..]) => Ok(Shape::Sphere { center, radius }),
            (1, &[from, to, ..]) => Ok(Shape::Capsule { ends: [from, to], radius }),
            (2, [_, ..]) => Ok(Shape::Convex { points, sides: Vec::new(), radius }),
            _ => Err(invalid("a solid piece of another kind")),
        }
    }
}

impl<'a> Section<'a> {
    fn read(fields: Fields<'a>) -> Result<Self> {
        /// A number with a count in its lowest 8 bits.
        fn with_count(fields: Fields, name: &str) -> Result<(usize, usize)> {
            let both = fields.link(name)?.number("data")?;
            Ok((both >> 8, both & 0xff))
        }
        let numbers = fields.numbers("codecParms", f32::from_le_bytes)?;
        let [x, y, z, step_x, step_y, step_z] = numbers[..] else {
            return Err(invalid(&fields.0, "there is no grid"));
        };
        let (first_shared_place, first_shared_corner) = with_count(fields, "sharedVertices")?;
        let (first_piece, pieces) = with_count(fields, "primitives")?;
        let (first_run, runs) = with_count(fields, "dataRuns")?;
        Ok(Self {
            fields,
            grid: Grid { origin: Vec3::new(x, y, z), step: Vec3::new(step_x, step_y, step_z) },
            first_packed: fields.number("firstPackedVertex")?,
            first_shared_corner,
            first_shared_place,
            page: fields.number("page")? << 16,
            pieces: first_piece..first_piece + pieces,
            runs: first_run..first_run + runs,
        })
    }

    /// The box of a node in its tree, in meters. Solid pieces with small corners are measured in theirs.
    fn bounds_of(&self, wanted: usize) -> Result<Bounds> {
        /// The sides of a box are this part of its parent's size away from those, times the square of 4 bits.
        const STEP: f32 = 1.0 / 226.0;
        let nodes = self.fields.numbers("nodes", |node: [u8; 4]| node)?;
        let mut bounds = bounds(self.fields.link("domain")?)?;
        let mut node = 0;
        while node != wanted {
            let invalid = || invalid(&self.fields.0, "a solid piece without a node");
            let &[.., data] = nodes.get(node).ok_or_else(invalid)?;
            let has_children = data & 1 != 0;
            // The first child comes next, and the second one after all that is below the first.
            let second = node + usize::from(data & !1);
            if !has_children || second <= node {
                return Err(invalid());
            }
            node = if wanted >= second { second } else { node + 1 };
            let &[x, y, z, _] = nodes.get(node).ok_or_else(invalid)?;
            let squares = |shift: u8| Vec3::from_array([x, y, z].map(|axis| f32::from(axis >> shift & 0xf).powi(2)));
            let step = (bounds.max - bounds.min) * STEP;
            bounds = Bounds { min: bounds.min + squares(4) * step, max: bounds.max - squares(0) * step };
        }
        Ok(bounds)
    }
}

impl Corners {
    /// The place of a corner among the points, which is added if it is new.
    fn place(&mut self, tables: &Tables, section: &Section, corner: u8) -> Option<u32> {
        let corner = usize::from(corner);
        let (known, point) = if let Some(shared) = corner.checked_sub(section.first_shared_corner) {
            let index = section.page + usize::from(*tables.shared_places.get(section.first_shared_place + shared)?);
            (self.shared.get_mut(index)?, tables.grid.at_64_bits(tables.shared[index]))
        } else {
            let index = section.first_packed + corner;
            (self.packed.get_mut(index)?, section.grid.at_32_bits(*tables.packed.get(index)?))
        };
        if known.is_none() {
            *known = u32::try_from(self.points.len()).ok();
            self.points.push(point * METER);
        }
        *known
    }
}

/// A box of Havok, in meters.
fn bounds(fields: Fields) -> Result<Bounds> {
    Ok(Bounds { min: fields.vector("min")?, max: fields.vector("max")? })
}
