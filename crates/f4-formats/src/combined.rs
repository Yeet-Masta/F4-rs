//! What the editor prepares for cells: shapes that many objects share (`.csg`), and a list of the files
//! that each cell needs (`.cdx`).
//!
//! The objects themselves are meshes with [`CombinedShapes`](crate::nif::shape::CombinedShapes), which
//! say where in the `.csg` file their triangles are.

use std::{fs::File, io::Read, path::Path};

use flate2::read::ZlibDecoder;

use crate::{
    Error, Result,
    archive::{PathHash, read_at},
    nif::shape::VertexLayout,
    reader::Reader,
};

/// Size of an unpacked page.
const PAGE: usize = 0x1_0000;

/// An open `.csg` file: the list of its shapes in memory, their triangles on the disk.
#[derive(Debug)]
pub struct SharedShapes {
    file: File,
    pages: Vec<Page>,
    shapes: Vec<SharedShape>,
}

#[derive(Clone, Copy, Debug)]
struct Page {
    size: u32,
    offset: u32,
}

/// What a shape in a `.csg` file consists of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedShape {
    /// The place that meshes know it by.
    pub offset: u32,
    /// What a vertex consists of.
    pub layout: VertexLayout,
    /// How many vertices it has.
    pub vertices: u32,
    /// How many indices of vertices it has, three for each triangle of each level of detail.
    pub indices: u32,
}

impl SharedShape {
    /// Size of its vertices and indices in bytes.
    pub fn size(&self) -> usize {
        self.vertices as usize * self.layout.size() + self.indices as usize * 2
    }
}

impl SharedShapes {
    /// Reads the list of shapes of a `.csg` file.
    ///
    /// # Errors
    ///
    /// If the file cannot be read, or its list is broken.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let file = File::open(path)?;
        let header = read_at(&file, 0, 12)?;
        let mut header = Reader::new(&header);
        if header.bytes(4)? != b"bcsg" {
            return Err(header.invalid("this is not a file of combined shapes"));
        }
        let [shapes, pages]: [u32; 2] = header.read()?;
        let size = pages as usize * 8 + shapes as usize * 20;
        let lists = read_at(&file, 12, size)?;
        let mut lists = Reader::new(&lists);
        let pages =
            lists.list(pages as usize)?.into_iter().map(|[size, offset]: [u32; 2]| Page { size, offset }).collect();
        let shapes =
            lists.list(shapes as usize)?.into_iter().map(|[offset, low, high, vertices, indices]: [u32; 5]| {
                let layout = VertexLayout { bits: u64::from(high) << 32 | u64::from(low) };
                SharedShape { offset, layout, vertices, indices }
            });
        let mut shapes: Vec<_> = shapes.collect();
        shapes.sort_by_key(|shape| shape.offset);
        lists.finish()?;
        Ok(Self { file, pages, shapes })
    }

    /// The shapes in the file, by place.
    pub fn shapes(&self) -> &[SharedShape] {
        &self.shapes
    }

    /// Looks for the shape that a mesh names.
    pub fn find(&self, offset: u32) -> Option<&SharedShape> {
        self.shapes.binary_search_by_key(&offset, |shape| shape.offset).ok().map(|index| &self.shapes[index])
    }

    /// The vertices of a shape, and behind them its indices.
    ///
    /// # Errors
    ///
    /// If the file cannot be read, or the shape is broken.
    pub fn read(&self, shape: &SharedShape) -> Result<Vec<u8>> {
        let start = shape.offset as usize;
        let first = start / PAGE;
        let end = start + shape.size();
        let mut data = Vec::new();
        for page in first..end.div_ceil(PAGE) {
            data.append(&mut self.page(page)?);
        }
        // Only the last page can be shorter.
        let start = start - first * PAGE;
        let wanted = start..start + shape.size();
        let left = data.len().saturating_sub(start);
        data.get(wanted).map(<[u8]>::to_vec).ok_or(Error::EndOfData {
            position: shape.offset as usize,
            wanted: shape.size(),
            left,
        })
    }

    /// Unpacks a page.
    fn page(&self, index: usize) -> Result<Vec<u8>> {
        let page = self.pages.get(index).ok_or(Error::EndOfData { position: index * PAGE, wanted: PAGE, left: 0 })?;
        let packed = read_at(&self.file, page.offset.into(), page.size as usize)?;
        let mut data = Vec::with_capacity(PAGE);
        ZlibDecoder::new(packed.as_slice()).take(PAGE as u64 + 1).read_to_end(&mut data)?;
        let is_last = index + 1 == self.pages.len();
        if data.len() > PAGE || (data.len() < PAGE && !is_last) {
            let problem = format!("page {index} has {} bytes", data.len());
            return Err(Error::Invalid { position: page.offset as usize, problem });
        }
        Ok(data)
    }
}

/// A cell in a `.cdx` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CellKey {
    /// An exterior cell.
    Exterior {
        /// Number of its world.
        world: u32,
        /// Position from west to east, between -2048 and 2047.
        x: i16,
        /// Position from south to north, between -2048 and 2047.
        y: i16,
    },
    /// The number of an interior cell.
    Interior(u32),
}

/// Something that a cell needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellNeed {
    /// A shape in a `.csg` file.
    Shape {
        /// Checksum of the file's name without extension.
        file: u32,
        /// Place in it, for [`SharedShapes::find`].
        offset: u32,
    },
    /// A material for lit surfaces.
    Surface(PathHash),
    /// A material for effects.
    Effect(PathHash),
    /// A texture, and whether its colors are sRGB.
    Texture(PathHash, bool),
    /// A mesh.
    Mesh(PathHash),
    /// An object whose place in the world is part of a combined mesh.
    Reference {
        /// Number of the cell.
        cell: u32,
        /// Number of the object.
        id: u32,
    },
    /// What can be seen from where, in a `.uvd` file.
    Visibility(PathHash),
    /// A file of a kind that the editor did not know.
    Unknown {
        /// Checksum of its name without extension.
        file: u32,
        /// Checksum of its folder.
        folder: u32,
    },
}

/// Reads a `.cdx` file: what each cell needs, in the order of the file.
///
/// # Errors
///
/// If the data is no such file.
pub fn read_cell_needs(data: &[u8]) -> Result<Vec<(CellKey, CellNeed)>> {
    let mut reader = Reader::new(data);
    if reader.bytes(4)? != b"bcdx" {
        return Err(reader.invalid("this is not a list of what cells need"));
    }
    let count: u32 = reader.read()?;
    let mut needs = Vec::with_capacity((count as usize).min(reader.left() / 16));
    for _ in 0..count {
        let [cell, thing]: [u64; 2] = reader.read()?;
        needs.push((
            CellKey::new(cell),
            CellNeed::new((cell & 0x7f) as u8, thing)
                .ok_or_else(|| reader.invalid(format!("no such kind of file: {}", cell & 0x7f)))?,
        ));
    }
    reader.finish()?;
    Ok(needs)
}

impl CellKey {
    fn new(bits: u64) -> Self {
        /// Takes the 12 bits from `at` as a number with a sign.
        fn position(bits: u64, at: u32) -> i16 {
            ((bits >> at) as i16) << 4 >> 4
        }
        let id = (bits >> 32) as u32;
        if bits & 0x80 != 0 {
            Self::Interior(id)
        } else {
            Self::Exterior { world: id, x: position(bits, 20), y: position(bits, 8) }
        }
    }
}

impl CellNeed {
    fn new(kind: u8, bits: u64) -> Option<Self> {
        let [file, folder] = [bits as u32, (bits >> 32) as u32];
        let hash = |extension: &[u8; 4]| PathHash { file, extension: u32::from_le_bytes(*extension), folder };
        Some(match kind {
            0 => Self::Shape { file: folder, offset: file },
            1 => Self::Surface(hash(b"bgsm")),
            2 => Self::Effect(hash(b"bgem")),
            3 | 4 => Self::Texture(hash(b"dds\0"), kind == 4),
            5 => Self::Mesh(hash(b"nif\0")),
            6 => Self::Reference { cell: folder, id: file },
            7 => Self::Visibility(hash(b"uvd\0")),
            8 => Self::Unknown { file, folder },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_have_a_sign() {
        let key = CellKey::new(0x000a_7ff4_ffff_f801);
        assert_eq!(key, CellKey::Exterior { world: 0x000a_7ff4, x: -1, y: -8 });
        assert_eq!(CellKey::new(0x16d8_0000_0086), CellKey::Interior(0x16d8));
    }

    #[test]
    fn unknown_kinds_are_refused() {
        let mut data = b"bcdx\x01\0\0\0".to_vec();
        data.extend_from_slice(&[9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(read_cell_needs(&data).is_err());
    }
}
