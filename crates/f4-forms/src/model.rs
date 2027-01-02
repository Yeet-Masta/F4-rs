//! What forms look like: their model files.

pub mod extra;

use f4_formats::archive::PathHash;

use crate::{Link, material::MaterialSwap, record::Field};

/// The model of a form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// The file, in the folder `Meshes`.
    pub path: Option<String>,
    /// What nothing is known to use yet.
    pub flags: u8,
    /// What must be loaded with it.
    pub files: ModelFiles,
}

/// The files that a model needs, so that they can be loaded before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelFiles {
    /// The textures.
    pub textures: Vec<PathHash>,
    /// How many of the textures have colors for the eye. These are the first ones.
    pub colors: u32,
    /// The [indexes](crate::effect::AddonNode::index) of what is attached to it.
    pub addons: Vec<u32>,
    /// The materials.
    pub materials: Vec<PathHash>,
}

/// A model whose materials can be swapped for others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SwappedModel {
    /// The model.
    pub model: Model,
    /// The other materials.
    pub swap: Option<Link<MaterialSwap>>,
    /// The place in the texture with the colors of a palette. Without it, that of the material counts.
    pub color: Option<f32>,
}

impl Model {
    /// Takes the file of another one. What must be loaded with it stays what it was, as in the original.
    pub(crate) fn copy(&mut self, other: &Self) {
        self.path.clone_from(&other.path);
    }

    /// Takes what a field says if it is about the model.
    pub fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"MODL" => self.path = Some(field.text()),
            b"MODT" => self.files = ModelFiles::read(field),
            b"MODD" => self.flags = field.number().unwrap_or(0),
            _ => {}
        }
    }
}

impl SwappedModel {
    /// Takes the file and the color of another one, but not its materials, as the original does.
    pub(crate) fn copy(&mut self, other: &Self) {
        self.model.copy(&other.model);
        self.color = other.color;
    }
}

impl ModelFiles {
    /// Reads the files up to the end of the field.
    pub fn read(field: &mut Field<'_>) -> Self {
        // How many numbers follow, and then these: old versions have fewer of them.
        let mut counts = [0; 4];
        for place in 0..field.number::<u32>().unwrap_or(0) {
            let Some(count) = field.number::<u32>() else { break };
            if let Some(to) = counts.get_mut(place as usize) {
                *to = count;
            }
        }
        let [textures, addons, colors, materials] = counts;
        let textures = hashes(field, textures);
        Self {
            textures,
            colors,
            addons: (0..addons).map_while(|_| field.number()).collect(),
            materials: hashes(field, materials),
        }
    }
}

fn hashes(field: &mut Field<'_>, count: u32) -> Vec<PathHash> {
    let hashes = (0..count).map_while(|_| field.number::<[u32; 3]>());
    hashes.map(|[file, extension, folder]| PathHash { file, extension, folder }).collect()
}

impl SwappedModel {
    /// Takes what a field says that is about one of several models, whose number is in its tag, such as `MOD2` and `MO2T`.
    pub(crate) fn read_numbered(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            [b'M', b'O', b'D', _] => self.model.path = Some(field.text()),
            [b'M', b'O', _, b'T'] => self.model.files = ModelFiles::read(field),
            [b'M', b'O', _, b'F'] => self.model.flags = field.number().unwrap_or(0),
            [b'M', b'O', _, b'S'] => self.swap = field.link(),
            [b'M', b'O', _, b'C'] => self.read_color(field),
            _ => {}
        }
    }

    fn read_color(&mut self, field: &mut Field<'_>) {
        // The original has the largest number if there is none.
        self.color = Some(field.number().unwrap_or(0.0)).filter(|&color| color != f32::MAX);
    }

    /// Takes what a field says if it is about the model.
    pub fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"MODS" => self.swap = field.link(),
            b"MODC" => self.read_color(field),
            _ => self.model.read(field),
        }
    }
}
