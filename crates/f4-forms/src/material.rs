//! Textures and materials that plugins define.

use f4_core::{name::Name, wildcard};
use f4_formats::plugin::Tag;

use crate::{FormType, model::Model, record::Field};

/// Textures that go together, such as those of a decal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureSet {
    /// The files, in the folder `Textures`.
    pub textures: Textures,
    /// A material to use in place of the textures.
    pub material: Option<String>,
    /// How to put them on surfaces as a decal.
    pub decal: Option<Decal>,
    /// Whether nothing shines.
    pub is_dull: bool,
    /// Whether it is for a face.
    pub is_face: bool,
    /// Whether directions in the texture for them are those of the model, and not of the surface.
    pub has_model_normals: bool,
}

/// The textures of a surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Textures {
    /// The color.
    pub color: Option<String>,
    /// The direction of the surface.
    pub normal: Option<String>,
    /// How it glows.
    pub glow: Option<String>,
    /// How high it is.
    pub height: Option<String>,
    /// What it mirrors.
    pub environment: Option<String>,
    /// Wrinkles of faces.
    pub wrinkles: Option<String>,
    /// The inner one of two layers.
    pub inner: Option<String>,
    /// How smooth it is, and how much it shines.
    pub shine: Option<String>,
}

impl FormType for TextureSet {
    const TAG: Tag = Tag(*b"TXST");

    fn read(&mut self, field: &mut Field<'_>) {
        const DULL: u16 = 1;
        const FACE: u16 = 2;
        const MODEL_NORMALS: u16 = 4;

        let textures = &mut self.textures;
        let texture = match &field.tag.0 {
            b"TX00" => &mut textures.color,
            b"TX01" => &mut textures.normal,
            b"TX02" => &mut textures.wrinkles,
            b"TX03" => &mut textures.glow,
            b"TX04" => &mut textures.height,
            b"TX05" => &mut textures.environment,
            b"TX06" => &mut textures.inner,
            b"TX07" => &mut textures.shine,
            b"DNAM" => {
                let flags: u16 = field.number().unwrap_or(0);
                self.is_dull = flags & DULL != 0;
                self.is_face = flags & FACE != 0;
                self.has_model_normals = flags & MODEL_NORMALS != 0;
                return;
            }
            b"MNAM" => &mut self.material,
            b"DODT" => return self.decal.get_or_insert_default().read(field),
            _ => return,
        };
        *texture = Some(field.text());
    }
}

/// How something looks that is put on surfaces, such as the hole of a bullet.
#[derive(Clone, Debug, PartialEq)]
pub struct Decal {
    /// The least and the greatest width.
    pub width: [f32; 2],
    /// The least and the greatest height.
    pub height: [f32; 2],
    /// How far it goes into the surface.
    pub depth: f32,
    /// How much it shines.
    pub shininess: f32,
    /// How deep it looks.
    pub parallax_scale: f32,
    /// How many steps are taken to find out how deep it looks.
    pub parallax_passes: u8,
    /// See the constants.
    pub flags: u8,
    /// Red, green and blue. Nothing is known to use the fourth byte.
    pub color: [u8; 4],
}

impl Decal {
    /// The flag of one that throws shadows on itself where it is deep.
    pub const PARALLAX_SHADOWS: u8 = 1;
    /// The flag of one that lets what is behind it shine through.
    pub const BLENDS: u8 = 1 << 1;
    /// The flag of one that has holes.
    pub const HAS_HOLES: u8 = 1 << 2;
    /// The flag of one that is not split into smaller parts.
    pub const IS_WHOLE: u8 = 1 << 3;
    /// The flag of one that makes the color of the surface darker.
    pub const MULTIPLIES: u8 = 1 << 4;

    /// Reads the field for it.
    pub fn read(&mut self, field: &mut Field<'_>) {
        self.width.iter_mut().chain(&mut self.height).for_each(|value| field.set(value));
        [&mut self.depth, &mut self.shininess, &mut self.parallax_scale].into_iter().for_each(|value| field.set(value));
        field.set(&mut self.parallax_passes);
        field.set(&mut self.flags);
        // Two bytes between them have no use.
        field.number::<u16>();
        field.set(&mut self.color);
    }
}

impl Default for Decal {
    fn default() -> Self {
        Self {
            width: [8.0, 32.0],
            height: [8.0, 32.0],
            depth: 32.0,
            shininess: 4.0,
            parallax_scale: 1.0,
            parallax_passes: 72,
            flags: 0,
            color: [255; 4],
        }
    }
}

/// Materials that take the places of others on a model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialSwap {
    /// The changes, no two of which are for the same material.
    pub swaps: Vec<Swap>,
    /// The material that the next fields are about.
    current: Option<Name>,
}

/// One material that takes the place of another.
#[derive(Clone, Debug, PartialEq)]
pub struct Swap {
    /// The material that is replaced, or a [pattern](wildcard::matches) for materials.
    pub from: Name,
    /// What takes its place. A `*` stands for what it stood for in `from`.
    pub to: Option<Name>,
    /// The place in the texture with the colors of a palette. Without it, that of the material counts.
    pub color: Option<f32>,
}

impl MaterialSwap {
    /// What takes the place of a material, or nothing if it stays.
    ///
    /// If more than one pattern is for it, the original took any of them, as it went by where their names were in
    /// memory. This takes the first.
    pub fn material(&self, material: &str) -> Option<String> {
        if let Some(swap) = self.swap(material) {
            return Some(text(&swap.to).to_owned());
        }
        self.swaps
            .iter()
            .filter(|swap| !swap.from.is_empty())
            .find_map(|swap| replace(material, &swap.from, text(&swap.to)))
    }

    /// The place in the texture with the colors of a palette. Patterns do not count for it.
    pub fn color(&self, material: &str) -> Option<f32> {
        self.swap(material)?.color
    }

    fn swap(&self, material: &str) -> Option<&Swap> {
        self.swaps.iter().find(|swap| swap.from.eq_ignore_ascii_case(material))
    }

    /// The change for the material that the last field named.
    fn current(&mut self) -> &mut Swap {
        let from = self.current.unwrap_or_else(|| Name::new(""));
        let place = self.swaps.iter().position(|swap| swap.from == from).unwrap_or_else(|| {
            self.swaps.push(Swap { from, to: None, color: None });
            self.swaps.len() - 1
        });
        &mut self.swaps[place]
    }
}

/// The original has an empty text for no name.
fn text(name: &Option<Name>) -> &str {
    name.as_deref().unwrap_or_default()
}

/// What takes the place of `material` if it is like the pattern `from`.
fn replace(material: &str, from: &str, to: &str) -> Option<String> {
    if !wildcard::matches(material, from) {
        return None;
    }
    if !to.contains('*') {
        return Some(to.to_owned());
    }
    let from_parts = parts(from, from.starts_with('*'));
    // As in the original, it is `from` that decides whether `to` counts as beginning with a `*`.
    let to_parts = parts(to, from.starts_with('*'));
    let mut result = String::new();
    let mut rest = material;
    for (place, part) in from_parts.iter().enumerate() {
        if let Some(part) = part {
            rest = strip_prefix(rest, part)?;
            result += to_parts.get(place).copied().flatten().unwrap_or_default();
        } else {
            // Texts are always followed by a `*`, and the other way round.
            let end = match from_parts.get(place + 1).copied().flatten() {
                Some(next) => find(rest, next)?,
                None => rest.len(),
            };
            result += &rest[..end];
            rest = &rest[end..];
        }
    }
    if to_parts.len() == from_parts.len() + 1 {
        result += to_parts.last().copied().flatten().unwrap_or_default();
    }
    Some(result)
}

/// The texts between `*`, with nothing for each `*`. Some in a row count as one.
fn parts(pattern: &str, begins_with_any: bool) -> Vec<Option<&str>> {
    let mut parts: Vec<_> = begins_with_any.then_some(None).into_iter().collect();
    for part in pattern.split('*').filter(|part| !part.is_empty()) {
        parts.extend([Some(part), None]);
    }
    if !pattern.ends_with('*') {
        parts.pop();
    }
    parts
}

fn strip_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len()).filter(|start| start.eq_ignore_ascii_case(prefix)).map(|start| &text[start.len()..])
}

fn find(text: &str, part: &str) -> Option<usize> {
    text.char_indices().map(|(place, _)| place).find(|&place| strip_prefix(&text[place..], part).is_some())
}

impl FormType for MaterialSwap {
    const TAG: Tag = Tag(*b"MSWP");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"BNAM" => {
                self.current = Some(Name::new(&field.text()));
                let swap = self.current();
                (swap.to, swap.color) = (None, None);
            }
            b"SNAM" => {
                let to = Name::new(&field.text());
                self.current().to = Some(to);
            }
            b"CNAM" => {
                let color = field.number().filter(|&color| color != f32::MAX);
                self.current().color = color;
            }
            // A folder for the editor.
            b"FNAM" => field.skip(),
            _ => {}
        }
    }
}

/// What covers those parts of objects that look in one direction, such as snow.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverMaterial {
    /// A model that shows it.
    pub model: Model,
    /// How fast it ends where parts look elsewhere.
    pub falloff_scale: f32,
    /// Where it ends.
    pub falloff_bias: f32,
    /// How large the pattern of its border is.
    pub noise_scale: f32,
    /// How large its picture is.
    pub material_scale: f32,
    /// The direction from which it came.
    pub direction: [f32; 3],
    /// How much of the bumps below it can be seen.
    pub normal_dampener: f32,
    /// Its color, if it is drawn together with the object.
    pub color: [f32; 3],
    /// Whether it is drawn together with the object, if this is not 0.
    pub single_pass: u32,
    /// Files with more of what it looks like, in the format of models.
    pub properties: Vec<Vec<u8>>,
}

impl Default for CoverMaterial {
    fn default() -> Self {
        Self {
            model: Model::default(),
            falloff_scale: 0.4,
            falloff_bias: 0.4,
            noise_scale: 512.0,
            material_scale: 512.0,
            direction: [0.0, 0.0, -1.0],
            normal_dampener: 1.0,
            color: [0.0; 3],
            single_pass: 0,
            properties: Vec::new(),
        }
    }
}

impl FormType for CoverMaterial {
    const TAG: Tag = Tag(*b"MATO");

    fn again(&self) -> Self {
        Self { model: Model::default(), properties: Vec::new(), ..self.clone() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => {
                let first =
                    [&mut self.falloff_scale, &mut self.falloff_bias, &mut self.noise_scale, &mut self.material_scale];
                for value in first {
                    field.set(value);
                }
                field.set_all(&mut self.direction);
                field.set(&mut self.normal_dampener);
                field.set_all(&mut self.color);
                field.set(&mut self.single_pass);
            }
            b"DNAM" => self.properties.extend(Some(field.rest().to_vec()).filter(|file| !file.is_empty())),
            _ => self.model.read(field),
        }
    }
}
