//! Limbs that the game's own shader cuts off, on `llvmpipe`.

mod divided;
mod ends;
mod pictures;
mod told;

use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};

use f4_core::{name::Name, random::Random};
use f4_formats::{
    archive::Archive,
    body::SegmentBones,
    nif::{
        Block, Nif,
        shape::{SegmentedTriShape, SkinBones, TriShape},
    },
};
use f4_oracle::data::{archives, each, path_of};
use f4_render::limb_cut::{Blade, Side, Source};
use f4_scene::limbs::{cut, segments::ShownSegments};
use glam::Vec3;

/// A mesh of a body, of clothes or of armor.
struct Worn {
    path: String,
    /// The file itself, for the game.
    file: Vec<u8>,
    mesh: Nif,
}

/// A shape of such a mesh with segments and a skin.
#[derive(Clone)]
struct Shape<'a> {
    triangles: &'a TriShape,
    fitted: &'a SkinBones,
    shown: ShownSegments,
    /// The bones of its parts, if there is a file that says so.
    bones: Option<&'a SegmentBones>,
    /// The names of the bones of its skin.
    names: Vec<Name>,
}

static ARCHIVES: LazyLock<Vec<Archive>> =
    LazyLock::new(|| archives().into_iter().map(|(_, archive)| archive).collect());

/// The bones of the parts of all meshes, by the path of the file in small letters.
static BONES: LazyLock<BTreeMap<String, BTreeMap<Box<str>, SegmentBones>>> = LazyLock::new(|| {
    let bones = Mutex::new(BTreeMap::new());
    each_file(".ssf", |path, file| {
        bones.lock().unwrap().insert(path.to_owned(), SegmentBones::read(&file).map_err(|error| error.to_string())?);
        Ok(())
    });
    bones.into_inner().unwrap()
});

/// Calls `check` with the path in small letters and the contents of each file that belongs to people, creatures or what
/// they wear.
fn each_file(end: &str, check: impl Fn(&str, Vec<u8>) -> Result<(), String> + Sync) {
    const FOLDERS: [&str; 3] = [r"meshes\actors\", r"meshes\armor\", r"meshes\clothes\"];
    let files = ARCHIVES.iter().flat_map(|archive| archive.entries().iter().map(move |entry| (archive, entry)));
    let files = files.map(|(archive, entry)| (archive, entry, path_of(entry).to_ascii_lowercase()));
    let is_wanted = |path: &str| path.ends_with(end) && FOLDERS.iter().any(|folder| path.starts_with(folder));
    let files: Vec<_> = files.filter(|(.., path)| is_wanted(path)).collect();
    each(&files, |(archive, entry, path)| {
        let contents = archive.read(entry).map_err(|error| error.to_string())?;
        check(path, contents).map_err(|error| format!("{path}: {error}"))
    });
}

/// Calls `check` with all meshes that people and creatures wear and that have a shape that can be cut.
fn each_worn(check: impl Fn(&Worn) -> Result<(), String> + Sync) {
    each_file(".nif", |path, file| {
        // Two meshes are of versions that the original does not read either.
        let Ok(mesh) = Nif::read(&file) else { return Ok(()) };
        let worn = Worn { path: path.to_owned(), file, mesh };
        let can_be_cut = |shape: &Shape<'_>| (0..shape.shown.len()).any(|segment| !shape.cuttable(segment).is_empty());
        if worn.shapes().iter().any(can_be_cut) { check(&worn) } else { Ok(()) }
    });
}

impl Worn {
    /// The shapes with segments and a skin, from top to bottom, without those that the game never cuts.
    fn shapes(&self) -> Vec<Shape<'_>> {
        let parts = f4_scene::mesh::parts(&self.mesh).into_iter();
        parts.filter_map(|part| Shape::of(&self.mesh, part.block)).collect()
    }

    /// Numbers that are always the same for this mesh.
    fn random(&self) -> Random {
        Random::new(f4_core::crc::crc32(0, self.path.bytes()))
    }
}

impl<'a> Shape<'a> {
    fn of(mesh: &'a Nif, block: usize) -> Option<Self> {
        /// A flag of shapes that the game never cuts.
        const STAYS_WHOLE: u32 = 1 << 20;
        let Block::BSSubIndexTriShape(shape) = &mesh.blocks[block] else { return None };
        let SegmentedTriShape { shape: triangles, segments } = &**shape;
        if triangles.geometry.placed.flags & STAYS_WHOLE != 0 {
            return None;
        }
        let Some(Block::BSSkinInstance(skin)) = mesh.get(triangles.geometry.skin) else { return None };
        let Some(Block::BSSkinBoneData(fitted)) = mesh.get(skin.data) else { return None };
        let path = segments.file.to_ascii_lowercase();
        let path = if path.starts_with(r"meshes\") { path } else { format!(r"meshes\{path}") };
        let name = &*triangles.geometry.placed.object.name;
        let bones = BONES.get(&path).and_then(|file| file.iter().find(|(shape, _)| shape.eq_ignore_ascii_case(name)));
        let bones = bones.map(|(_, bones)| bones);
        let name = |bone| mesh.get(bone).and_then(Block::placed).map(|placed| placed.object.name);
        let names = skin.bones.iter().map(|&bone| name(bone)).collect::<Option<_>>()?;
        Some(Self { triangles, fitted, shown: ShownSegments::new(segments, triangles.triangles.len()), bones, names })
    }

    fn as_cut(&self) -> cut::Shape<'_> {
        cut::Shape { segments: &self.shown, bones: self.bones }
    }

    /// The bones that can be cut in a segment, with their number in the skin.
    fn cuttable(&self, segment: usize) -> Vec<(Name, usize)> {
        let numbered = self
            .names
            .iter()
            .enumerate()
            .map(|(number, name)| (Name::new(name.strip_suffix("_skin").unwrap_or(name)), number));
        let mut found: Vec<(Name, usize)> = Vec::new();
        for (name, number) in numbered {
            let is_new = found.iter().all(|(known, _)| *known != name);
            if is_new && self.as_cut().closest_cut(segment, name, 0.0).is_some() {
                found.push((name, number));
            }
        }
        found
    }

    /// The parts of a segment for the renderer.
    fn parts(&self, segment: usize, bone: Name) -> Vec<(std::ops::Range<usize>, Side)> {
        let side = |side| match side {
            cut::Side::Divided => Side::Divided,
            cut::Side::Sorted => Side::Sorted,
            cut::Side::Body => Side::Body,
            cut::Side::Limb => Side::Limb,
        };
        cut::sides(&self.as_cut(), segment, bone).into_iter().map(|(range, of)| (range, side(of))).collect()
    }

    /// All segments with the bones where they can be cut, and the numbers of these in the skin.
    fn all_cuts(&self) -> Vec<(usize, Name, usize)> {
        let of_segment = |segment| {
            let bones = self.cuttable(segment).into_iter();
            bones.map(move |(bone, number)| (segment, bone, number))
        };
        (0..self.shown.len()).flat_map(of_segment).collect()
    }

    /// A cut this far along the bone with this number, as the shape was fitted to it.
    fn blade(&self, number: usize, offset: f32) -> Blade {
        let bone = self.fitted.bones[number].transform.inverse();
        Blade {
            place: bone.point(Vec3::X * offset.max(0.0)),
            to_body: bone.rotation * Vec3::NEG_X,
            bone: bone.rotation,
        }
    }

    fn source(&self) -> Source<'a> {
        let TriShape { geometry, vertices, triangles, .. } = self.triangles;
        Source { layout: geometry.layout, corners: vertices, triangles }
    }
}
