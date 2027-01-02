//! Heads of people, put together from their parts.

mod bones;
mod corners;
pub mod extra;
mod finished;
mod hats;
mod looks;
mod morphs;
mod parts;
mod regions;
pub mod tints;

use std::{collections::HashMap, rc::Rc};

use f4_core::name::Name;
use f4_formats::{
    Result,
    face::FaceShape,
    nif::{Block, Nif, shape::TriShape},
};
use f4_forms::{
    Form, Forms,
    head::HeadPart,
    person::Person,
    race::{Race, RaceNumbers},
};

use self::bones::Places;
pub use self::{
    bones::bones_in_skeleton,
    finished::{FinishedHead, HeadSettings, Source, face_owner, finished},
    hats::hide_covered,
    looks::{PieceLook, SkinLook},
    morphs::apply_change,
    parts::parts,
    regions::{BoneChange, Region, RegionBone, read_regions},
};

/// A part of a head, as somebody has it.
#[derive(Clone, Debug)]
pub struct Piece<'a> {
    /// The part.
    pub part: &'a Form<HeadPart>,
    /// The mesh with the shape that it has for this person.
    pub mesh: Nif,
    /// What it looks like.
    pub look: PieceLook<'a>,
}

/// Gives the content of a file by its path in the `Data` folder, or nothing if there is none.
pub type ReadFile<'a> = dyn Fn(&str) -> Option<Vec<u8>> + 'a;

/// Makes heads from records, and keeps the files that many people share.
pub struct HeadMaker<'a> {
    forms: &'a Forms,
    read_file: Box<ReadFile<'a>>,
    meshes: HashMap<String, Option<Rc<Nif>>>,
    shapes: HashMap<String, Option<Rc<FaceShape>>>,
    regions: HashMap<Name, Rc<[Region]>>,
}

impl<'a> HeadMaker<'a> {
    /// Begins without any files.
    pub fn new(forms: &'a Forms, read_file: impl Fn(&str) -> Option<Vec<u8>> + 'a) -> Self {
        Self {
            forms,
            read_file: Box::new(read_file),
            meshes: HashMap::new(),
            shapes: HashMap::new(),
            regions: HashMap::new(),
        }
    }

    /// The pieces of somebody's head. People of races without such heads have none, as have most creatures.
    ///
    /// # Errors
    ///
    /// If a file is broken. Parts whose files are missing are left out.
    pub fn make(&mut self, person: &Person) -> Result<Vec<Piece<'a>>> {
        let Some((race, _)) = parts::race(person, self.forms) else { return Ok(Vec::new()) };
        if race.data.numbers.flags & RaceNumbers::HAS_FACE_SKELETON == 0 {
            return Ok(Vec::new());
        }
        let is_woman = parts::is_woman(person);
        let changes = morphs::changes(person, race, is_woman);
        let places = self.places(person, race, is_woman)?;
        let mut pieces = Vec::new();
        for part in parts(person, self.forms) {
            if let Some(mesh) = self.shaped(&part.data, &changes, places.as_ref())? {
                let look = PieceLook::new(person, &part.data, self.forms);
                pieces.push(Piece { part, mesh: named(mesh, part.name), look });
            }
        }
        Ok(pieces)
    }

    /// The mesh of a part with the shape that somebody's face gives it.
    fn shaped(&mut self, part: &HeadPart, changes: &[(Name, f32)], places: Option<&Places>) -> Result<Option<Nif>> {
        let Some(path) = part.model.model.path.as_deref().filter(|path| !path.is_empty()) else { return Ok(None) };
        let Some(mesh) = self.mesh(path)? else { return Ok(None) };
        let morphs = match part.shapes[2].as_deref() {
            Some(path) if !path.is_empty() => self.shape(path)?,
            _ => None,
        };
        let Some(shape) = first_shape(&mesh) else { return Ok(None) };
        let changed = |shape: &TriShape| {
            let mut positions = corners::positions(shape)?;
            if let Some(file) = &morphs {
                changes.iter().for_each(|&(name, strength)| apply_change(&mut positions, file, name, strength));
            }
            Some(corners::rounded(&positions))
        };
        let Some(mut positions) = changed(shape) else { return Ok(None) };
        if let Some(places) = places
            && let Some(detailed_mesh) = self.mesh(&with_face_bones(path))?
            && let Some(detailed) = first_shape(&detailed_mesh)
            && let Some(own) = changed(detailed)
            && let Some(baked) = bones::bake((&mesh, shape), (&detailed_mesh, detailed), places, &own)
        {
            positions = baked;
        }
        let mut mesh = Nif::clone(&mesh);
        if let Some(shape) = mesh.blocks.iter_mut().find_map(shape_mut) {
            corners::set_positions(shape, &positions);
        }
        Ok(Some(mesh))
    }

    /// Where the bones of somebody's face are, if the race has a skeleton with such bones.
    fn places(&mut self, person: &Person, race: &Form<Race>, is_woman: bool) -> Result<Option<Places>> {
        let Some(path) = &race.data.face_skeletons[usize::from(is_woman)] else { return Ok(None) };
        let Some(skeleton) = self.mesh(path)? else { return Ok(None) };
        let regions = race.name.map_or_else(|| Ok(Rc::default()), |race| self.regions(race))?;
        Ok(Some(bones::places(&skeleton, person, &regions)))
    }

    /// The regions of the faces of a race, first those of men. People can have changes of both.
    fn regions(&mut self, race: Name) -> Result<Rc<[Region]>> {
        if let Some(known) = self.regions.get(&race) {
            return Ok(known.clone());
        }
        let mut regions = Vec::new();
        for sex in ["Male", "Female"] {
            let path = format!(r"Meshes\Actors\Character\CharacterAssets\{race}FacialBoneRegions{sex}.txt");
            if let Some(data) = (self.read_file)(&path) {
                regions.extend(read_regions(&data)?);
            }
        }
        let regions: Rc<[Region]> = regions.into();
        self.regions.insert(race, regions.clone());
        Ok(regions)
    }

    fn mesh(&mut self, path: &str) -> Result<Option<Rc<Nif>>> {
        read_once(&mut self.meshes, &self.read_file, path, Nif::read)
    }

    fn shape(&mut self, path: &str) -> Result<Option<Rc<FaceShape>>> {
        read_once(&mut self.shapes, &self.read_file, path, FaceShape::read)
    }
}

/// Reads a file from the folder `Meshes`, or gives what was read before.
fn read_once<T>(
    known: &mut HashMap<String, Option<Rc<T>>>,
    read_file: &ReadFile<'_>,
    path: &str,
    read: impl Fn(&[u8]) -> Result<T>,
) -> Result<Option<Rc<T>>> {
    const FOLDER: &str = r"meshes\";
    let mut path = path.to_ascii_lowercase();
    if !path.starts_with(FOLDER) {
        path.insert_str(0, FOLDER);
    }
    if let Some(known) = known.get(&path) {
        return Ok(known.clone());
    }
    let file = read_file(&path).map(|data| read(&data)).transpose()?.map(Rc::new);
    known.insert(path, file.clone());
    Ok(file)
}

/// The file with the same mesh, but with bones for the face.
fn with_face_bones(path: &str) -> String {
    format!("{}_faceBones.nif", path.rsplit_once('.').map_or(path, |(name, _)| name))
}

/// The shape of a mesh for a head, which is the first one below its root.
fn first_shape(mesh: &Nif) -> Option<&TriShape> {
    mesh.blocks.iter().find_map(Block::shape)
}

fn shape_mut(block: &mut Block) -> Option<&mut TriShape> {
    match block {
        Block::BSTriShape(shape) => Some(shape),
        Block::BSSubIndexTriShape(segmented) => Some(&mut segmented.shape),
        _ => None,
    }
}

/// Gives the shape of a mesh the name of its part, as in the game's finished heads.
fn named(mut mesh: Nif, name: Option<Name>) -> Nif {
    if let (Some(name), Some(shape)) = (name, mesh.blocks.iter_mut().find_map(shape_mut)) {
        shape.geometry.placed.object.name = name;
    }
    mesh
}
