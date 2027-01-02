//! Models and particles that are only there to be seen.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    keyword::Keywords,
    light::Light,
    material::TextureSet,
    model::{ModelFiles, SwappedModel},
    record::Field,
};

/// A model for magic and other effects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArtObject {
    /// The model.
    pub model: SwappedModel,
    /// Its labels.
    pub keywords: Keywords,
    /// What it is for, if that is known.
    pub kind: Option<ArtKind>,
}

/// What a model for effects is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtKind {
    /// Shown while somebody casts a spell.
    Casting,
    /// Shown on what a spell hits.
    Hit,
    /// Shown on what has magic.
    Enchantment,
}

impl FormType for ArtObject {
    const TAG: Tag = Tag(*b"ARTO");

    fn again(&self) -> Self {
        Self { kind: self.kind, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DNAM" => {
                if let Some(kind) = field.number::<u32>() {
                    self.kind = match kind {
                        0 => Some(ArtKind::Casting),
                        1 => Some(ArtKind::Hit),
                        2 => Some(ArtKind::Enchantment),
                        _ => None,
                    };
                }
            }
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            _ => self.model.read(field),
        }
    }
}

/// Something that models can have attached to them by its index.
#[derive(Clone, Debug, PartialEq)]
pub struct AddonNode {
    /// The model.
    pub model: SwappedModel,
    /// What models call it by.
    pub index: u32,
    /// The sound that it makes.
    pub sound: Option<Link<Any>>,
    /// The light that it gives.
    pub light: Option<Link<Any>>,
    /// How many particles all of them have together at most.
    pub particle_limit: u16,
    /// What nothing is known to use yet.
    pub flags: u8,
}

impl Default for AddonNode {
    fn default() -> Self {
        Self { model: SwappedModel::default(), index: u32::MAX, sound: None, light: None, particle_limit: 0, flags: 0 }
    }
}

impl FormType for AddonNode {
    const TAG: Tag = Tag(*b"ADDN");

    fn again(&self) -> Self {
        Self { index: self.index, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => field.set(&mut self.index),
            b"SNAM" => self.sound = field.link(),
            b"LNAM" => self.light = field.link(),
            b"DNAM" => {
                field.set(&mut self.particle_limit);
                field.set(&mut self.flags);
                // The last byte has no use.
                field.skip();
            }
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.sound);
        forms.only(&mut self.light, &[Light::TAG]);
    }
}

/// What can be shown on an object, such as sparks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReferenceEffect {
    /// The model.
    pub art: Option<Link<ArtObject>>,
    /// How the surface of the object looks.
    pub shader: Option<Link<Any>>,
    /// Whether the model turns to the target.
    pub faces_target: bool,
    /// Whether the model is in front of the camera.
    pub is_on_camera: bool,
    /// Whether the model turns with the object.
    pub turns_with_object: bool,
}

impl FormType for ReferenceEffect {
    const TAG: Tag = Tag(*b"RFCT");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DATA" {
            self.art = field.link();
            self.shader = field.link();
            let flags: u32 = field.number().unwrap_or(0);
            self.faces_target = flags & 1 != 0;
            self.is_on_camera = flags & 2 != 0;
            self.turns_with_object = flags & 4 != 0;
        }
    }
}

/// What falls from the sky.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Precipitation {
    /// How fast it falls.
    pub fall_speed: f32,
    /// How fast it turns.
    pub turn_speed: f32,
    /// The width and height of a drop or flake.
    pub size: [f32; 2],
    /// The least and the greatest distance of its middle.
    pub middle: [f32; 2],
    /// How differently they are turned at the start.
    pub start_turn: f32,
    /// How many pictures the texture has side by side, and one below the other.
    pub pictures: [u32; 2],
    /// Whether it is snow, and not rain.
    pub is_snow: bool,
    /// The size of the box around the camera that is filled with it.
    pub box_size: u32,
    /// How much of it there is.
    pub density: f32,
    /// Its material.
    pub material: Option<String>,
}

impl FormType for Precipitation {
    const TAG: Tag = Tag(*b"SPGD");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => {
                let [width, height] = &mut self.size;
                let [near, far] = &mut self.middle;
                set(field, &mut self.fall_speed);
                set(field, &mut self.turn_speed);
                set(field, width);
                set(field, height);
                set(field, near);
                set(field, far);
                set(field, &mut self.start_turn);
                self.pictures.iter_mut().for_each(|count| set(field, count));
                let mut kind = u32::from(self.is_snow);
                set(field, &mut kind);
                self.is_snow = kind == 1;
                set(field, &mut self.box_size);
                set(field, &mut self.density);
            }
            // A texture from before there were materials.
            b"ICON" => field.skip(),
            b"MNAM" if field.left() > 0 => {
                let path = field.text();
                self.material = Some(path.strip_prefix('\\').map(str::to_owned).unwrap_or(path));
            }
            b"MNAM" => field.skip(),
            _ => {}
        }
    }

    fn finish(&mut self, _: u32) {
        self.pictures = self.pictures.map(|count| count.max(1));
        if self.box_size == 0 {
            self.box_size = 4096;
        }
        // Not `max`, because NaN stays.
        if self.density < 1.0 {
            self.density = 1.0;
        }
    }
}

/// Reads a number that takes eight bytes, of which only the first four mean something.
fn set<T: f4_formats::reader::Number>(field: &mut Field<'_>, value: &mut T) {
    if field.left() >= 8 {
        field.set(value);
        field.number::<u32>();
    }
}

/// Pieces that fly around when something breaks, from the most likely one to the least likely.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Debris {
    /// The pieces.
    pub pieces: Vec<Piece>,
    /// The piece that the next field is about.
    current: Option<usize>,
}

/// One kind of piece.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    /// The file with the model, in the folder `Meshes`.
    pub model: String,
    /// What must be loaded with the model.
    pub files: ModelFiles,
    /// How likely it is, of 100.
    pub percentage: i8,
    /// Whether the model has its own shape for collisions.
    pub has_collision: bool,
}

impl FormType for Debris {
    const TAG: Tag = Tag(*b"DEBR");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => {
                let percentage = field.number().unwrap_or(0);
                let data = field.rest();
                let end = data.iter().position(|&byte| byte == 0).unwrap_or(data.len());
                let model = f4_formats::reader::text(&data[..end]).into_owned();
                let has_collision = data.get(end + 1).is_some_and(|flags| flags & 1 != 0);
                self.current = (percentage != 0 && !model.is_empty()).then(|| {
                    // Pieces that are as likely as each other are in the order of their names.
                    let place = self
                        .pieces
                        .iter()
                        .position(|other| (other.percentage, model.as_str()) <= (percentage, other.model.as_str()));
                    let place = place.unwrap_or(self.pieces.len());
                    self.pieces.insert(place, Piece { model, files: ModelFiles::default(), percentage, has_collision });
                    place
                });
            }
            b"MODT" => match self.current {
                Some(place) => self.pieces[place].files = ModelFiles::read(field),
                None => field.skip(),
            },
            _ => {}
        }
    }
}

/// Something long that hangs and can bend, such as a wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spline {
    /// How often its picture is repeated.
    pub tiles: f32,
    /// How many parts it has.
    pub slices: u16,
    /// Bits for how `tiles` is meant.
    pub flags: u16,
    /// Its color.
    pub color: [f32; 3],
    /// How much the wind moves it.
    pub wind_sensibility: f32,
    /// How much it bends.
    pub flexibility: f32,
    /// Its pictures.
    pub textures: Option<Link<TextureSet>>,
}

impl Default for Spline {
    fn default() -> Self {
        Self {
            tiles: 1.0,
            slices: 4,
            flags: 0,
            // What the settings `fDefaultSplineColorR` and so on say if no file changes them.
            color: [0.1; 3],
            wind_sensibility: 0.0,
            flexibility: 0.0,
            textures: None,
        }
    }
}

impl FormType for Spline {
    const TAG: Tag = Tag(*b"BNDS");

    fn again(&self) -> Self {
        *self
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DNAM" => {
                field.set(&mut self.tiles);
                field.set(&mut self.slices);
                field.set(&mut self.flags);
                field.set_all(&mut self.color);
                if field.version >= 131 {
                    field.set(&mut self.wind_sensibility);
                    field.set(&mut self.flexibility);
                }
            }
            b"TNAM" => self.textures = field.link(),
            _ => {}
        }
    }
}
