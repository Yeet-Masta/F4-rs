//! Puts a joined mesh together from the shapes that it shares with others.

use std::{collections::HashMap, io, path::Path};

use f4_formats::{
    Error, Result,
    archive::PathHash,
    combined::SharedShapes,
    nif::{
        Block, Nif,
        shape::{CombinedShapes, SharedCopies, SharedShape, TriShape},
    },
};
use f4_render::{
    Features,
    batch::{self, Joined},
};

use crate::mesh;

/// The `.csg` files with the triangles of joined meshes, which stay open.
#[derive(Debug, Default)]
pub struct SharedFiles(HashMap<u32, SharedShapes>);

impl SharedFiles {
    /// Opens all in a `Data` folder.
    ///
    /// # Errors
    ///
    /// If the folder or one of them cannot be read.
    pub fn open(data: &Path) -> Result<Self> {
        let mut files = HashMap::new();
        for entry in std::fs::read_dir(data)? {
            let path = entry?.path();
            if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("csg")) {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                files.insert(PathHash::new(&name).file, SharedShapes::open(&path)?);
            }
        }
        Ok(Self(files))
    }

    /// The corners and the indices of a shape.
    fn read(&self, shape: SharedShape) -> Result<Vec<u8>> {
        let missing = || io::Error::new(io::ErrorKind::NotFound, format!("there is no shared shape {shape:?}"));
        let file = self.0.get(&shape.file).ok_or_else(missing)?;
        file.read(file.find(shape.offset).ok_or_else(missing)?)
    }
}

/// Triangles of a joined mesh with the same look.
#[derive(Clone, Debug)]
pub struct JoinedPart<'a> {
    /// Which block of the file it is.
    pub block: usize,
    /// What the file says about its look. It has no triangles.
    pub shape: &'a TriShape,
    /// The triangles of all copies.
    pub joined: Vec<Joined>,
    /// Whether the line of a palette is in the colors of the corners.
    pub has_palette_lines: bool,
}

/// Reads the triangles of a joined mesh, for each look that is in it.
///
/// # Errors
///
/// If a shared shape is missing or broken, or something in the file does not say which it shares.
pub fn parts<'a>(file: &'a Nif, shared: &SharedFiles) -> Result<Vec<JoinedPart<'a>>> {
    let parts = mesh::parts(file).into_iter().map(|mesh::Part { block, shape, .. }| {
        let broken = |problem: &str| Error::Invalid { position: 0, problem: format!("block {block}: {problem}") };
        let combined = combined_shapes(file, shape).ok_or_else(|| broken("it has no shared shapes"))?;
        let has_palette_lines = has_palette(file, shape);
        let joined = join(combined, shared, has_palette_lines)?;
        let joined = joined.ok_or_else(|| broken("its shared shapes do not fit it"))?;
        Ok(JoinedPart { block, shape, joined, has_palette_lines })
    });
    parts.collect()
}

/// What a shape of a joined mesh says about the copies in it.
pub fn combined_shapes<'a>(file: &'a Nif, shape: &TriShape) -> Option<&'a CombinedShapes> {
    shape.geometry.placed.object.extra_data.iter().find_map(|&link| match file.get(link)? {
        Block::BSPackedCombinedSharedGeomDataExtra(combined) => Some(&**combined),
        _ => None,
    })
}

/// Whether a shape is a surface whose colors are from a palette.
fn has_palette(file: &Nif, shape: &TriShape) -> bool {
    let Some(Block::BSLightingShaderProperty(look)) = file.get(shape.geometry.shader) else { return false };
    let features = Features::from_bits_retain(look.surface.shader.flags);
    features.intersects(Features::PALETTE_COLOR | Features::PALETTE_ALPHA)
}

/// Gives nothing if a shape is not what the mesh says.
fn join(combined: &CombinedShapes, shared: &SharedFiles, has_palette: bool) -> Result<Option<Vec<Joined>>> {
    let mut shapes = Vec::new();
    for (&shape, copies) in combined.shapes.shapes.iter().zip(&combined.shapes.copies) {
        let mut corners = shared.read(shape)?;
        let size = copies.vertices as usize * copies.layout.size();
        let Some((_, indices)) = corners.split_at_checked(size) else { return Ok(None) };
        let indices: Vec<_> = indices.as_chunks().0.iter().map(|&index| u16::from_le_bytes(index)).collect();
        corners.truncate(size);
        shapes.push((corners, indices, copies));
    }
    let Some((.., SharedCopies { layout, .. })) = shapes.first() else { return Ok(Some(Vec::new())) };
    if shapes.iter().any(|(.., copies)| copies.layout != *layout) {
        return Ok(None);
    }
    let copies = shapes.iter().flat_map(|(corners, indices, copies)| {
        copies.copies.iter().map(|copy| batch::ShapeCopy {
            corners,
            triangles: indices.as_chunks().0,
            place: copy.transform,
            bound: copy.bound,
            palette_line: has_palette.then_some(copy.palette_scale),
        })
    });
    Ok(batch::join(*layout, &copies.collect::<Vec<_>>()))
}
