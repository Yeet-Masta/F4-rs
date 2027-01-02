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

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, person::PersonStats};

    use super::*;
    use crate::testing::{forms, record};

    const RACE: u32 = 0x800;
    const FACE: u32 = 0x801;
    const OWN: u32 = 0x802;
    const HAIR: u32 = 0x803;
    const RED: u32 = 0x804;
    const NO_COLOR: u32 = 0x805;

    fn plugin() -> Forms {
        let (face, hair) = (FACE.to_le_bytes(), HAIR.to_le_bytes());
        forms(&[
            record("RACE", RACE, 0, &[("NAM0", b""), ("MNAM", b""), ("HCLF", &hair), ("DFTM", &face)]),
            record("TXST", FACE, 0, &[("TX00", b"face.dds\0"), ("TX01", b"face_n.dds\0")]),
            record("TXST", OWN, 0, &[("TX00", b"own.dds\0"), ("TX07", b"own_s.dds\0")]),
            record("TXST", NO_COLOR, 0, &[("TX01", b"only_n.dds\0")]),
            record("CLFM", HAIR, 0, &[("CNAM", &0.25_f32.to_le_bytes()), ("FNAM", &[2, 0, 0, 0])]),
            record("CLFM", RED, 0, &[("CNAM", &[255, 0, 0, 0])]),
        ])
    }

    fn part(kind: u32, textures: u32) -> HeadPart {
        let mut part = HeadPart::default();
        part.kind = kind;
        part.textures = Some(Link::new(FormId(textures)));
        part
    }

    fn somebody() -> Person {
        Person { race: Some(Link::new(FormId(RACE))), ..Person::default() }
    }

    #[test]
    fn faces_look_as_the_person_says_and_then_the_race() {
        let forms = plugin();
        let mut person = somebody();
        let files = |person: &Person, part: &HeadPart| {
            let look = PieceLook::new(person, part, &forms);
            [look.color, look.skin.normal, look.skin.shine].map(|file| file.map(str::to_owned))
        };
        let some = |files: [&str; 3]| files.map(|file| (!file.is_empty()).then(|| file.to_owned()));
        assert_eq!(files(&person, &part(kind::FACE, OWN)), some(["face.dds", "face_n.dds", ""]));
        assert_eq!(files(&person, &part(kind::HAIR, OWN)), some(["own.dds", "", "own_s.dds"]));
        // Without a color, that of the part counts, but not its other files.
        person.looks.face = Some(Link::new(FormId(NO_COLOR)));
        assert_eq!(files(&person, &part(kind::FACE, OWN)), some(["own.dds", "only_n.dds", ""]));
    }

    #[test]
    fn hair_has_the_color_of_the_person_or_of_the_race() {
        let forms = plugin();
        let line = |own: Option<u32>, of_part: Option<u32>| {
            let (mut person, mut part) = (somebody(), part(kind::HAIR, 0));
            let link = |id: u32| Link::new(FormId(id));
            (person.looks.hair_color, part.color) = (own.map(link), of_part.map(link));
            PieceLook::new(&person, &part, &forms).palette_line
        };
        assert_eq!(line(None, None), Some(0.25));
        assert_eq!(line(Some(0x999), None), Some(0.25));
        // This color is not one of those in the texture.
        assert_eq!(line(Some(RED), None), None);
        assert_eq!(line(Some(HAIR), Some(RED)), None);
    }

    #[test]
    fn necks_look_like_the_body() {
        /// What people of the race wear as skin: hands first, and then the body.
        const SKIN: u32 = 0x810;
        const HANDS: u32 = 0x811;
        const BODY: u32 = 0x812;
        let (skin, hands, body) = (SKIN.to_le_bytes(), HANDS.to_le_bytes(), BODY.to_le_bytes());
        let (face, own) = (FACE.to_le_bytes(), OWN.to_le_bytes());
        let looks = |textures_of_women: bool| {
            // The place of the body is the last number here, and it is the third one.
            let numbers: [u8; 72] = std::array::from_fn(|place| if place == 68 { 3 } else { 0 });
            let mut textures: Vec<(&str, &[u8])> = vec![("BOD2", &[8, 0, 0, 0]), ("NAM0", &face)];
            textures.extend(textures_of_women.then_some(("NAM1", &own[..])));
            let forms = forms(&[
                record("RACE", RACE, 0, &[("DATA", &numbers), ("WNAM", &skin)]),
                record("ARMO", SKIN, 0, &[("MODL", &hands), ("MODL", &body)]),
                record("ARMA", HANDS, 0, &[("BOD2", &[4, 0, 0, 0]), ("NAM0", &own)]),
                record("ARMA", BODY, 0, &textures),
                record("TXST", FACE, 0, &[("TX00", b"men.dds\0")]),
                record("TXST", OWN, 0, &[("TX00", b"women.dds\0")]),
            ]);
            [0, PersonStats::IS_FEMALE].map(|flags| {
                let mut person = somebody();
                person.stats.flags = flags;
                let mut neck = HeadPart::default();
                neck.flags |= flag::HAS_BODY_TEXTURES;
                PieceLook::new(&person, &neck, &forms).color.map(str::to_owned)
            })
        };
        let some = |file: &str| Some(file.to_owned());
        assert_eq!(looks(true), [some("men.dds"), some("women.dds")]);
        // Without own textures, women have those of men.
        assert_eq!(looks(false), [some("men.dds"), some("men.dds")]);
    }
}
