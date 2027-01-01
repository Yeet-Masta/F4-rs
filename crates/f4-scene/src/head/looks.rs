//! The colors and textures that people have on the parts of their heads.

use f4_forms::{
    Form, Forms, Link,
    color::{ColorForm, ColorLook},
    head::HeadPart,
    material::{TextureSet, Textures},
    person::Person,
};

use super::{
    parts::{self, flag, kind},
    tints,
};

/// What a part looks like on somebody, where that differs from its material.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PieceLook<'a> {
    /// The file with its color, in the folder `Textures`.
    pub color: Option<&'a str>,
    /// More files, which only count if the material is skin with a tint.
    pub skin: SkinLook<'a>,
    /// The line in the texture with the colors of hair, from 0 to 1, if the material uses one.
    pub palette_line: Option<f32>,
    /// Whether it is the face, whose textures are made from [layers](tints::layers) if the material is one for faces.
    pub is_face: bool,
}

/// What skin looks like on somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkinLook<'a> {
    /// The file that says where it faces.
    pub normal: Option<&'a str>,
    /// The file that says how it shines.
    pub shine: Option<&'a str>,
    /// Its tint as red, green, blue and strength.
    pub tint: [u8; 4],
}

impl<'a> PieceLook<'a> {
    /// What a part of somebody's head looks like.
    pub fn new(person: &Person, part: &'a HeadPart, forms: &'a Forms) -> Self {
        let has_path =
            |set: &&'a Form<TextureSet>| set.data.textures.color.as_ref().is_some_and(|path| !path.is_empty());
        let is_face = part.kind == kind::FACE;
        let own = || part.textures.and_then(|set| forms.get(set));
        let of_body = part.flags & flag::HAS_BODY_TEXTURES != 0;
        let of_person = match (of_body, is_face) {
            (true, _) => body_textures(person, forms),
            (false, true) => face_textures(person, forms),
            (false, false) => None,
        };
        // Only the file with the color has to be there for the set to count.
        let color = of_person.filter(has_path).or_else(own);
        let set = of_person.or_else(own).map(|set| &set.data.textures);
        let file = |file: fn(&Textures) -> &Option<String>| file(set?).as_deref().filter(|path| !path.is_empty());
        Self {
            color: color.filter(has_path).and_then(|set| set.data.textures.color.as_deref()),
            skin: SkinLook {
                normal: file(|set| &set.normal),
                shine: file(|set| &set.shine),
                tint: tints::body_tint(person, forms),
            },
            palette_line: palette_line(part.color.or_else(|| hair_color(person, forms)), forms),
            is_face,
        }
    }
}

/// The color of somebody's hair, or that which the race has for all.
fn hair_color(person: &Person, forms: &Forms) -> Option<Link<ColorForm>> {
    let own = person.looks.hair_color.filter(|&color| forms.get(color).is_some());
    own.or_else(|| parts::race(person, forms)?.1.hair_color)
}

/// Where a color is in the texture with the colors of hair, if it is one of these.
fn palette_line(color: Option<Link<ColorForm>>, forms: &Forms) -> Option<f32> {
    match forms.get(color?)?.data.look {
        ColorLook::InPalette(line) => Some(line),
        ColorLook::Color(_) => None,
    }
}

/// The line for the color of somebody's hair.
pub(super) fn hair_line(person: &Person, forms: &Forms) -> Option<f32> {
    palette_line(hair_color(person, forms), forms)
}

/// The textures of somebody's face, or those that the race has for all.
pub(super) fn face_textures<'a>(person: &Person, forms: &'a Forms) -> Option<&'a Form<TextureSet>> {
    let own = person.looks.face.and_then(|face| forms.get(face));
    own.or_else(|| forms.get(parts::race(person, forms)?.1.face?))
}

/// The textures of somebody's body, from what they wear as skin.
fn body_textures<'a>(person: &Person, forms: &'a Forms) -> Option<&'a Form<TextureSet>> {
    let (race, _) = parts::race(person, forms)?;
    let skin = person.skin.and_then(|skin| forms.get(skin)).or_else(|| forms.get(race.data.skin?))?;
    let body = u32::try_from(race.data.numbers.body).ok().and_then(|body| 1_u32.checked_shl(body))?;
    let models = skin.data.worn.iter().filter_map(|worn| forms.get(worn.model?));
    let model = models.into_iter().find(|model| model.data.body_parts & body != 0)?;
    let [of_men, of_women] = model.data.skins;
    let own = if parts::is_woman(person) { of_women } else { of_men };
    forms.get(own.or(of_men)?)
}
