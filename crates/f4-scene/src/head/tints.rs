//! Make-up, scars, skin and the like, as layers that are painted onto a face.

use f4_forms::{
    Forms,
    color::ColorLook,
    material::Textures,
    person::{Person, Tint, TintLook},
    race::{Head, ShapeGroup, TintChoice, TintColor, TintFiles},
};
use glam::{Vec2, Vec3};

use super::{looks, parts};

/// What tints are for, as [`TintChoice::slot`] has it.
mod slot {
    pub const SKIN_TONE: u16 = 12;
    pub const BROWS: u16 = 23;
}

/// A layer that is painted onto a face. Files are in the folder `Textures`.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer<'a> {
    /// A picture whose red says where the layer is. Without one, the alpha of `color` does, or the layer is everywhere if it
    /// is the lowest.
    pub mask: Option<&'a str>,
    /// How strong it is, from 0 to 1.
    pub strength: f32,
    /// Its color.
    pub paint: Option<Paint<'a>>,
    /// A picture that says where it faces.
    pub normal: Option<&'a str>,
    /// A picture that says how it shines.
    pub shine: Option<&'a str>,
}

/// The color of a layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint<'a> {
    /// A picture.
    Picture {
        /// The file.
        file: &'a str,
        /// How it is mixed with what is below.
        mixing: Mixing,
        /// Whether its alpha becomes that of the face.
        keeps_alpha: bool,
    },
    /// Hair, whose shades a picture has in green.
    Hair {
        /// The file.
        file: &'a str,
        /// The line in the texture with the colors of hair, from 0 to 1. Nothing for hair without such a color, where the
        /// original looks past the end of the texture, and finds black.
        line: Option<f32>,
    },
    /// A single color.
    Color {
        /// Red, green and blue, as light and not as in files.
        color: Vec3,
        /// How it is mixed with what is below.
        mixing: Mixing,
    },
}

/// How a layer is mixed with what is below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mixing {
    /// It covers what is below.
    #[default]
    Cover,
    /// It makes what is below darker.
    Multiply,
    /// It makes what is dark below darker, and what is light lighter.
    Overlay,
    /// It makes what is below darker where it is dark itself, and lighter where it is light.
    SoftLight,
    /// The same, but more.
    HardLight,
}

impl Mixing {
    /// The mixing with a number of the original, which takes unknown ones as the first.
    fn from_number(number: u32) -> Self {
        match number {
            1 => Self::Multiply,
            2 => Self::Overlay,
            3 => Self::SoftLight,
            4 => Self::HardLight,
            _ => Self::Cover,
        }
    }

    /// The color that comes from `above` on `below`, before the strength of the layer counts.
    fn mix(self, below: Vec3, above: Vec3) -> Vec3 {
        let each =
            |mix: fn(f32, f32) -> f32| Vec3::new(mix(below.x, above.x), mix(below.y, above.y), mix(below.z, above.z));
        match self {
            Self::Cover => above,
            Self::Multiply => below * above,
            Self::Overlay => each(|below, above| hard_light(above, below)),
            Self::SoftLight => each(soft_light),
            Self::HardLight => each(hard_light),
        }
    }
}

fn hard_light(below: f32, above: f32) -> f32 {
    if above < 0.5 { 2.0 * below * above } else { 1.0 - 2.0 * (1.0 - above) * (1.0 - below) }
}

/// This one mixes colors as files have them.
fn soft_light(below: f32, above: f32) -> f32 {
    let (below, above) = (to_file(below), to_file(above));
    to_light(if above < 0.5 {
        2.0 * below * above + below * below * (1.0 - 2.0 * above)
    } else {
        below.sqrt() * (2.0 * above - 1.0) + 2.0 * below * (1.0 - above)
    })
}

/// How files store light, as the game approximates it here.
const GAMMA: f32 = 2.2;

fn to_file(light: f32) -> f32 {
    light.powf(1.0 / GAMMA)
}

fn to_light(number: f32) -> f32 {
    number.powf(GAMMA)
}

/// A point of a face while it is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Red, green and blue, as light and not as in files.
    pub color: Vec3,
    /// How solid it is.
    pub alpha: f32,
    /// Two numbers that say where it faces.
    pub normal: Vec2,
    /// Two numbers that say how it shines.
    pub shine: Vec2,
}

impl Default for Point {
    fn default() -> Self {
        Self { color: Vec3::ZERO, alpha: 1.0, normal: Vec2::ZERO, shine: Vec2::ZERO }
    }
}

impl Point {
    /// The color as files have it.
    pub fn color_in_file(&self) -> Vec3 {
        Vec3::from_array(self.color.to_array().map(to_file))
    }
}

/// What the pictures of a layer have at a point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Red of the mask.
    pub mask: f32,
    /// The picture with its color, as light and not as in the file.
    pub color: Vec3,
    /// Alpha of that picture.
    pub alpha: f32,
    /// Red and green of the picture that says where it faces.
    pub normal: Vec2,
    /// Red and green of the picture that says how it shines.
    pub shine: Vec2,
}

impl Layer<'_> {
    /// Paints a point of the layer over what is below it.
    ///
    /// `hair_color` gives the color at a place in the texture with the colors of hair: how light it is, and its line.
    pub fn paint_over(
        &self,
        below: Point,
        sample: &Sample,
        is_lowest: bool,
        hair_color: impl Fn(f32, f32) -> Vec3,
    ) -> Point {
        let mask = match (self.mask, is_lowest) {
            (Some(_), _) => sample.mask,
            (None, true) => 1.0,
            (None, false) => sample.alpha,
        };
        let strength = to_file(mask) * self.strength;
        let mut point = below;
        let color = match self.paint {
            None => below.color,
            Some(Paint::Picture { mixing, keeps_alpha, .. }) => {
                if keeps_alpha {
                    point.alpha = sample.alpha;
                }
                mixing.mix(below.color, sample.color)
            }
            Some(Paint::Hair { line, .. }) => line.map_or(Vec3::ZERO, |line| hair_color(to_file(sample.color.y), line)),
            Some(Paint::Color { color, mixing }) => mixing.mix(below.color, color),
        };
        point.color += (color - below.color) * strength;
        if self.normal.is_some() {
            point.normal += (sample.normal - below.normal) * strength;
        }
        if self.shine.is_some() {
            point.shine += (sample.shine - below.shine) * strength;
        }
        point
    }
}

/// A tint that somebody has, with what the race says about it.
struct Worn<'a> {
    choice: &'a TintChoice,
    /// How strong it is, in percent.
    strength: u8,
    /// Red, green, blue and a byte that is not used. Only for tints with a choice of colors.
    color: [u8; 4],
}

impl Worn<'_> {
    fn strength(&self) -> f32 {
        const PERCENT: f32 = 0.01;
        f32::from(self.strength) * PERCENT
    }
}

/// What somebody has painted on the face, in the order of the race, the highest first.
///
/// The race has tints for everybody, but for brows, if somebody has other ones.
fn worn<'a>(person: &Person, head: &'a Head, forms: &Forms) -> Vec<Worn<'a>> {
    let choices = || head.tints.iter().flat_map(|group| &group.choices);
    let own = |choice: &TintChoice| person.looks.tints.iter().find(|tint| tint.id == choice.id);
    let has_brows =
        choices().any(|choice| choice.slot == slot::BROWS && own(choice).is_some_and(|tint| tint.strength > 0));
    choices()
        .filter_map(|choice| match own(choice) {
            Some(tint) => own_tint(choice, tint, forms),
            None if has_brows && choice.slot == slot::BROWS => None,
            None => Some(usual_tint(choice, forms)),
        })
        .collect()
}

/// A tint that somebody has. Its color is the one that the race has under its number now, if there is one.
fn own_tint<'a>(choice: &'a TintChoice, tint: &Tint, forms: &Forms) -> Option<Worn<'a>> {
    let color = match (&choice.look, tint.look) {
        (TintFiles::Mask { .. }, TintLook::Mask) | (TintFiles::Textures { .. }, TintLook::Textures) => [0; 4],
        (TintFiles::Palette { colors, .. }, TintLook::Palette(color, id)) => {
            let known = colors.iter().filter(|color| exists(color, forms)).find(|color| color.id == id);
            known.map_or(color, |known| bytes(known, forms))
        }
        _ => return None,
    };
    Some(Worn { choice, strength: tint.strength, color })
}

/// A tint as all have it who have no other.
fn usual_tint<'a>(choice: &'a TintChoice, forms: &Forms) -> Worn<'a> {
    const WHITE: [u8; 4] = [0xff, 0xff, 0xff, 0];
    let (strength, color) = match &choice.look {
        TintFiles::Mask { .. } => (0.0, [0; 4]),
        TintFiles::Textures { strength, .. } => (*strength, [0; 4]),
        TintFiles::Palette { first, colors, .. } => {
            let mut colors = colors.iter().filter(|color| exists(color, forms));
            let first = usize::try_from(*first).ok().and_then(|first| colors.nth(first));
            first.map_or((0.0, WHITE), |first| (first.strength, bytes(first, forms)))
        }
    };
    Worn { choice, strength: low_byte(strength * 100.0), color }
}

/// The lowest byte of a number without what is behind the point, which the original keeps of strengths.
fn low_byte(number: f32) -> u8 {
    match number as i64 {
        // Too large. The original has the lowest number there is for it then.
        i64::MAX => 0,
        whole => whole as u8,
    }
}

/// Whether the color of a tint is there. The original forgets the others.
fn exists(color: &TintColor, forms: &Forms) -> bool {
    color.color.is_some_and(|color| forms.get(color).is_some())
}

/// The bytes of a color. Colors in the texture for hair count as black.
fn bytes(color: &TintColor, forms: &Forms) -> [u8; 4] {
    match color.color.and_then(|color| forms.get(color)).map(|form| form.data.look) {
        Some(ColorLook::Color(color)) => color,
        Some(ColorLook::InPalette(_)) | None => [0; 4],
    }
}

/// The tint of somebody's body, which fits the face: red, green, blue and strength.
///
/// Finished heads go with [`Looks::body_tint`](f4_forms::person::Looks::body_tint) instead, which the editor computed.
pub fn body_tint(person: &Person, forms: &Forms) -> [u8; 4] {
    const NONE: [u8; 4] = [128, 128, 128, 255];
    let Some((_, head)) = parts::race(person, forms) else { return NONE };
    let worn = worn(person, head, forms);
    let skin = worn.iter().find(|worn| worn.choice.slot == slot::SKIN_TONE && worn.strength > 0);
    skin.map_or(NONE, |skin| {
        let [red, green, blue, _] = skin.color;
        [red, green, blue, low_byte(skin.strength() * 255.0)]
    })
}

/// The layers of somebody's face, the lowest first. `is_there` says whether there is a file in the folder `Textures`.
///
/// What belongs to shapes of the face is above its usual textures, and tints are above both.
pub fn layers<'a>(person: &Person, forms: &'a Forms, is_there: impl Fn(&str) -> bool) -> Vec<Layer<'a>> {
    let Some((_, head)) = parts::race(person, forms) else { return Vec::new() };
    let found = |file: &'a str| Some(file).filter(|file| !file.is_empty() && is_there(file));
    let pictures = |textures: &'a Textures| {
        [&textures.color, &textures.normal, &textures.shine].map(|file| file.as_deref().and_then(found))
    };
    let mut layers = Vec::new();
    if let Some(face) = looks::face_textures(person, forms) {
        let [color, normal, shine] = pictures(&face.data.textures);
        let keeps_alpha = person.stats.flags & HAS_CLEAR_FACE != 0;
        let paint = color.map(|file| Paint::Picture { file, mixing: Mixing::Cover, keeps_alpha });
        layers.push(Layer { mask: None, strength: 1.0, paint, normal, shine });
    }
    for group in &head.shapes {
        let Some((mask, strength, set)) = shape_textures(person, group, head, forms) else { continue };
        let Some(mask) = found(mask) else { continue };
        let [color, normal, shine] = pictures(set);
        let paint = color.map(|file| Paint::Picture { file, mixing: Mixing::Cover, keeps_alpha: false });
        layers.push(Layer { mask: Some(mask), strength, paint, normal, shine });
    }
    for tint in worn(person, head, forms).iter().rev().filter(|tint| tint.strength > 0) {
        layers.extend(tint_layer(tint, person, forms, &found));
    }
    layers
}

/// The flag of people one can see through the face of.
const HAS_CLEAR_FACE: u32 = 1 << 24;

/// The mask, the strength and the textures that belong to the shape that somebody has chosen from a group.
fn shape_textures<'a>(
    person: &Person,
    group: &'a ShapeGroup,
    head: &'a Head,
    forms: &'a Forms,
) -> Option<(&'a str, f32, &'a Textures)> {
    let strength = |id| person.looks.face_shapes.iter().find(|(other, _)| *other == id).map(|(_, strength)| *strength);
    let chosen =
        group.choices.iter().find_map(|choice| Some((choice, strength(choice.id).filter(|part| *part > 0.0)?)));
    let (chosen, strength) = chosen?;
    let mut tints = head.tints.iter().flat_map(|group| &group.choices);
    let TintFiles::Mask { file, .. } = &tints.find(|tint| tint.id == group.mask)?.look else { return None };
    Some((file, strength, &forms.get(chosen.textures?)?.data.textures))
}

/// The layer of a tint. Masks without colors are only for the textures of shapes.
fn tint_layer<'a>(
    tint: &Worn<'a>,
    person: &Person,
    forms: &Forms,
    found: &impl Fn(&'a str) -> Option<&'a str>,
) -> Option<Layer<'a>> {
    let strength = tint.strength();
    match &tint.choice.look {
        TintFiles::Mask { .. } => None,
        TintFiles::Textures { files: [color, normal, shine], mixing, .. } => {
            let paint = found(color).map(|file| {
                if tint.choice.slot == slot::BROWS {
                    Paint::Hair { file, line: looks::hair_line(person, forms) }
                } else {
                    Paint::Picture { file, mixing: Mixing::from_number(*mixing), keeps_alpha: false }
                }
            });
            Some(Layer { mask: None, strength, paint, normal: found(normal), shine: found(shine) })
        }
        TintFiles::Palette { file, colors, .. } => {
            let mixing = if tint.choice.slot == slot::SKIN_TONE {
                Mixing::SoftLight
            } else {
                mixing_of_color(colors, tint.color, strength, forms)
            };
            let [red, green, blue, _] = tint.color.map(|part| to_light(f32::from(part) / 255.0));
            let paint = Some(Paint::Color { color: Vec3::new(red, green, blue), mixing });
            Some(Layer { mask: Some(found(file)?), strength, paint, normal: None, shine: None })
        }
    }
}

/// How a color of a tint is mixed: as the race says for the last one that looks the same, or the first of these with the
/// same strength.
fn mixing_of_color(colors: &[TintColor], color: [u8; 4], strength: f32, forms: &Forms) -> Mixing {
    let same = || colors.iter().filter(|other| exists(other, forms) && bytes(other, forms) == color);
    #[expect(clippy::float_cmp, reason = "the original compares them like this")]
    let exact = same().find(|other| other.strength == strength);
    Mixing::from_number(exact.or_else(|| same().next_back()).map_or(0, |color| color.mixing))
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link, race::TintGroup};

    use super::*;
    use crate::testing::{forms, record};

    const RACE: u32 = 0x800;
    const RED: u32 = 0x801;
    const BLUE: u32 = 0x802;
    const FACE: u32 = 0x803;
    const SCAR: u32 = 0x804;
    const HAIR: u32 = 0x805;

    fn tint(slot: u16, id: u16, look: TintFiles) -> TintChoice {
        TintChoice { slot, id, title: String::new(), conditions: Default::default(), flags: 0, look }
    }

    fn of_race(first: i32) -> TintFiles {
        let color =
            |color, strength, id, mixing| TintColor { color: Some(Link::new(FormId(color))), strength, id, mixing };
        let colors =
            vec![color(RED, 0.25, 1, 1), color(0x999, 1.0, 2, 0), color(BLUE, 0.5, 3, 2), color(BLUE, 0.75, 4, 3)];
        TintFiles::Palette { file: "mask.dds".into(), first, colors }
    }

    fn colors() -> Forms {
        forms(&[
            record("CLFM", RED, 0, &[("CNAM", &[255, 0, 0, 0])]),
            record("CLFM", BLUE, 0, &[("CNAM", &[0, 0, 255, 0])]),
        ])
    }

    fn head(choices: Vec<TintChoice>) -> Head {
        Head { tints: vec![TintGroup { choices, ..TintGroup::default() }], ..Head::default() }
    }

    /// The numbers, strengths and colors of what somebody has painted on the face.
    fn worn_by(tints: &[(u16, u8, TintLook)], head: &Head) -> Vec<(u16, u8, [u8; 4])> {
        let mut person = Person::default();
        person.looks.tints = tints.iter().map(|&(id, strength, look)| Tint { id, strength, look }).collect();
        worn(&person, head, &colors()).iter().map(|worn| (worn.choice.id, worn.strength, worn.color)).collect()
    }

    #[test]
    fn races_say_what_is_not_chosen() {
        let textures = |strength| TintFiles::Textures { files: Default::default(), mixing: 0, strength };
        let head = head(vec![
            tint(0, 10, TintFiles::Mask { file: String::new(), mixing: 0 }),
            // The color that is missing does not count, so that the second one is blue.
            tint(12, 11, of_race(1)),
            tint(13, 12, of_race(-1)),
            tint(23, 13, textures(1.0)),
            tint(23, 14, textures(0.5)),
            tint(21, 15, textures(-0.01)),
        ]);
        let [red, blue, white] = [[255, 0, 0, 0], [0, 0, 255, 0], [255, 255, 255, 0]];
        let none = [0; 4];
        assert_eq!(
            worn_by(&[], &head),
            [(10, 0, none), (11, 50, blue), (12, 0, white), (13, 100, none), (14, 50, none), (15, 255, none)]
        );
        // Chosen brows take the place of all others, but not if they cannot be seen.
        let brows = |strength| [(14, strength, TintLook::Textures)];
        assert_eq!(worn_by(&brows(70), &head)[3..], [(14, 70, none), (15, 255, none)]);
        assert_eq!(worn_by(&brows(0), &head)[3..], [(13, 100, none), (14, 0, none), (15, 255, none)]);
        // The color is what the race has under the number, or else what the person has.
        let old = [1, 2, 3, 4];
        let own = [(11, 30, TintLook::Palette(old, 1)), (12, 40, TintLook::Palette(old, 2))];
        assert_eq!(worn_by(&own, &head)[1..3], [(11, 30, red), (12, 40, old)]);
        // This one is of another kind than that of the race.
        assert_eq!(worn_by(&[(11, 30, TintLook::Mask)], &head)[1].0, 12);
    }

    #[test]
    fn colors_say_how_they_are_mixed() {
        let TintFiles::Palette { colors: choices, .. } = of_race(0) else { unreachable!() };
        let mixing = |color, strength| mixing_of_color(&choices, color, strength, &colors());
        assert_eq!(mixing([255, 0, 0, 0], 0.9), Mixing::Multiply);
        assert_eq!(mixing([0, 0, 255, 0], 0.5), Mixing::Overlay);
        assert_eq!(mixing([0, 0, 255, 0], 0.6), Mixing::SoftLight);
        assert_eq!(mixing([0, 255, 0, 0], 0.5), Mixing::Cover);
    }

    /// A race with a usual face, a scar that belongs to a shape, a tint of the skin, and brows.
    fn people() -> (Person, Forms) {
        let link = |id: u32| id.to_le_bytes();
        let id = |slot: u16, id: u16| [slot.to_le_bytes(), id.to_le_bytes()].concat();
        let skin_color = [&link(RED)[..], &0.5_f32.to_le_bytes(), &[1, 0], &[0; 4]].concat();
        let (mask, skin, brows) = (id(0, 1), id(12, 2), id(23, 3));
        let end: (&str, &[u8]) = ("TTGE", &[0; 4]);
        let title: (&str, &[u8]) = ("TTGP", b"\0");
        let (face, line) = (link(FACE), 0.75_f32.to_le_bytes());
        let (scar, hair) = (link(SCAR), link(HAIR));
        let fields: Vec<(&str, &[u8])> = vec![
            ("NAM0", b""),
            ("MNAM", b""),
            ("HCLF", &hair),
            ("DFTM", &face),
            ("MPGN", b"Marks\0"),
            ("MPPI", &[7, 0, 0, 0]),
            ("MPPT", &scar),
            ("MPPK", &[1, 0]),
            title,
            ("TETI", &mask),
            title,
            ("TTET", b"scar_mask.dds\0"),
            ("TETI", &skin),
            title,
            ("TTET", b"skin_mask.dds\0"),
            ("TTEC", &skin_color),
            ("TTED", &[0; 4]),
            ("TETI", &brows),
            title,
            ("TTET", b"brows.dds\0"),
            ("TTED", &[0, 0, 0x80, 0x3f]),
            end,
        ];
        let forms = forms(&[
            record("RACE", RACE, 0, &fields),
            record("CLFM", RED, 0, &[("CNAM", &[255, 0, 0, 0])]),
            record("CLFM", HAIR, 0, &[("CNAM", &line), ("FNAM", &[2, 0, 0, 0])]),
            record("TXST", FACE, 0, &[("TX00", b"face.dds\0"), ("TX01", b"face_n.dds\0"), ("TX07", b"missing.dds\0")]),
            record("TXST", SCAR, 0, &[("TX01", b"scar_n.dds\0")]),
        ]);
        let mut person = Person { race: Some(Link::new(FormId(RACE))), ..Person::default() };
        person.looks.face_shapes = vec![(7, 0.25)];
        (person, forms)
    }

    #[test]
    fn layers_are_in_order() {
        let (person, forms) = people();
        let layers = layers(&person, &forms, |file| file != "missing.dds");
        let none = Layer { mask: None, strength: 1.0, paint: None, normal: None, shine: None };
        let picture = Paint::Picture { file: "face.dds", mixing: Mixing::Cover, keeps_alpha: false };
        let red = Paint::Color { color: Vec3::X, mixing: Mixing::SoftLight };
        assert_eq!(
            layers,
            [
                Layer { paint: Some(picture), normal: Some("face_n.dds"), ..none },
                Layer { mask: Some("scar_mask.dds"), strength: 0.25, normal: Some("scar_n.dds"), ..none },
                // The race has its tints the other way around.
                Layer { paint: Some(Paint::Hair { file: "brows.dds", line: Some(0.75) }), ..none },
                Layer { mask: Some("skin_mask.dds"), strength: 0.5, paint: Some(red), ..none },
            ]
        );
        assert_eq!(body_tint(&person, &forms), [255, 0, 0, 127]);
        assert_eq!(body_tint(&Person::default(), &forms), [128, 128, 128, 255]);
        let mut person = person;
        let mut with_strength = |strength| {
            person.looks.tints = vec![Tint { id: 2, strength, look: TintLook::Palette([0; 4], 1) }];
            body_tint(&person, &forms)
        };
        // 1 % of 255 is 2.55, and 200 % are 510, which is 254 more than a byte can count.
        assert_eq!([1, 200].map(&mut with_strength), [[255, 0, 0, 2], [255, 0, 0, 254]]);
        assert_eq!(with_strength(0), [128, 128, 128, 255]);
    }

    #[test]
    fn strengths_keep_their_lowest_byte() {
        let numbers = [99.9, -1.5, 256.0, 1e30, f32::NEG_INFINITY, f32::NAN];
        assert_eq!(numbers.map(low_byte), [99, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn layers_without_their_mask_are_left_out() {
        let (person, forms) = people();
        let count = |missing: &str| layers(&person, &forms, |file| file != missing).len();
        assert_eq!(["scar_mask.dds", "skin_mask.dds", "scar_n.dds", "none"].map(count), [3, 3, 4, 4]);
    }

    #[test]
    fn colors_are_mixed_by_their_formulas() {
        let mix = |mixing: Mixing, below, above| mixing.mix(Vec3::splat(below), Vec3::splat(above)).x;
        assert_eq!(mix(Mixing::Cover, 0.25, 0.75), 0.75);
        assert_eq!(mix(Mixing::Multiply, 0.25, 0.75), 0.1875);
        // What is below decides here, and what is above for hard light.
        assert_eq!([mix(Mixing::Overlay, 0.25, 0.75), mix(Mixing::Overlay, 0.75, 0.25)], [0.375, 0.625]);
        assert_eq!([mix(Mixing::HardLight, 0.25, 0.75), mix(Mixing::HardLight, 0.75, 0.25)], [0.625, 0.375]);
        let soft = |below, above| to_file(mix(Mixing::SoftLight, to_light(below), to_light(above)));
        // 2/16 + 1/16 x 1/2, and 1/2 x 1/2 + 2 x 1/4 x 1/4. Powers are not exact.
        assert!((soft(0.25, 0.25) - 0.15625).abs() < 1e-6);
        assert!((soft(0.25, 0.75) - 0.375).abs() < 1e-6);
    }

    #[test]
    fn strength_says_how_much_of_a_layer_one_sees() {
        let paint = Paint::Picture { file: "", mixing: Mixing::Cover, keeps_alpha: true };
        let layer = Layer { mask: None, strength: 0.5, paint: Some(paint), normal: Some(""), shine: None };
        let below = Point { color: Vec3::X, alpha: 1.0, normal: Vec2::X, shine: Vec2::X };
        let sample = Sample { mask: 0.0, color: Vec3::Y, alpha: 0.0, normal: Vec2::Y, shine: Vec2::Y };
        let paint_over = |layer: &Layer<'_>, is_lowest| layer.paint_over(below, &sample, is_lowest, |_, _| Vec3::Z);
        let half = Point { color: Vec3::new(0.5, 0.5, 0.0), alpha: 0.0, normal: Vec2::splat(0.5), shine: Vec2::X };
        assert_eq!(paint_over(&layer, true), half);
        // Others are where their picture is solid, which is nowhere.
        assert_eq!(paint_over(&layer, false), Point { alpha: 0.0, ..below });
        let hair = Layer { strength: 1.0, paint: Some(Paint::Hair { file: "", line: Some(0.0) }), ..layer.clone() };
        assert_eq!(paint_over(&hair, true).color, Vec3::Z);
        let bald = Layer { strength: 1.0, paint: Some(Paint::Hair { file: "", line: None }), ..layer };
        assert_eq!(paint_over(&bald, true).color, Vec3::ZERO);
    }
}
