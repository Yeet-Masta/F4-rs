//! What was read from files and put on the graphics card, each once.

use std::{
    collections::BTreeMap,
    io::{self, Write},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::{Result, anyhow};
use f4_core::maths::Transform;
use f4_formats::{
    material::{Effect, Surface},
    nif::{
        Block, Link, Nif,
        shape::{TriShape, VertexLayout, VertexPart},
    },
    texture::Texture,
    visibility::Bounds,
};
use f4_game::things::standing;
use f4_platform::files::{Files, in_folder};
use f4_render::{
    Features, effect_pass, geometry_pass,
    mesh::Mesh,
    shader,
    texture::{color_table, upload},
    water_pass::WaterFlags,
};
use f4_scene::{mesh, moving::at_rest, visibility};
use wgpu::{Device, Queue, TextureView};

use super::{card::Card, clouds, shelf::Shelf};

/// Files and what became of them.
///
/// Clones share all of it, and several threads can use it at once. Each can stand for a visit to a cell, so that what
/// nobody needs any more can be [forgotten](Self::forget_before).
#[derive(Clone)]
pub struct Library<'a> {
    pub files: &'a Files,
    device: Device,
    queue: Queue,
    shelves: Arc<Shelves>,
    visit: u64,
}

/// What was made of files.
#[derive(Default)]
struct Shelves {
    /// What could not be made is `None`, and is not tried again. So it is for the next three.
    /// By their paths, and whether they are open if they stand in the world.
    models: Shelf<(String, Option<bool>), Option<Model>>,
    surfaces: Shelf<String, Option<Arc<Surface>>>,
    effects: Shelf<String, Option<Arc<Effect>>>,
    /// Each with whether it has colors.
    textures: Shelf<(String, bool), Option<TextureView>>,
    substitutes: Shelf<Substitute, TextureView>,
    color_tables: Shelf<String, TextureView>,
    problems: Mutex<BTreeMap<String, usize>>,
}

/// What a texture that is not there was for, and for effects whether it has a name.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Substitute {
    Surface(geometry_pass::Slot),
    Effect(effect_pass::Slot, bool),
}

/// A mesh file on the graphics card.
#[derive(Clone)]
pub struct Model {
    /// The file itself.
    pub file: Arc<Nif>,
    /// What it shows, without its water.
    pub parts: Arc<[Part]>,
    /// The water in it.
    pub waters: Arc<[WaterPart]>,
    /// The particle systems in it.
    pub systems: Arc<[Link]>,
}

/// Water in a mesh file, which a record says more about.
pub struct WaterPart {
    pub mesh: Arc<Mesh>,
    /// The box around it, if it has corners.
    pub bounds: Option<Bounds>,
    pub place: mesh::Place,
    pub flags: WaterFlags,
}

/// Triangles of a mesh file.
pub struct Part {
    /// Which block of the file it is.
    pub block: usize,
    pub mesh: Arc<Mesh>,
    /// The box around it, if it has corners and no bones move them.
    pub bounds: Option<Bounds>,
    pub place: mesh::Place,
    pub bones: Vec<Transform>,
    pub look: PartLook,
}

/// What a mesh says about the look of its triangles.
#[derive(Clone)]
pub struct PartLook {
    /// Whether it is an effect and not a surface.
    pub is_effect: bool,
    pub features: Features,
    /// In the folder `Materials`, which is not in the name.
    pub material: String,
    pub has_bones: bool,
    pub has_face_data: bool,
    pub layout: VertexLayout,
}

impl<'a> Library<'a> {
    /// The visit of what is there for as long as the program runs.
    const FOR_GOOD: u64 = u64::MAX;

    /// Nothing yet. What is asked for stays for good.
    pub fn new(files: &'a Files, card: &Card) -> Self {
        let (device, queue) = (card.device.clone(), card.queue.clone());
        Self { files, device, queue, shelves: Arc::default(), visit: Self::FOR_GOOD }
    }

    /// The same library for a visit to a cell.
    pub fn for_visit(&self, visit: u64) -> Self {
        Self { visit, ..self.clone() }
    }

    /// Forgets what only earlier visits needed. Whatever is still drawn stays on the graphics card until it is not.
    pub fn forget_before(&self, visit: u64) {
        let Shelves { models, surfaces, effects, textures, substitutes: _, color_tables: _, problems: _ } =
            &*self.shelves;
        models.forget_before(visit);
        surfaces.forget_before(visit);
        effects.forget_before(visit);
        textures.forget_before(visit);
    }

    /// Writes what could not be drawn as it should be, and how often.
    pub fn report(&self, out: &mut impl Write) -> io::Result<()> {
        self.problems().iter().try_for_each(|(problem, count)| writeln!(out, "  {count} x {problem}"))
    }

    fn problems(&self) -> MutexGuard<'_, BTreeMap<String, usize>> {
        self.shelves.problems.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    /// Remembers what could not be drawn.
    pub fn note(&self, problem: String) {
        *self.problems().entry(problem).or_default() += 1;
    }

    /// Takes what could be made ready and notes what could not.
    pub fn drawn<T>(&self, result: shader::Result<T>) -> Option<T> {
        result.map_err(|error| self.note(error.to_string())).ok()
    }

    /// Takes what could be read and notes what could not.
    pub fn noted<T>(&self, path: &str, result: Result<T>) -> Option<T> {
        result.map_err(|error| self.note(format!("{path}: {error}"))).ok()
    }

    /// The mesh file of something on a body or of the body, if it can be read.
    pub fn model(&self, path: &str) -> Option<Model> {
        self.model_of(path, None)
    }

    /// The mesh file of something that stands in the world and is closed or open, if it can be read.
    pub fn standing(&self, path: &str, is_open: bool) -> Option<Model> {
        self.model_of(path, Some(is_open))
    }

    fn model_of(&self, path: &str, is_open: Option<bool>) -> Option<Model> {
        let path = in_folder(path, r"Meshes\").to_ascii_lowercase();
        self.shelves.models.get((path.clone(), is_open), self.visit, || {
            let file = self.files.read(&path).and_then(|data| Nif::read(&data));
            let file = self.noted(&path, file.map_err(Into::into))?;
            let file = match is_open {
                Some(is_open) => standing(file, is_open),
                None => at_rest(file),
            };
            let (mut parts, mut waters) = (Vec::new(), Vec::new());
            for part in mesh::parts(&file) {
                if let Some(Block::BSWaterShaderProperty(look)) = file.get(part.shape.geometry.shader) {
                    let (mesh, flags) = (self.mesh(part.shape), WaterFlags::from_bits_retain(look.water_flags));
                    waters.push(WaterPart { mesh, bounds: visibility::bounds(part.shape), place: part.place, flags });
                } else {
                    parts.extend(self.part(&file, part));
                }
            }
            let systems = clouds::systems(&file).into();
            Some(Model { file: Arc::new(file), parts: parts.into(), waters: waters.into(), systems })
        })
    }

    fn mesh(&self, shape: &TriShape) -> Arc<Mesh> {
        Arc::new(Mesh::new(&self.device, shape))
    }

    /// Makes a part of a mesh file ready, if it has a look that is drawn.
    pub fn part(&self, file: &Nif, mesh::Part { block, shape, place, bones }: mesh::Part<'_>) -> Option<Part> {
        let look = part_look(file, shape).map_err(|error| self.note(error.to_string())).ok()?;
        let bounds = visibility::bounds(shape).filter(|_| bones.is_empty());
        let mesh = Mesh::new(&self.device, shape);
        let mesh = Arc::new(match mesh::fitted_bones(file, shape) {
            Some(fitted) => mesh.with_bones(fitted),
            None => mesh,
        });
        Some(Part { block, mesh, bounds, place, bones, look })
    }

    /// How a surface looks, if its file can be read.
    pub fn surface(&self, name: &str) -> Option<Arc<Surface>> {
        let path = in_folder(name, MATERIALS).to_ascii_lowercase();
        self.shelves.surfaces.get(path.clone(), self.visit, || {
            let surface = self.files.read(&path).and_then(|data| Surface::read(&data));
            self.noted(&path, surface.map_err(Into::into)).map(Arc::new)
        })
    }

    /// How an effect looks, if its file can be read.
    pub fn effect(&self, name: &str) -> Option<Arc<Effect>> {
        let path = in_folder(name, MATERIALS).to_ascii_lowercase();
        self.shelves.effects.get(path.clone(), self.visit, || {
            let effect = self.files.read(&path).and_then(|data| Effect::read(&data));
            self.noted(&path, effect.map_err(Into::into)).map(Arc::new)
        })
    }

    /// A texture of a surface.
    pub fn surface_texture(&self, slot: geometry_pass::Slot, name: &str) -> TextureView {
        self.texture(name, slot.has_colors(), Substitute::Surface(slot))
    }

    /// A texture of an effect.
    pub fn effect_texture(&self, slot: effect_pass::Slot, name: &str) -> TextureView {
        self.texture(name, slot.has_colors(), Substitute::Effect(slot, !name.is_empty()))
    }

    /// The picture in front of a lamp, if there is one.
    pub fn mask(&self, name: &str) -> Option<TextureView> {
        if name.is_empty() { None } else { self.texture_file(name, false) }
    }

    /// What a mesh file for the sky shows: triangles with their places and the files of their textures.
    pub fn sky(&self, path: &str) -> Vec<(Arc<Mesh>, Transform, String)> {
        let path = in_folder(path, r"Meshes\");
        let file = self.files.read(&path).and_then(|data| Nif::read(&data));
        let Some(file) = self.noted(&path, file.map_err(Into::into)) else { return Vec::new() };
        let parts = mesh::parts(&file).into_iter().filter_map(|mesh::Part { shape, place, .. }| {
            let Some(Block::BSSkyShaderProperty(look)) = file.get(shape.geometry.shader) else { return None };
            Some((Arc::new(Mesh::new(&self.device, shape)), place.in_mesh(), look.texture.0.to_string()))
        });
        parts.collect()
    }

    /// The texture of something in the sky, if it can be read.
    pub fn sky_texture(&self, name: &str) -> Option<TextureView> {
        if name.is_empty() { None } else { self.texture_file(name, true) }
    }

    /// A texture that is in no file.
    pub fn uploaded(&self, texture: &Texture, has_colors: bool) -> TextureView {
        upload(&self.device, &self.queue, texture, has_colors)
    }

    /// A table that has another color for each color, or one that changes nothing.
    pub fn color_table(&self, name: Option<&str>) -> TextureView {
        let name = name.unwrap_or_default();
        self.shelves.color_tables.get(name.to_owned(), self.visit, || {
            let file = (!name.is_empty()).then(|| in_folder(name, r"Textures\")).and_then(|path| {
                let texture = self.files.read_texture(&path);
                self.noted(&path, texture.map_err(Into::into))
            });
            color_table(&self.device, &self.queue, file.as_ref())
        })
    }

    fn texture(&self, name: &str, has_colors: bool, substitute: Substitute) -> TextureView {
        let found = if name.is_empty() { None } else { self.texture_file(name, has_colors) };
        found.unwrap_or_else(|| {
            self.shelves.substitutes.get(substitute, self.visit, || {
                let texture = match substitute {
                    Substitute::Surface(slot) => slot.substitute(),
                    Substitute::Effect(slot, is_named) => slot.substitute(is_named),
                };
                upload(&self.device, &self.queue, &texture, has_colors)
            })
        })
    }

    /// The texture in a file, if it can be read.
    fn texture_file(&self, name: &str, has_colors: bool) -> Option<TextureView> {
        let key = (in_folder(name, r"Textures\").to_ascii_lowercase(), has_colors);
        self.shelves.textures.get(key.clone(), self.visit, || {
            let texture = self.files.read_texture(&key.0);
            let texture = self.noted(&key.0, texture.map_err(Into::into))?;
            Some(upload(&self.device, &self.queue, &texture, has_colors))
        })
    }
}

/// The folder of material files.
pub const MATERIALS: &str = r"Materials\";

/// What a mesh says about the look of a shape in it.
pub fn part_look(file: &Nif, shape: &TriShape) -> Result<PartLook> {
    let geometry = &shape.geometry;
    let (shader, is_effect) = match file.get(geometry.shader) {
        Some(Block::BSLightingShaderProperty(property)) => (&property.surface.shader, false),
        Some(Block::BSEffectShaderProperty(property)) => (&property.shader, true),
        other => {
            let kind = other.map_or("nothing", Block::kind);
            return Err(anyhow!("part with {kind} as its look, which is not drawn yet"));
        }
    };
    let path = in_folder(&shader.object.name, MATERIALS);
    Ok(PartLook {
        is_effect,
        features: Features::from_bits_retain(shader.flags),
        material: path[MATERIALS.len()..].to_owned(),
        has_bones: geometry.skin.0.is_some(),
        has_face_data: geometry.layout.offset(VertexPart::Eye).is_some(),
        layout: geometry.layout,
    })
}
