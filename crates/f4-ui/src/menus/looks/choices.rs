//! What there is to choose from for a face.

use std::sync::Arc;

use f4_forms::{
    Any, Form, Forms, Link,
    color::{ColorForm, ColorLook},
    condition::Conditions,
    head::HeadPart,
    list::FormList,
    person::{BoneShape, Person},
    race::{FaceRegion, Head, Race, ShapeGroup, TintChoice, TintFiles},
};

use super::axes::Mapping;

/// What the player can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Everything, at the beginning of the game. There can be two people to choose from.
    #[default]
    Beginning,
    /// Everything.
    Everything,
    /// The hair and beard, at a barber's.
    Hair,
    /// The face without the hair, at a surgeon's.
    Face,
}

impl Mode {
    /// The mode with a number of scripts.
    pub fn from_number(number: u32) -> Option<Self> {
        [Self::Beginning, Self::Everything, Self::Hair, Self::Face].get(number as usize).copied()
    }

    /// Whether the player chooses from finished people, too.
    fn is_whole(self) -> bool {
        matches!(self, Self::Beginning | Self::Everything)
    }
}

/// A part of the face that the player changes as one, from the file `…FacialBoneRegions….txt` of the race.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Region {
    /// The number that [people](f4_forms::person::Looks::face_bones) have for it.
    pub id: u32,
    /// What it is called, if the race does not [say it](f4_forms::race::FaceRegion::title).
    pub name: Arc<str>,
    /// How it is if somebody does not say anything else.
    pub usual: BoneShape,
    /// The [bits](super::Axis::bit) of the axes along which one of its bones can be moved: see [`Axis::moved`](super::Axis::moved).
    pub axes: u16,
    /// The name of the group with changes of the face that belongs to it (`AssociatedMorphGroup`).
    pub shapes: Option<Arc<str>>,
    /// What the tints are for that belong to it (`AssociatedTintGroup`), as in [`TintChoice::slot`].
    pub tint_slot: Option<u16>,
    /// The [kind](HeadPart::kind) of the part of the head that belongs to it (`AssociatedHeadPartType`).
    pub part: Option<u32>,
    /// The numbers of pairs of opposite changes that belong to it (`AssociatedMorphSliders`).
    pub sliders: Vec<u32>,
}

/// Something with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Named<T> {
    /// What it is.
    pub value: T,
    /// What it is called.
    pub name: Arc<str>,
}

/// A change of the face, of which people choose one in each group.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shape {
    pub id: u32,
    pub title: Arc<str>,
    /// The name of the change in the model.
    pub shape: String,
    /// Textures that belong to it.
    pub textures: Option<Link<f4_forms::material::TextureSet>>,
}

/// A group of changes of the face.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shapes {
    pub name: Arc<str>,
    /// Those that the player can choose.
    pub choices: Vec<Shape>,
}

/// A group of tints, such as scars.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tints {
    pub name: Arc<str>,
    /// The place of the group in the head.
    pub group: usize,
    pub choices: Vec<TintChoice>,
}

/// What a tint is for, as far as the menu treats it in its own way.
pub(super) mod slot {
    /// The color of the skin.
    pub const SKIN_TONE: u16 = 12;
    /// Paint on the face.
    pub const PAINT: u16 = 13;
    /// Color on the lower part of the cheeks.
    pub const LOWER_CHEEKS: u16 = 15;
    /// Brows, which belong to a region.
    pub const BROWS: u16 = 23;
    /// What does not only say where something is: that is for the first ones.
    pub const FIRST_SEEN: u16 = 7;
    /// What the surgeon can change, from [`FIRST_SEEN`] on.
    pub const LAST_FOR_SURGEON: u16 = 24;
}

/// Bits of [`TintChoice::flags`].
pub(super) mod flag {
    /// It is there or not, and never only a bit.
    pub const IS_ALL_OR_NOTHING: u8 = 1;
    /// The player can choose it among the details.
    pub const IS_DETAIL: u8 = 2;
}

/// What is needed to find out what there is to choose from.
pub struct Source<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// The person's race.
    pub race: &'a Form<Race>,
    /// The person's sex: 0 for men and 1 for women.
    pub sex: usize,
    /// What the player can change.
    pub mode: Mode,
    /// The regions of the faces of men and women of the race.
    pub regions: [&'a [Region]; 2],
    /// The [file](Mapping::file) for the race and sex, if there is one.
    pub mapping: Option<&'a str>,
    /// The list that says in which order choices are shown (the default object `ChargenOptionSortedList`).
    pub order: Option<&'a FormList>,
    /// Whether only what is meant for players can be chosen.
    pub is_for_players: bool,
    /// Whether conditions are true, for the person and the one who does the work.
    pub is_met: &'a dyn Fn(&Conditions) -> bool,
}

/// What there is to choose from for one person.
#[derive(Clone, Debug, Default)]
pub struct Choices {
    /// People whose looks can be taken over.
    pub presets: Vec<Link<Person>>,
    /// Colors for the hair, with each color.
    pub hair_colors: Vec<Named<Link<ColorForm>>>,
    /// The parts of heads by their [kind](HeadPart::kind). Nothing stands for no beard.
    pub(super) parts: [Vec<Option<Named<Link<HeadPart>>>>; 10],
    /// The parts that somebody has who does not say anything else, by their kind.
    pub(super) usual_parts: [Option<Link<HeadPart>>; 10],
    /// The parts that come along with others.
    pub(super) extra_parts: Vec<(Link<HeadPart>, Vec<Link<HeadPart>>)>,
    /// All parts that the player could have, with their kinds.
    pub(super) kinds: Vec<(Link<HeadPart>, u32)>,
    pub(super) usual_hair_color: Option<Link<ColorForm>>,
    /// The regions of the person's sex, then those of the other one.
    pub(super) regions: Vec<Region>,
    /// How many of them are for the person's sex.
    pub(super) own_regions: usize,
    /// Whether the player can change the face, and not only the hair.
    pub(super) has_face: bool,
    pub(super) mapping: Mapping,
    pub(super) shapes: Vec<Shapes>,
    /// Pairs of opposite changes.
    pub(super) sliders: Vec<(u32, [String; 2])>,
    /// The skin.
    pub(super) skin: Option<TintChoice>,
    /// Tints that belong to regions.
    pub(super) face_parts: Vec<Tints>,
    /// The other tints.
    pub(super) details: Vec<Tints>,
    /// All tints of the person's sex, as the race has them.
    pub(super) head: Head,
    /// The colors of tints.
    pub(super) colors: Vec<Named<(Link<ColorForm>, [u8; 4])>>,
}

impl Choices {
    /// The kinds of parts that the menu is about.
    pub(super) const EYES: u32 = 2;
    pub(super) const HAIR: u32 = 3;
    pub(super) const BEARD: u32 = 4;

    /// Finds out what there is.
    pub fn new(source: &Source<'_>) -> Self {
        let Source { forms, race, sex, mode, .. } = *source;
        let empty = Head::default();
        let head = race.data.heads.get(sex).unwrap_or(&empty);
        let mut choices = Self {
            usual_hair_color: head.hair_color,
            sliders: race.data.face_sliders().into_owned(),
            head: head.clone(),
            ..Self::default()
        };
        choices.find_colors(forms);
        choices.find_usual_parts(source);
        let regions = |sex: usize| {
            let known = race.data.heads.get(sex).map(|head| head.regions.as_slice()).unwrap_or_default();
            all_regions(known, source.regions.get(sex).copied().unwrap_or_default())
        };
        let (own, others) = (regions(sex), regions(1 - sex.min(1)));
        choices.own_regions = own.len();
        choices.regions = [own, others].concat();

        if mode.is_whole() {
            choices.presets.clone_from(&head.presets);
        }
        if mode != Mode::Face {
            choices.find_hair_colors(source, head);
        }
        choices.find_parts(source);
        choices.has_face = mode != Mode::Hair;
        if choices.has_face {
            let regions = &choices.regions;
            let has_region = |id| regions.iter().any(|region| region.id == id);
            choices.mapping = source.mapping.map(|text| Mapping::read(text, has_region)).unwrap_or_default();
            choices.shapes = race.data.face_shapes(sex).iter().filter_map(Shapes::new).collect();
            choices.find_tints(source, head);
        }
        choices
    }

    fn find_colors(&mut self, forms: &Forms) {
        let palettes = self.head.tints.iter().flat_map(|group| &group.choices);
        let colors = palettes.flat_map(|tint| match &tint.look {
            TintFiles::Palette { colors, .. } => colors.as_slice(),
            TintFiles::Mask { .. } | TintFiles::Textures { .. } => &[],
        });
        for link in colors.filter_map(|color| color.color) {
            let Some(form) = forms.get(link).filter(|_| self.colors.iter().all(|known| known.value.0 != link)) else {
                continue;
            };
            let look = match form.data.look {
                ColorLook::Color(color) => color,
                ColorLook::InPalette(_) => [0; 4],
            };
            self.colors.push(Named { value: (link, look), name: title(form.data.title.as_deref()) });
        }
    }

    fn find_hair_colors(&mut self, source: &Source<'_>, head: &Head) {
        let place = |color: Link<ColorForm>| place_in(source.order, color.id);
        for link in &head.hair_colors {
            let Some(color) = source.forms.get(*link) else { continue };
            let is_listed = source.order.is_none() || source.mode == Mode::Hair || place(*link) >= 0;
            let is_offered = color.data.is_playable && is_listed && (source.is_met)(&color.data.conditions);
            if !source.is_for_players || is_offered {
                self.hair_colors.push(Named { value: *link, name: title(color.data.title.as_deref()) });
            }
        }
        if source.order.is_some() {
            self.hair_colors.sort_by_key(|color| place(color.value));
        }
    }

    fn find_usual_parts(&mut self, source: &Source<'_>) {
        let parts = source.race.data.heads.get(source.sex).map(|head| head.parts.as_slice()).unwrap_or_default();
        for link in parts {
            let link = Link::<HeadPart>::new(link.id);
            let Some(part) = source.forms.get(link) else { continue };
            if let Some(usual) = self.usual_parts.get_mut(part.data.kind as usize) {
                usual.get_or_insert(link);
            }
        }
    }

    fn find_parts(&mut self, source: &Source<'_>) {
        for part in &source.forms.head_parts {
            let link = Link::<HeadPart>::new(part.id);
            self.kinds.push((link, part.data.kind));
            if !part.data.extra_parts.is_empty() {
                self.extra_parts.push((link, part.data.extra_parts.iter().copied().flatten().collect()));
            }
            if is_offered(part, source)
                && let Some(parts) = self.parts.get_mut(part.data.kind as usize)
            {
                parts.push(Some(Named { value: link, name: title(part.data.title.as_deref()) }));
            }
        }
        self.parts[Self::BEARD as usize].push(None);
        if source.order.is_some() {
            /// Nothing comes first, also before what is not in the list.
            const NOTHING: i32 = -2;
            let place = |part: &Option<Named<Link<HeadPart>>>| {
                part.as_ref().map_or(NOTHING, |part| place_in(source.order, part.value.id))
            };
            self.parts.iter_mut().for_each(|parts| parts.sort_by_key(place));
        }
    }

    fn find_tints(&mut self, source: &Source<'_>, head: &Head) {
        for (group_place, group) in head.tints.iter().enumerate() {
            // The first tint that can be chosen says what the whole group is.
            let mut choices: Option<(bool, Vec<TintChoice>)> = None;
            for tint in &group.choices {
                let last = if source.mode == Mode::Face { slot::LAST_FOR_SURGEON } else { u16::MAX };
                if !(slot::FIRST_SEEN..=last).contains(&tint.slot) {
                    continue;
                }
                if tint.slot == slot::SKIN_TONE {
                    self.skin = Some(tint.clone());
                    continue;
                }
                let is_brow = tint.slot == slot::BROWS;
                let is_wanted = is_brow || tint.flags & flag::IS_DETAIL != 0;
                if !is_wanted || !(source.is_met)(&tint.conditions) {
                    continue;
                }
                let (_, choices) = choices.get_or_insert((is_brow, Vec::new()));
                choices.extend(with_colors(tint));
            }
            if let Some((is_brow, choices)) = choices {
                let tints = Tints { name: group.title.as_str().into(), group: group_place, choices };
                if is_brow { &mut self.face_parts } else { &mut self.details }.push(tints);
            }
        }
        self.details.sort_by_key(|tints| head.tints[tints.group].place);
    }

    /// The region with a number. Those of men come first, as in the original.
    pub(super) fn region(&self, id: u32) -> Option<&Region> {
        self.regions.iter().find(|region| region.id == id)
    }

    /// The changes of the face that belong to a region.
    pub(super) fn shapes_of(&self, region: u32) -> Option<&Shapes> {
        // Only regions of the own sex have some.
        let region = self.regions[..self.own_regions].iter().rfind(|other| other.id == region)?;
        let name = region.shapes.as_ref().filter(|name| !name.is_empty())?;
        self.shapes.iter().find(|shapes| shapes.name.eq_ignore_ascii_case(name))
    }

    /// The place among the face parts of the tints that belong to a region.
    pub(super) fn face_part_of(&self, region: u32) -> Option<usize> {
        let region = self.regions[..self.own_regions].iter().rfind(|other| other.id == region)?;
        let slot = region.tint_slot?;
        let belongs = |choices: &[TintChoice]| choices.first().is_some_and(|tint| tint.slot == slot);
        let group = self.head.tints.iter().position(|group| belongs(&group.choices))?;
        self.face_parts.iter().position(|part| part.group == group)
    }

    /// The region that a part of the head belongs to, by its kind. At a barber's, there is none.
    pub(super) fn region_of_part(&self, kind: u32) -> Option<u32> {
        let mut regions = self.regions[..self.own_regions].iter().filter(|_| self.has_face);
        regions.rfind(|region| region.part == Some(kind)).map(|region| region.id)
    }

    /// The color that a form is.
    pub(super) fn color(&self, link: Link<ColorForm>) -> Option<&Named<(Link<ColorForm>, [u8; 4])>> {
        self.colors.iter().find(|color| color.value.0 == link)
    }
}

impl Shapes {
    /// The choices of a group, if there is something to change in it.
    fn new(group: &ShapeGroup) -> Option<Self> {
        let choices = group.choices.iter().filter(|choice| choice.is_playable & 1 != 0).map(|choice| Shape {
            id: choice.id,
            title: choice.title.as_str().into(),
            shape: choice.shape.clone(),
            textures: choice.textures,
        });
        let choices: Vec<_> = choices.collect();
        let has_something = !choices.is_empty() || !group.sliders.is_empty();
        has_something.then(|| Self { name: group.name.as_str().into(), choices })
    }
}

/// The regions that the race has, with what the file says about them, and then those that only the file knows. The names
/// of the race win, as they are translated.
fn all_regions(of_race: &[FaceRegion], of_file: &[Region]) -> Vec<Region> {
    let named = |region: &FaceRegion| Region { id: region.id, name: region.title.as_str().into(), ..Region::default() };
    let mut regions: Vec<_> = of_race.iter().map(named).collect();
    for region in of_file {
        match regions.iter_mut().find(|known| known.id == region.id) {
            Some(known) => *known = Region { name: Arc::clone(&known.name), ..region.clone() },
            None => regions.push(region.clone()),
        }
    }
    regions
}

/// The tint without the colors that have no strength. One that has no other colors cannot be chosen.
fn with_colors(tint: &TintChoice) -> Option<TintChoice> {
    let mut tint = tint.clone();
    if let TintFiles::Palette { colors, .. } = &mut tint.look {
        colors.retain(|color| color.strength != 0.0);
        if colors.is_empty() {
            return None;
        }
    }
    Some(tint)
}

/// Whether a head has only one part of a kind: a face, eyes, hair, a beard, eyebrows, teeth and the back of the head.
pub(super) fn is_single(kind: u32) -> bool {
    matches!(kind, 1..=4 | 6 | 8 | 9)
}

/// Whether the player can choose a part of the head.
fn is_offered(part: &Form<HeadPart>, source: &Source<'_>) -> bool {
    /// The bits of parts that men and women have.
    const FOR_SEX: [u8; 2] = [1 << 1, 1 << 2];
    const FOR_PLAYER: u8 = 1;

    let HeadPart { kind, flags, races, conditions, .. } = &part.data;
    let other_sex = FOR_SEX.get(1 - source.sex.min(1)).copied().unwrap_or(0);
    let fits_race = races.is_none_or(|races| {
        source.forms.get(races).is_none_or(|races| place_in(Some(&races.data), source.race.id) >= 0)
    });
    let is_for_players = flags & FOR_PLAYER != 0 && (source.is_met)(conditions);
    is_single(*kind) && fits_race && flags & other_sex == 0 && (!source.is_for_players || is_for_players)
}

/// The place of a form in a list, or -1.
fn place_in(list: Option<&FormList>, form: f4_forms::FormId) -> i32 {
    let same = |other: &Option<Link<Any>>| other.is_some_and(|other| other.id == form);
    let place = list.and_then(|list| list.forms.iter().position(same));
    place.and_then(|place| i32::try_from(place).ok()).unwrap_or(-1)
}

fn title(text: Option<&str>) -> Arc<str> {
    text.unwrap_or_default().into()
}
