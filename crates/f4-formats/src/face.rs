//! Shapes of faces (`.tri`) and what emotions look like (`FaceEmotions.bin`).

use glam::Vec3;

use crate::{
    Result,
    reader::{Reader, text},
};

/// A face, and how each of its expressions moves the vertices.
#[derive(Clone, Debug)]
pub struct FaceShape {
    /// The vertices without any expression.
    pub vertices: Vec<Vec3>,
    /// The three vertices of each triangle.
    pub triangles: Vec<[u32; 3]>,
    /// The position in the texture for each vertex of [`Self::texture_triangles`].
    pub texture_points: Vec<[f32; 2]>,
    /// The three texture points of each triangle.
    pub texture_triangles: Vec<[u32; 3]>,
    /// The expressions.
    pub morphs: Vec<FaceMorph>,
}

/// How an expression moves the vertices of a face.
#[derive(Clone, Debug)]
pub struct FaceMorph {
    /// What it is called.
    pub name: Box<str>,
    /// What to multiply the offsets with.
    pub scale: f32,
    /// How far each vertex moves.
    pub offsets: Vec<[i16; 3]>,
}

impl FaceShape {
    /// Reads a `.tri` file.
    ///
    /// The format also has rectangles, labels on vertices and surfaces, and expressions that only list the
    /// vertices that they move. No file of the game has any, so files with them are refused.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        if reader.bytes(8)? != b"FRTRI003" {
            return Err(reader.invalid("this is not the shape of a face"));
        }
        let [vertices, triangles, rectangles, vertex_labels, surface_labels]: [u32; 5] = reader.read()?;
        let [texture_points, extra, morphs, listed_morphs, listed_vertices]: [u32; 5] = reader.read()?;
        let reserved: [u32; 4] = reader.read()?;
        if [rectangles, vertex_labels, surface_labels, listed_morphs, listed_vertices] != [0; 5] || reserved != [0; 4] {
            return Err(reader.invalid("the face has something that no file of the game has"));
        }
        if extra != 1 || texture_points == 0 {
            return Err(reader.invalid("the face has no texture points of its own"));
        }

        let positions = reader.list(vertices as usize)?.into_iter().map(Vec3::from_array).collect();
        let triangle_list = reader.list(triangles as usize)?;
        let texture_points = reader.list(texture_points as usize)?;
        let texture_triangles = reader.list(triangles as usize)?;
        let morphs = (0..morphs).map(|_| {
            let length: u32 = reader.read()?;
            let name = text(reader.bytes(length as usize)?).into();
            Ok(FaceMorph { name, scale: reader.read()?, offsets: reader.list(vertices as usize)? })
        });
        let morphs = morphs.collect::<Result<_>>()?;
        reader.finish()?;
        Ok(Self { vertices: positions, triangles: triangle_list, texture_points, texture_triangles, morphs })
    }
}

/// What a face looks like in an emotion, or while it says a sound.
#[derive(Clone, Debug)]
pub struct Emotion {
    /// What it is called.
    pub name: Box<str>,
    /// How strong each expression of the face is.
    pub expressions: [f32; 54],
    /// The emotions that can follow it.
    pub next: Vec<EmotionChange>,
}

/// How one emotion becomes another.
#[derive(Clone, Copy, Debug)]
pub struct EmotionChange {
    /// Index of the other emotion.
    pub to: u32,
    /// Which of the game's eight kinds of change it is.
    pub kind: u32,
    /// Numbers for the change. Their meaning depends on the kind.
    pub values: [u32; 4],
}

/// Reads `FaceEmotions.bin`.
///
/// # Errors
///
/// If the data is no such file.
pub fn read_emotions(data: &[u8]) -> Result<Vec<Emotion>> {
    const KINDS: u32 = 8;
    let mut reader = Reader::new(data);
    if reader.read::<u32>()? != 0x57a7_face {
        return Err(reader.invalid("this is not a list of emotions"));
    }
    let [version, size]: [u32; 2] = reader.read()?;
    if version != 2 || size as usize != size_of::<EmotionChange>() {
        return Err(reader.invalid(format!("version {version} of emotions is not known")));
    }
    let [count, start]: [u32; 2] = reader.read()?;
    let names = (0..count).map(|_| Ok(text(reader.until_zero()?).into())).collect::<Result<Vec<Box<str>>>>()?;
    let gap = (start as usize).checked_sub(reader.position()).ok_or_else(|| reader.invalid("too many names"))?;
    if reader.bytes(gap)?.iter().any(|&byte| byte != 0) {
        return Err(reader.invalid("something follows the names"));
    }

    let expressions: Vec<[f32; 54]> = reader.list(names.len())?;
    let ends: Vec<u32> = reader.list(names.len() + 1)?;
    let changes: Vec<[u32; 6]> = reader.list(ends[names.len()] as usize)?;
    let changes: Vec<_> =
        changes.into_iter().map(|[to, kind, a, b, c, d]| EmotionChange { to, kind, values: [a, b, c, d] }).collect();
    if let Some(change) = changes.iter().find(|change| change.to >= count || change.kind >= KINDS) {
        return Err(reader.invalid(format!("no such change of emotions: {change:?}")));
    }
    let emotions =
        names.into_iter().zip(expressions).zip(ends.array_windows()).map(|((name, expressions), &[from, to])| {
            let next =
                changes.get(from as usize..to as usize).ok_or_else(|| reader.invalid("changes in a wrong order"))?;
            Ok(Emotion { name, expressions, next: next.to_vec() })
        });
    let emotions = emotions.collect::<Result<_>>()?;
    reader.finish()?;
    Ok(emotions)
}
