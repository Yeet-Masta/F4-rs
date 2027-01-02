//! What people look like: what their records leave to the race, or say in another way than the race does.

mod extra;

use std::borrow::Cow;

use crate::{
    Forms, Link,
    color::ColorLook,
    head::HeadPart,
    person::{Person, PersonStats, Tint, TintLook},
    race::{Head, Race, RaceNumbers, ShapeGroup, TintChoice, TintColor, TintFiles},
};

impl HeadPart {
    /// The flag of a part that only comes with others.
    const IS_EXTRA: u8 = 1 << 3;
    /// The flags of parts that only men and only women have.
    const FOR_SEX: [u8; 2] = [1 << 1, 1 << 2];

    /// Whether a head has only one part of a kind, such as the hair. The others are scars, necks and what has no kind.
    fn is_single(kind: u32) -> bool {
        matches!(kind, 1..=4 | 6 | 8 | 9)
    }
}

impl Race {
    /// The parts that heads of this race have if people do not say anything else.
    ///
    /// Of the parts in the record, some do not count: those for the other sex, those that only come with others, and a
    /// second hair, mouth and so on. `sex` is 0 for men and 1 for women.
    pub fn default_head_parts<'a>(&'a self, sex: usize, forms: &'a Forms) -> impl Iterator<Item = Link<HeadPart>> + 'a {
        let other_sex = HeadPart::FOR_SEX.get(1 - sex.min(1)).copied().unwrap_or(0);
        let mut kinds = Vec::new();
        let parts = self.heads.get(sex).map(|head| head.parts.as_slice()).unwrap_or_default();
        parts.iter().filter_map(move |part| {
            let part = forms.head_parts.get(part.id)?;
            let HeadPart { flags, kind, .. } = part.data;
            let is_taken = HeadPart::is_single(kind) && kinds.contains(&kind);
            if is_taken || flags & (HeadPart::IS_EXTRA | other_sex) != 0 {
                return None;
            }
            kinds.push(kind);
            Some(Link::new(part.id))
        })
    }

    /// The tint with this number, which can also be one of the other sex.
    fn tint(&self, id: u16) -> Option<&TintChoice> {
        self.heads.iter().flat_map(Head::tint_choices).find(|tint| tint.id == id)
    }

    /// Pairs of opposite changes of the face, by their numbers.
    ///
    /// Races that can change faces but do not say how have the usual ones.
    pub fn face_sliders(&self) -> Cow<'_, [(u32, [String; 2])]> {
        if !self.has_usual_sliders() {
            return Cow::Borrowed(&self.sliders);
        }
        (0..).zip(USUAL_SLIDERS).map(|(id, names)| (id, names.map(str::to_owned))).collect()
    }

    /// The groups of changes of the face for men or women, with those for the usual [sliders](Self::face_sliders).
    pub fn face_shapes(&self, sex: usize) -> Cow<'_, [ShapeGroup]> {
        /// The names of the usual groups, with the places of their sliders in [`USUAL_SLIDERS`].
        const GROUPS: [(&str, &[u32]); 4] = [
            ("Eyes", &[17, 7, 8, 5, 6]),
            ("Nose", &[1, 0]),
            ("Brow", &[11, 9, 10]),
            ("Lip", &[16, 15, 14, 4, 2, 3, 13, 12]),
        ];

        let own = self.heads.get(sex).map(|head| head.shapes.as_slice()).unwrap_or_default();
        if !self.has_usual_sliders() {
            return Cow::Borrowed(own);
        }
        let mut groups = own.to_vec();
        for (name, sliders) in GROUPS {
            match groups.iter_mut().find(|group| group.name.eq_ignore_ascii_case(name)) {
                Some(group) => group.sliders.extend(sliders),
                None => groups.push(ShapeGroup {
                    name: name.to_owned(),
                    choices: Vec::new(),
                    sliders: sliders.to_vec(),
                    mask: u16::MAX,
                }),
            }
        }
        Cow::Owned(groups)
    }

    fn has_usual_sliders(&self) -> bool {
        self.numbers.flags & RaceNumbers::HAS_FACE_SKELETON != 0 && self.sliders.is_empty()
    }
}

/// The names of changes of the face in the models that races have if they do not say anything else.
const USUAL_SLIDERS: [[&str; 2]; 18] = [
    ["NoseShort", "NoseLong"],
    ["NoseDown", "NoseUp"],
    ["JawUp", "JawDown"],
    ["JawNarrow", "JawWide"],
    ["JawBack", "JawForward"],
    ["CheeksDown", "CheeksUp"],
    ["CheeksIn", "CheeksOut"],
    ["EyesMoveDown", "EyesMoveUp"],
    ["EyesMoveIn", "EyesMoveOut"],
    ["BrowDown", "BrowUp"],
    ["BrowIn", "BrowOut"],
    ["BrowBack", "BrowForward"],
    ["LipMoveDown", "LipMoveUp"],
    ["LipMoveIn", "LipMoveOut"],
    ["ChinThin", "ChinWide"],
    ["ChinMoveUp", "ChinMoveDown"],
    ["Overbite", "Underbite"],
    ["EyesBack", "EyesForward"],
];

impl Head {
    fn tint_choices(&self) -> impl Iterator<Item = &TintChoice> {
        self.tints.iter().flat_map(|group| &group.choices)
    }

    /// The place of a tint among all choices. Those that only the other sex has are at the beginning.
    fn place_of_tint(&self, id: u16) -> usize {
        let mut before = 0;
        for group in &self.tints {
            // If a tint is there twice, the first group counts, and in it the last place.
            if let Some(place) = group.choices.iter().rposition(|choice| choice.id == id) {
                return before + place;
            }
            before += group.choices.len();
        }
        0
    }
}

/// The parts of a head while they are collected.
#[derive(Debug, Default)]
struct HeadParts {
    parts: Vec<Option<Link<HeadPart>>>,
    /// Bits for the kinds that are there.
    kinds: u32,
}

impl HeadParts {
    /// Adds a part with those that come with it, unless it is a second one of a kind that heads only have once.
    fn add(&mut self, part: Link<HeadPart>, forms: &Forms) {
        let Some(HeadPart { kind, extra_parts, .. }) = forms.get(part).map(|part| &part.data) else { return };
        // Numbers of kinds begin anew after 32, as they do in the original.
        let bit = 1_u32.wrapping_shl(*kind);
        // Where parts come with each other in a circle, the original never ends.
        if HeadPart::is_single(*kind) && self.kinds & bit != 0 || self.parts.contains(&Some(part)) {
            return;
        }
        self.parts.push(Some(part));
        self.kinds |= bit;
        for extra in extra_parts.iter().flatten() {
            self.add(*extra, forms);
        }
    }
}

impl Person {
    /// Takes the looks that the person has from the race.
    ///
    /// The parts of the head get those that come with them, and what is missing is from the race. The same goes for the
    /// places where parts can be attached. Tints that the race does not have go away.
    pub(crate) fn take_looks_of_race(&mut self, forms: &Forms) {
        let race = self.race.and_then(|race| forms.get(race)).map(|race| &race.data);
        let sex = usize::from(self.stats.flags & PersonStats::IS_FEMALE != 0);
        let mut parts = HeadParts::default();
        let of_race = race.into_iter().flat_map(|race| race.default_head_parts(sex, forms));
        for part in self.looks.head_parts.iter().copied().flatten().chain(of_race) {
            parts.add(part, forms);
        }
        self.looks.head_parts = parts.parts;

        let Some(race) = race else { return };
        for place in &race.attach_points {
            if place.is_some_and(|place| forms.get(place).is_some()) && !self.attach_points.contains(place) {
                self.attach_points.push(*place);
            }
        }

        self.looks.tints.retain_mut(|tint| {
            let Some(choice) = race.tint(tint.id) else { return false };
            tint.take_color(&choice.look, forms);
            true
        });
        let head = &race.heads[sex];
        sort_tints(&mut self.looks.tints, |tint| head.place_of_tint(tint.id));
    }
}

/// Sorts tints by their places, which is the order in which they are painted over each other.
///
/// Those of the same place change their order as in the original. Some people have only tints of the other sex, which
/// are all at the beginning, and one would see the difference.
fn sort_tints(mut tints: &mut [Tint], place: impl Fn(&Tint) -> usize + Copy) {
    while let Some(mut last) = tints.len().checked_sub(1).filter(|last| *last > 0) {
        let middle = place(&tints[0]);
        let mut first = 0;
        while first < last {
            while first < last && place(&tints[last]) > middle {
                last -= 1;
            }
            while first < last && place(&tints[first]) <= middle {
                first += 1;
            }
            tints.swap(first, last);
        }
        tints.swap(0, last);
        let (below, rest) = tints.split_at_mut(last);
        let above = &mut rest[1..];
        // The shorter part is sorted first, so that there are never many calls inside each other.
        let (shorter, longer) = if below.len() < above.len() { (below, above) } else { (above, below) };
        sort_tints(shorter, place);
        tints = longer;
    }
}

impl Tint {
    /// Takes the color that the race has for the number of the color. If it has none, it takes the number for the color.
    fn take_color(&mut self, look: &TintFiles, forms: &Forms) {
        /// The color if the race names one that does not exist.
        const MISSING: [u8; 4] = [0xff; 4];

        // For a person with a color where the race has none, the original reads something else as the colors.
        let (TintLook::Palette(color, id), TintFiles::Palette { colors, .. }) = (&mut self.look, look) else { return };
        let color_of = |choice: &TintColor| Some(forms.get(choice.color?)?.data.look.bytes());
        if let Some(choice) = colors.iter().find(|choice| choice.id == *id) {
            *color = color_of(choice).unwrap_or(MISSING);
        } else if let Some(choice) = colors.iter().find(|choice| color_of(choice) == Some(*color)) {
            *id = choice.id;
        }
    }
}

impl ColorLook {
    /// Red, green, blue and another byte. Colors in the texture of a palette have none.
    fn bytes(self) -> [u8; 4] {
        match self {
            Self::Color(bytes) => bytes,
            Self::InPalette(_) => [0; 4],
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType, Forms, Link,
        color::ColorForm,
        head::HeadPart,
        keyword::Keyword,
        made_up::{forms, numbers, record},
        person::{Person, PersonStats, Tint, TintLook},
        race::Race,
    };

    use super::sort_tints;

    const RACE: u32 = 0x800;
    const KEYWORD: u32 = 0x801;
    const COLOR: u32 = 0x802;
    const HAIR: u32 = 3;

    fn person(forms: &Forms, flags: u32, fields: &[(&[u8; 4], Vec<u8>)]) -> Person {
        // A person is read together with the others, so this takes the first one of a new plugin.
        let stats = (b"ACBS", [numbers(&[flags, 0, 0]), vec![0; 8]].concat());
        let fields = [&[stats, (b"RNAM", numbers(&[RACE]))], fields].concat();
        let read = crate::made_up::forms(&[record(Person::TAG, 0x900, &fields)]);
        let mut person = read.people.get(FormId(0x900)).unwrap().data.clone();
        person.take_looks_of_race(forms);
        person
    }

    fn head_part(id: u32, flags: u8, kind: u32, extra: &[u32]) -> Vec<u8> {
        let extra = extra.iter().map(|&extra| (b"HNAM", numbers(&[extra])));
        let own = [(b"DATA", vec![flags]), (b"PNAM", numbers(&[kind]))];
        record(HeadPart::TAG, id, &own.into_iter().chain(extra).collect::<Vec<_>>())
    }

    #[test]
    fn heads_have_what_the_race_says_unless_people_do() {
        let parts = [
            head_part(1, 0, HAIR, &[2, 3]),
            head_part(2, 8, 0, &[1, 2]),
            head_part(3, 8, 0, &[]),
            head_part(4, 2, HAIR, &[]),
            head_part(5, 0, 2, &[]),
            head_part(6, 4, 5, &[]),
            head_part(7, 0, 2, &[]),
        ];
        let heads = [3, 4, 5, 6, 7, 99].map(|id| (b"HEAD", numbers(&[id])));
        let fields = [&[(b"NAM0", vec![]), (b"MNAM", vec![])], &heads[..], &[(b"FNAM", vec![])], &heads].concat();
        let forms = forms(&[parts.concat(), record(Race::TAG, RACE, &fields)]);
        let parts = |sex, own: &[u32]| {
            let fields: Vec<_> = own.iter().map(|&id| (b"PNAM", numbers(&[id]))).collect();
            let person = person(&forms, sex, &fields);
            person.looks.head_parts.into_iter().map(|part| part.unwrap().id.0).collect::<Vec<_>>()
        };
        // Parts for the other sex and those that come with others do not count, nor do second eyes.
        assert_eq!(parts(0, &[]), [4, 5]);
        assert_eq!(parts(PersonStats::IS_FEMALE, &[]), [5, 6]);
        assert_eq!(parts(0, &[1]), [1, 3, 2, 5]);
        assert_eq!(parts(0, &[99, 7]), [7, 4]);
    }

    #[test]
    fn places_for_parts_come_from_the_race() {
        let race = record(Race::TAG, RACE, &[(b"APPR", numbers(&[KEYWORD, 99, KEYWORD]))]);
        let forms = forms(&[race, record(Keyword::TAG, KEYWORD, &[])]);
        let person = person(&forms, 0, &[(b"APPR", numbers(&[98]))]);
        assert_eq!(person.attach_points, [98, KEYWORD].map(|id| Some(Link::new(FormId(id)))));
    }

    #[test]
    fn tints_are_those_of_the_race() {
        let tint = |slot: u16, id: u16, colors: &[(u32, u16)]| {
            let colors = colors
                .iter()
                .flat_map(|&(color, id)| [numbers(&[color, 0]), id.to_le_bytes().to_vec(), numbers(&[0])].concat());
            let begin = [slot.to_le_bytes(), id.to_le_bytes()].concat();
            [(b"TETI", begin), (b"TTGP", b"\0".to_vec()), (b"TTEC", colors.collect())]
        };
        let groups =
            [tint(0, 1, &[]).to_vec(), tint(7, 2, &[(COLOR, 20), (99, 21)]).to_vec(), vec![(b"TTGE", numbers(&[0]))]];
        let head = [vec![(b"NAM0", vec![]), (b"MNAM", vec![]), (b"TTGP", b"\0".to_vec())], groups.concat()].concat();
        let forms =
            forms(&[record(ColorForm::TAG, COLOR, &[(b"CNAM", vec![1, 2, 3, 4])]), record(Race::TAG, RACE, &head)]);
        let own = |kind: u16, id: u16, rest: &[u8]| {
            [(b"TETI", [kind.to_le_bytes(), id.to_le_bytes()].concat()), (b"TEND", [&[50], rest].concat())]
        };
        let tints = |color: [u8; 4], color_id: u16| {
            let palette = own(1, 2, &[&color[..], &color_id.to_le_bytes()].concat());
            let person = person(&forms, 0, &[own(0, 77, &[]), palette, own(0, 1, &[])].concat());
            person.looks.tints.iter().map(|tint| (tint.id, tint.look)).collect::<Vec<_>>()
        };
        let expected = |color, id| [(1, TintLook::Mask), (2, TintLook::Palette(color, id))];
        assert_eq!(tints([9; 4], 20), expected([1, 2, 3, 4], 20));
        assert_eq!(tints([9; 4], 21), expected([255; 4], 21));
        assert_eq!(tints([1, 2, 3, 4], 55), expected([1, 2, 3, 4], 20));
        assert_eq!(tints([9; 4], 55), expected([9; 4], 55));
    }

    #[test]
    fn tints_of_the_same_place_change_their_order() {
        let sorted = |places: &[u8]| {
            let tint = |(id, &strength)| Tint { id, strength, look: TintLook::Mask };
            let mut tints: Vec<_> = (0..).zip(places).map(tint).collect();
            sort_tints(&mut tints, |tint| tint.strength.into());
            tints.iter().map(|tint| (tint.strength, tint.id)).collect::<Vec<_>>()
        };
        assert_eq!(sorted(&[]), []);
        assert_eq!(sorted(&[3, 1, 2]), [(1, 1), (2, 2), (3, 0)]);
        // Worked out by hand: each step puts the first one behind all others, and what was there to the beginning.
        assert_eq!(sorted(&[0, 0, 0, 0]), [(0, 1), (0, 2), (0, 3), (0, 0)]);
    }

    #[test]
    fn faces_can_change_without_a_word_about_it() {
        let forms = forms(&[record(Race::TAG, RACE, &[])]);
        let mut race = forms.races.get(FormId(RACE)).unwrap().data.clone();
        assert!(race.face_sliders().is_empty() && race.face_shapes(0).is_empty());
        race.numbers.flags = 2;
        assert_eq!(race.face_sliders()[17], (17, ["EyesBack", "EyesForward"].map(str::to_owned)));
        let groups =
            race.face_shapes(1).iter().map(|group| (group.name.clone(), group.sliders.len())).collect::<Vec<_>>();
        assert_eq!(
            groups,
            [("Eyes", 5), ("Nose", 2), ("Brow", 3), ("Lip", 8)].map(|(name, count)| (name.to_owned(), count))
        );
    }
}
