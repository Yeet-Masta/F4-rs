//! What was read from files and put on the graphics card, each once.

use std::{
    collections::{BTreeMap, HashMap},
    io::{self, Write},
    rc::Rc,
};

use anyhow::{Result, anyhow};
use f4_core::maths::Transform;
use f4_formats::{
    material::{Effect, Surface},
    nif::{
        Block, Link, Nif,
        shape::{TriShape, VertexLayout, VertexPart},
    },
};
use f4_platform::files::{Files, in_folder};
use f4_render::{
    Features, effect_pass, geometry_pass,
    mesh::Mesh,
    shader,
    texture::{color_table, upload},
    water_pass::WaterFlags,
};
use f4_scene::{mesh, moving};
use wgpu::{Device, Queue, TextureView};

use super::clouds;

/// Files and what became of them.
pub struct Library<'a> {
    pub files: &'a Files,
    device: Device,
    queue: Queue,
    models: HashMap<String, Option<Model>>,
    surfaces: HashMap<String, Option<Rc<Surface>>>,
    effects: HashMap<String, Option<Rc<Effect>>>,
    textures: HashMap<(String, bool), Option<TextureView>>,
    substitutes: HashMap<Substitute, TextureView>,
    color_tables: HashMap<String, TextureView>,
    problems: BTreeMap<String, usize>,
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
    pub file: Rc<Nif>,
    /// What it shows, without its water.
    pub parts: Rc<[Part]>,
    /// The water in it.
    pub waters: Rc<[WaterPart]>,
    /// The particle systems in it.
    pub systems: Rc<[Link]>,
}

/// Water in a mesh file, which a record says more about.
pub struct WaterPart {
    pub mesh: Rc<Mesh>,
    pub place: mesh::Place,
    pub flags: WaterFlags,
}

/// Triangles of a mesh file.
pub struct Part {
    /// Which block of the file it is.
    pub block: usize,
    pub mesh: Rc<Mesh>,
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
    /// Nothing yet.
    pub fn new(files: &'a Files, device: Device, queue: Queue) -> Self {
        Self {
            files,
            device,
            queue,
            models: HashMap::new(),
            surfaces: HashMap::new(),
            effects: HashMap::new(),
            textures: HashMap::new(),
            substitutes: HashMap::new(),
            color_tables: HashMap::new(),
            problems: BTreeMap::new(),
        }
    }

    /// Writes what could not be drawn as it should be, and how often.
    pub fn report(&self, out: &mut impl Write) -> io::Result<()> {
        self.problems.iter().try_for_each(|(problem, count)| writeln!(out, "  {count} x {problem}"))
    }

    /// Remembers what could not be drawn.
    pub fn note(&mut self, problem: String) {
        *self.problems.entry(problem).or_default() += 1;
    }

    /// Takes what could be made ready and notes what could not.
    pub fn drawn<T>(&mut self, result: shader::Result<T>) -> Option<T> {
        result.map_err(|error| self.note(error.to_string())).ok()
    }

    /// Takes what could be read and notes what could not.
    pub fn noted<T>(&mut self, path: &str, result: Result<T>) -> Option<T> {
        result.map_err(|error| self.note(format!("{path}: {error}"))).ok()
    }

    /// A mesh file, if it can be read.
    pub fn model(&mut self, path: &str) -> Option<Model> {
        let path = in_folder(path, r"Meshes\").to_ascii_lowercase();
        if let Some(known) = self.models.get(&path) {
            return known.clone();
        }
        let file = self.files.read(&path).and_then(|data| Nif::read(&data)).map(moving::at_rest);
        let file = self.noted(&path, file.map_err(Into::into));
        let model = file.map(|file| {
            let (mut parts, mut waters) = (Vec::new(), Vec::new());
            for part in mesh::parts(&file) {
                if let Some(Block::BSWaterShaderProperty(look)) = file.get(part.shape.geometry.shader) {
                    let (mesh, flags) = (self.mesh(part.shape), WaterFlags::from_bits_retain(look.water_flags));
                    waters.push(WaterPart { mesh, place: part.place, flags });
                } else {
                    parts.extend(self.part(&file, part));
                }
            }
            let systems = clouds::systems(&file).into();
            Model { file: Rc::new(file), parts: parts.into(), waters: waters.into(), systems }
        });
        self.models.insert(path, model.clone());
        model
    }

    fn mesh(&self, shape: &TriShape) -> Rc<Mesh> {
        Rc::new(Mesh::new(&self.device, shape))
    }

    /// Makes a part of a mesh file ready, if it has a look that is drawn.
    pub fn part(&mut self, file: &Nif, mesh::Part { block, shape, place, bones }: mesh::Part<'_>) -> Option<Part> {
        let look = part_look(file, shape).map_err(|error| self.note(error.to_string())).ok()?;
        let mesh = Mesh::new(&self.device, shape);
        let mesh = Rc::new(match mesh::fitted_bones(file, shape) {
            Some(fitted) => mesh.with_bones(fitted),
            None => mesh,
        });
        Some(Part { block, mesh, place, bones, look })
    }

    /// How a surface looks, if its file can be read.
    pub fn surface(&mut self, name: &str) -> Option<Rc<Surface>> {
        let path = in_folder(name, MATERIALS).to_ascii_lowercase();
        if let Some(known) = self.surfaces.get(&path) {
            return known.clone();
        }
        let surface = self.files.read(&path).and_then(|data| Surface::read(&data));
        let surface = self.noted(&path, surface.map_err(Into::into)).map(Rc::new);
        self.surfaces.insert(path, surface.clone());
        surface
    }

    /// How an effect looks, if its file can be read.
    pub fn effect(&mut self, name: &str) -> Option<Rc<Effect>> {
        let path = in_folder(name, MATERIALS).to_ascii_lowercase();
        if let Some(known) = self.effects.get(&path) {
            return known.clone();
        }
        let effect = self.files.read(&path).and_then(|data| Effect::read(&data));
        let effect = self.noted(&path, effect.map_err(Into::into)).map(Rc::new);
        self.effects.insert(path, effect.clone());
        effect
    }

    /// A texture of a surface.
    pub fn surface_texture(&mut self, slot: geometry_pass::Slot, name: &str) -> TextureView {
        self.texture(name, slot.has_colors(), Substitute::Surface(slot))
    }

    /// A texture of an effect.
    pub fn effect_texture(&mut self, slot: effect_pass::Slot, name: &str) -> TextureView {
        self.texture(name, slot.has_colors(), Substitute::Effect(slot, !name.is_empty()))
    }

    /// The picture in front of a lamp, if there is one.
    pub fn mask(&mut self, name: &str) -> Option<TextureView> {
        if name.is_empty() { None } else { self.texture_file(name, false) }
    }

    /// What a mesh file for the sky shows: triangles with their places and the files of their textures.
    pub fn sky(&mut self, path: &str) -> Vec<(Rc<Mesh>, Transform, String)> {
        let path = in_folder(path, r"Meshes\");
        let file = self.files.read(&path).and_then(|data| Nif::read(&data));
        let Some(file) = self.noted(&path, file.map_err(Into::into)) else { return Vec::new() };
        let parts = mesh::parts(&file).into_iter().filter_map(|mesh::Part { shape, place, .. }| {
            let Some(Block::BSSkyShaderProperty(look)) = file.get(shape.geometry.shader) else { return None };
            Some((Rc::new(Mesh::new(&self.device, shape)), place.in_mesh(), look.texture.0.to_string()))
        });
        parts.collect()
    }

    /// The texture of something in the sky, if it can be read.
    pub fn sky_texture(&mut self, name: &str) -> Option<TextureView> {
        if name.is_empty() { None } else { self.texture_file(name, true) }
    }

    /// A table that has another color for each color, or one that changes nothing.
    pub fn color_table(&mut self, name: Option<&str>) -> TextureView {
        let name = name.unwrap_or_default();
        if let Some(known) = self.color_tables.get(name) {
            return known.clone();
        }
        let file = (!name.is_empty()).then(|| in_folder(name, r"Textures\")).and_then(|path| {
            let texture = self.files.read_texture(&path);
            self.noted(&path, texture.map_err(Into::into))
        });
        let table = color_table(&self.device, &self.queue, file.as_ref());
        self.color_tables.insert(name.to_owned(), table.clone());
        table
    }

    fn texture(&mut self, name: &str, has_colors: bool, substitute: Substitute) -> TextureView {
        let found = if name.is_empty() { None } else { self.texture_file(name, has_colors) };
        found.unwrap_or_else(|| {
            let known = self.substitutes.entry(substitute);
            let new = || {
                let texture = match substitute {
                    Substitute::Surface(slot) => slot.substitute(),
                    Substitute::Effect(slot, is_named) => slot.substitute(is_named),
                };
                upload(&self.device, &self.queue, &texture, has_colors)
            };
            known.or_insert_with(new).clone()
        })
    }

    /// The texture in a file, if it can be read.
    fn texture_file(&mut self, name: &str, has_colors: bool) -> Option<TextureView> {
        let key = (in_folder(name, r"Textures\").to_ascii_lowercase(), has_colors);
        if let Some(known) = self.textures.get(&key) {
            return known.clone();
        }
        let texture = self.files.read_texture(&key.0);
        let texture = self.noted(&key.0, texture.map_err(Into::into));
        let texture = texture.map(|texture| upload(&self.device, &self.queue, &texture, has_colors));
        self.textures.insert(key, texture.clone());
        texture
    }
}

/// The folder of material files.
pub const MATERIALS: &str = r"Materials\";

fn part_look(file: &Nif, shape: &TriShape) -> Result<PartLook> {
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
