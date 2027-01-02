//! Changes somebody's looks, one thing at a time.

use std::{cmp::Ordering, sync::Arc};

use bitflags::bitflags;
use f4_forms::{
    Link,
    head::HeadPart,
    person::{BoneShape, Looks, Tint},
    race::TintChoice,
};

use super::{
    axes::Axis,
    choices::{Choices, Shape, Tints, slot},
    tints::{self, Color},
};

/// What of somebody has to be made anew to show their looks.
#[derive(Clone, Debug, PartialEq)]
pub enum Redraw {
    /// Everything: the head has other parts, or another shape.
    Everything,
    /// The bones of the face are at other places. If they cannot be moved now, [`Everything`](Self::Everything) has to
    /// be made anew.
    Bones,
    /// The body is thinner or larger.
    Body,
    /// The head is the same, but for these changes of its shape: the name of each in the model, and how much more of it
    /// there is than before.
    Shapes(Vec<(String, f32)>),
    /// The textures of the face are mixed anew.
    Textures,
    /// Only one part of the head is another one, such as the eyes.
    Part {
        /// The one that goes.
        before: Option<Link<HeadPart>>,
        /// The one in its place.
        now: Option<Link<HeadPart>>,
    },
}

bitflags! {
    /// What is not as it is shown.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(super) struct Old: u8 {
        const TEXTURES = 1;
        const BONES = 1 << 1;
        const BODY = 1 << 2;
        const SHAPES = 1 << 3;
        const EVERYTHING = 1 << 4;
    }
}

/// Somebody whose looks are changed.
///
/// What has places here, such as colors, counts from 0. A place that does not exist changes nothing.
#[derive(Clone, Debug)]
pub struct Editor {
    /// What there is to choose from.
    pub choices: Choices,
    /// How they look now.
    pub looks: Looks,
    /// Whether it is the player.
    is_player: bool,
    pub(super) old: Old,
    /// How much more there is of changes of the face than what is shown.
    deltas: Vec<(String, f32)>,
    /// Other eyes that are not shown yet.
    eyes: Vec<Redraw>,
    /// A detail that is only tried out, by its place in its group.
    tried: Option<usize>,
    /// The number of the finished person whose looks were taken over last.
    pub(super) preset: u32,
}

impl Editor {
    /// Begins with these looks.
    pub fn new(choices: Choices, looks: Looks, is_player: bool) -> Self {
        let (old, deltas, eyes) = (Old::empty(), Vec::new(), Vec::new());
        Self { choices, looks, is_player, old, deltas, eyes, tried: None, preset: 0 }
    }

    /// Takes what has to be made anew. While the head is `loading`, textures have to wait.
    ///
    /// `can_move_bones` says whether the head has bones that can be moved.
    pub fn take_redraws(&mut self, can_move_bones: bool, is_loading: bool) -> Vec<Redraw> {
        let mut old = std::mem::take(&mut self.old);
        if old.contains(Old::BONES | Old::BODY) {
            old |= Old::EVERYTHING;
        }
        let mut redraws = std::mem::take(&mut self.eyes);
        if old.contains(Old::EVERYTHING) || old.contains(Old::BONES) && !can_move_bones {
            redraws.push(Redraw::Everything);
            self.deltas.clear();
            return redraws;
        }
        if old.contains(Old::BONES) {
            redraws.push(Redraw::Bones);
        } else if old.contains(Old::BODY) {
            redraws.push(Redraw::Body);
            self.deltas.clear();
            return redraws;
        } else if old.contains(Old::SHAPES) {
            redraws.push(Redraw::Shapes(std::mem::take(&mut self.deltas)));
        }
        if old.contains(Old::TEXTURES) {
            if is_loading {
                self.old = Old::TEXTURES;
            } else {
                redraws.push(Redraw::Textures);
            }
        }
        redraws
    }

    /// Takes over the looks of somebody else, such as one of [`Choices::presets`]. Their size stays.
    pub fn copy(&mut self, other: &Looks) {
        let before = std::mem::replace(&mut self.looks, other.clone());
        self.looks.height = before.height;
        self.looks.face_bones_factor = before.face_bones_factor;
        self.looks.face_of = before.face_of;
        self.old |= Old::EVERYTHING;
    }
}

/// Body and hair.
impl Editor {
    /// Changes how thin, muscular and large somebody is.
    pub fn set_weight(&mut self, weight: [f32; 3]) {
        self.looks.weight = weight;
        self.old |= Old::BODY;
    }

    /// The place of the color of the hair.
    pub fn hair_color(&self) -> Option<usize> {
        let color = self.looks.hair_color.or(self.choices.usual_hair_color)?;
        self.choices.hair_colors.iter().position(|other| other.value == color)
    }

    /// Changes the color of the hair.
    pub fn set_hair_color(&mut self, place: usize) {
        if let Some(color) = self.choices.hair_colors.get(place) {
            self.looks.hair_color = Some(color.value);
            self.old |= Old::EVERYTHING;
        }
    }

    /// The part of the head of a kind that somebody has on their own.
    fn own_part(&self, kind: u32) -> Option<Link<HeadPart>> {
        self.looks.head_parts.iter().flatten().copied().find(|part| self.kind_of(*part) == Some(kind))
    }

    fn kind_of(&self, part: Link<HeadPart>) -> Option<u32> {
        self.choices.kinds.iter().find(|(other, _)| *other == part).map(|(_, kind)| *kind)
    }

    fn extra_parts(&self, part: Link<HeadPart>) -> Vec<Link<HeadPart>> {
        let extras = self.choices.extra_parts.iter().find(|(other, _)| *other == part);
        extras.map_or_else(Vec::new, |(_, extras)| extras.clone())
    }

    /// The place of the part of a kind, such as the hair. Somebody without a beard has the one that is none.
    pub fn part(&self, kind: u32) -> Option<usize> {
        let own = self.own_part(kind);
        let parts = self.choices.parts.get(kind as usize)?;
        parts.iter().position(|part| part.as_ref().map(|part| part.value) == own)
    }

    /// Changes the part of a kind. For a place that does not exist, it is the usual one of the race.
    pub fn set_part(&mut self, kind: u32, place: usize) {
        let before = self.own_part(kind);
        if let Some(part) = before {
            self.remove_part(part);
        }
        let chosen = self.choices.parts.get(kind as usize).and_then(|parts| parts.get(place)).cloned().flatten();
        let usual = self.choices.usual_parts.get(kind as usize).copied().flatten();
        let now = chosen.map(|part| part.value).or(usual);
        if let Some(part) = now {
            self.add_part(part);
        }
        if before != now && kind == Choices::EYES {
            self.eyes.push(Redraw::Part { before, now });
        } else if before != now {
            self.old |= Old::EVERYTHING;
        }
    }

    fn remove_part(&mut self, part: Link<HeadPart>) {
        for extra in self.extra_parts(part) {
            self.remove_part(extra);
        }
        self.looks.head_parts.retain(|other| *other != Some(part));
    }

    /// Puts a part before the others, and the parts that come with it. It takes the place of others that are the same, if
    /// a head has only one of them.
    fn add_part(&mut self, part: Link<HeadPart>) {
        for extra in self.extra_parts(part) {
            self.add_part(extra);
        }
        let kind = self.kind_of(part);
        let is_single = matches!(kind, Some(1..=4 | 6 | 8 | 9));
        let mut parts = std::mem::take(&mut self.looks.head_parts);
        parts.retain(|other| !is_single || other.and_then(|other| self.kind_of(other)) != kind);
        parts.insert(0, Some(part));
        self.looks.head_parts = parts;
    }
}

/// The shape of the face.
impl Editor {
    /// How a region is now.
    pub(super) fn bones(&self, region: u32) -> BoneShape {
        let own = self.looks.face_bones.iter().find(|(id, _)| *id == region).map(|(_, bones)| *bones);
        own.or_else(|| self.choices.region(region).map(|region| region.usual)).unwrap_or_default()
    }

    /// Changes a region. What is as usual is not kept.
    pub(super) fn set_bones(&mut self, region: u32, bones: BoneShape) {
        let Some(usual) = self.choices.region(region).map(|region| region.usual) else { return };
        let bones_of_face = &mut self.looks.face_bones;
        let numbers = |bones: &BoneShape| [bones.position, bones.rotation, bones.scale];
        let (now, before) = (numbers(&bones), numbers(&usual));
        // What is no number counts as usual, so that it does not stay in a face.
        let is_other = |(now, before): (&f32, &f32)| now.partial_cmp(before).is_some_and(Ordering::is_ne);
        if !now.as_flattened().iter().zip(before.as_flattened()).any(is_other) {
            bones_of_face.retain(|(id, _)| *id != region);
        } else if let Some((_, old)) = bones_of_face.iter_mut().find(|(id, _)| *id == region) {
            *old = bones;
        } else {
            bones_of_face.push((region, bones));
        }
    }

    /// How far a region is changed along an axis of the movie.
    pub fn region(&self, region: u32, axis: Axis) -> f32 {
        if self.choices.region(region).is_none() {
            return 0.0;
        }
        let shown = self.choices.mapping.region_axis(region, axis);
        let amount = shown.axis.amount(&self.bones(region));
        if shown.is_reversed { -amount } else { amount }
    }

    /// Changes a region along an axis of the movie.
    pub fn set_region(&mut self, region: u32, axis: Axis, amount: f32) {
        if self.choices.region(region).is_none() {
            return;
        }
        let shown = self.choices.mapping.region_axis(region, axis);
        let mut bones = self.bones(region);
        shown.axis.set_amount(&mut bones, if shown.is_reversed { -amount } else { amount });
        self.set_bones(region, bones);
        self.old |= Old::BONES;
    }

    /// Whether a region can be changed along an axis of the movie.
    pub fn can_change(&self, region: u32, axis: Axis) -> bool {
        let axes = self.choices.region(region).map_or(0, |region| region.axes);
        axes & self.choices.mapping.region_axis(region, axis).axis.bit() != 0
    }

    /// Whether a region has a pair of changes for an axis of the movie.
    pub fn has_slider(&self, region: u32, axis: Axis) -> bool {
        self.slider(region, axis).is_some()
    }

    /// The pair of changes of a region for an axis, and whether it is shown the other way round.
    fn slider(&self, region: u32, axis: Axis) -> Option<(u32, bool)> {
        let sliders = &self.choices.region(region)?.sliders;
        sliders.iter().find_map(|id| {
            let shown = self.choices.mapping.slider_axis(*id).filter(|shown| shown.axis == axis)?;
            Some((*id, shown.is_reversed))
        })
    }

    /// How much there is of a change of the face.
    fn shape(&self, id: u32) -> f32 {
        self.looks.face_shapes.iter().find(|(other, _)| *other == id).map_or(0.0, |(_, amount)| *amount)
    }

    fn set_shape(&mut self, id: u32, amount: f32) {
        let shapes = &mut self.looks.face_shapes;
        if amount == 0.0 {
            shapes.retain(|(other, _)| *other != id);
        } else if let Some((_, old)) = shapes.iter_mut().find(|(other, _)| *other == id) {
            *old = amount;
        } else {
            shapes.push((id, amount));
        }
    }

    /// How much there is of a pair of changes, from -1 for all of the first to 1 for all of the second.
    pub fn slider_amount(&self, region: u32, axis: Axis) -> f32 {
        let Some((id, is_reversed)) = self.slider(region, axis) else { return 0.0 };
        let amount = self.shape(id);
        if is_reversed { -amount } else { amount }
    }

    /// Changes how much there is of a pair of changes.
    pub fn set_slider(&mut self, region: u32, axis: Axis, amount: f32) {
        let Some((id, is_reversed)) = self.slider(region, axis) else { return };
        let (before, now) = (self.shape(id), if is_reversed { -amount } else { amount });
        if before == now {
            return;
        }
        let Some([first, second]) = self.choices.sliders.iter().find(|(other, _)| *other == id).map(|(_, names)| names)
        else {
            return;
        };
        for (name, sign) in [(first.clone(), -1.0), (second.clone(), 1.0)] {
            let part = |amount: f32| (amount * sign).max(0.0);
            let delta = part(now) - part(before);
            if delta != 0.0 {
                // As in the original, this is not added to what was not shown yet.
                self.set_delta(name, |_| delta);
            }
        }
        self.set_shape(id, now);
        self.old |= Old::SHAPES;
    }

    fn set_delta(&mut self, name: String, change: impl FnOnce(f32) -> f32) {
        match self.deltas.iter_mut().find(|(other, _)| other.eq_ignore_ascii_case(&name)) {
            Some((_, delta)) => *delta = change(*delta),
            None => self.deltas.push((name, change(0.0))),
        }
    }

    /// The changes of a region of which one is chosen.
    fn shapes(&self, region: u32) -> &[Shape] {
        self.choices.shapes_of(region).map(|shapes| shapes.choices.as_slice()).unwrap_or_default()
    }

    /// Which change of a region is chosen, and how much of it there is. It is the first one if there is none.
    pub fn chosen_shape(&self, region: u32) -> (usize, f32) {
        let amounts = self.shapes(region).iter().map(|shape| self.shape(shape.id)).enumerate();
        amounts.into_iter().find(|(_, amount)| *amount != 0.0).unwrap_or((0, 0.0))
    }

    /// Chooses a change of a region, or how much of it there is.
    pub fn choose_shape(&mut self, region: u32, place: usize, amount: f32) {
        let Some(new) = self.shapes(region).get(place).cloned() else { return };
        let (active, before) = self.chosen_shape(region);
        let old = self.shapes(region)[active].clone();
        if place == active {
            // The first one is none.
            if place == 0 || amount == before {
                return;
            }
            self.set_delta(new.shape, |delta| delta + (amount - before));
            self.set_shape(new.id, amount);
            self.old |= Old::SHAPES | Old::TEXTURES;
            return;
        }
        self.set_delta(old.shape, |delta| delta - before);
        self.set_shape(old.id, 0.0);
        self.set_delta(new.shape, |delta| delta + amount);
        self.set_shape(new.id, amount);
        self.old |= Old::SHAPES;
        self.old.set(Old::TEXTURES, old.textures != new.textures);
    }

    /// The names of the changes of a region, in their order.
    pub fn shape_names(&self, region: u32) -> impl Iterator<Item = Arc<str>> {
        self.shapes(region).iter().map(|shape| Arc::clone(&shape.title))
    }
}

/// The colors and tints of the face.
impl Editor {
    fn tint(&self, id: u16) -> Option<&Tint> {
        self.looks.tints.iter().find(|tint| tint.id == id)
    }

    fn set_tint(&mut self, id: u16, strength: f32, color: Option<Color>) {
        self.choices.set_tint(&mut self.looks.tints, id, strength, color);
    }

    /// The names of the colors of the skin.
    pub fn skin_names(&self) -> Vec<Arc<str>> {
        let Some(f4_forms::race::TintFiles::Palette { colors, .. }) = self.choices.skin.as_ref().map(|skin| &skin.look)
        else {
            return Vec::new();
        };
        let name = |link| self.choices.color(link).map(|color| Arc::clone(&color.name)).unwrap_or_default();
        colors.iter().map(|color| color.color.map(name).unwrap_or_default()).collect()
    }

    /// The place of the color of the skin.
    pub fn skin(&self) -> Option<usize> {
        let skin = self.choices.skin.as_ref()?;
        match self.tint(skin.id) {
            None => tints::first_place(skin),
            Some(tint) => {
                let color = tints::color(tint)?;
                self.choices.colors_of(skin)?.position(|(other, ..)| other == Some(color))
            }
        }
    }

    /// Changes the color of the skin.
    pub fn set_skin(&mut self, place: usize) {
        let Some(skin) = &self.choices.skin else { return };
        let Some((color, ..)) = self.choices.colors_of(skin).and_then(|mut colors| colors.nth(place)) else { return };
        let id = skin.id;
        let strength = self.tint(id).map_or(1.0, tints::strength);
        self.set_tint(id, strength, Some(color.unwrap_or_default()));
        self.old |= Old::TEXTURES;
    }

    fn face_part(&self, part: usize, place: usize) -> Option<&TintChoice> {
        self.choices.face_parts.get(part)?.choices.get(place)
    }

    /// Which tint of a face part is chosen, such as the brows.
    pub fn chosen_face_part(&self, part: usize) -> Option<usize> {
        let choices = &self.choices.face_parts.get(part)?.choices;
        let is_on = |tint: &TintChoice| self.tint(tint.id).is_some_and(|tint| tint.strength > 0);
        choices.iter().position(is_on).or_else(|| choices.iter().rposition(|tint| tints::usual_strength(tint) > 0.0))
    }

    /// How strong a tint of a face part is.
    pub fn face_part_strength(&self, part: usize, place: usize) -> f32 {
        let Some(tint) = self.face_part(part, place) else { return 0.0 };
        self.tint(tint.id).map_or_else(|| tints::usual_strength(tint), tints::strength)
    }

    /// Changes how strong a tint of a face part is.
    pub fn set_face_part(&mut self, part: usize, place: usize, strength: f32) {
        let Some(tint) = self.face_part(part, place) else { return };
        let has_colors = self.choices.colors_of(tint).is_some() && strength > 0.0;
        let color = has_colors
            .then(|| self.tint(tint.id).and_then(tints::color).unwrap_or_else(|| self.choices.first_color(tint)));
        self.set_tint(tint.id, strength, color);
        self.old |= Old::TEXTURES;
    }

    /// The groups of details, such as scars.
    pub(super) fn details(&self) -> &[Tints] {
        &self.choices.details
    }

    fn detail(&self, group: usize, place: usize) -> Option<&TintChoice> {
        self.choices.details.get(group)?.choices.get(place)
    }

    /// How strong a detail is, or -1 if it is there and cannot be stronger. One that is only tried out counts only if it
    /// is asked for.
    pub fn detail_strength(&self, group: usize, place: usize, with_tried: bool) -> f32 {
        let is_left_out = !with_tried && self.tried == Some(place);
        let Some(detail) = self.detail(group, place).filter(|_| !is_left_out) else { return 0.0 };
        match self.tint(detail.id) {
            Some(_) if detail.flags & super::choices::flag::IS_ALL_OR_NOTHING != 0 => -1.0,
            Some(tint) => tints::strength(tint),
            None => self.choices.usual_strength(detail.id),
        }
    }

    /// Changes how strong a detail is. One that has colors gets the strength of its color, unless that has none.
    ///
    /// If it `is_tried` only, it goes when the next one is tried.
    pub fn set_detail(&mut self, group: usize, place: usize, strength: f32, is_tried: bool) {
        let Some(detail) = self.detail(group, place).cloned() else { return };
        if strength > 0.0 {
            if self.tried == Some(place) {
                self.tried = None;
            }
            if is_tried && let Some(before) = self.tried.take() {
                self.remove_detail(group, before);
            }
        }

        let (mut strength, mut color) = (strength, None);
        if strength > 0.0
            && let Some(mut colors) = self.choices.colors_of(&detail)
        {
            let chosen = self.detail_color(group, place).and_then(|place| colors.nth(place));
            let (chosen, usual) = match chosen {
                Some((color, strength, _)) => (color.unwrap_or_default(), strength),
                None => (self.choices.first_color(&detail), tints::usual_strength(&detail)),
            };
            color = Some(chosen);
            if usual > 0.0 {
                strength = usual;
            }
        }
        self.set_tint(detail.id, strength, color);
        if is_tried {
            self.tried = Some(place);
        }
        self.old |= Old::TEXTURES;
    }

    fn remove_detail(&mut self, group: usize, place: usize) {
        if let Some(id) = self.detail(group, place).map(|detail| detail.id) {
            self.set_tint(id, 0.0, None);
        }
    }

    /// How many colors a detail can have.
    pub fn detail_colors(&self, group: usize, place: usize) -> usize {
        let detail = self.detail(group, place).filter(|detail| has_own_color(detail));
        detail.and_then(|detail| self.choices.colors_of(detail)).map_or(0, |colors| colors.len())
    }

    /// The place of the color of a detail.
    pub fn detail_color(&self, group: usize, place: usize) -> Option<usize> {
        let detail = self.detail(group, place).filter(|detail| has_own_color(detail))?;
        let mut colors = self.choices.colors_of(detail)?;
        let usual =
            || (self.is_player && tints::usual_strength(detail) > 0.0).then(|| self.choices.first_color(detail));
        let color = self.tint(detail.id).map_or_else(usual, tints::color);
        let found = color.and_then(|color| colors.position(|(other, ..)| other == Some(color)));
        found.or_else(|| {
            let mut numbers = self.choices.colors_of(detail)?.map(|(.., id)| id);
            let usual = numbers.nth(tints::first_place(detail)?)?;
            self.choices.colors_of(detail)?.position(|(.., id)| id == usual)
        })
    }

    /// Changes the color of a detail such as make-up, which gets the strength of the color.
    pub fn set_detail_color(&mut self, group: usize, place: usize, color: usize) {
        let Some(detail) = self.detail(group, place).filter(|detail| has_own_color(detail)) else { return };
        let Some((color, strength, _)) = self.choices.colors_of(detail).and_then(|mut colors| colors.nth(color)) else {
            return;
        };
        self.set_tint(detail.id, strength, Some(color.unwrap_or_default()));
        self.old |= Old::TEXTURES;
    }

    /// Takes all details off the face.
    pub fn clear_details(&mut self) {
        let ids: Vec<_> = self.details().iter().flat_map(|group| &group.choices).map(|detail| detail.id).collect();
        for id in ids {
            self.set_tint(id, 0.0, None);
        }
        self.old |= Old::TEXTURES;
    }

    /// Takes off the detail of a group that is only tried out.
    pub fn end_trial(&mut self, group: usize) {
        if let Some(place) = self.tried.take()
            && self.detail(group, place).is_some()
        {
            self.remove_detail(group, place);
            self.old |= Old::TEXTURES;
        }
    }

    /// Whether there is any detail on the face.
    pub fn has_details(&self) -> bool {
        let mut details = self.details().iter().flat_map(|group| &group.choices);
        details.any(|detail| self.tint(detail.id).is_some_and(|tint| tint.strength > 0))
    }
}

impl Choices {
    /// How strong the race's tint with a number is on a face that does not say anything about it.
    fn usual_strength(&self, id: u16) -> f32 {
        let all = self.head.tints.iter().flat_map(|group| &group.choices);
        all.into_iter().find(|tint| tint.id == id).map_or(0.0, tints::usual_strength)
    }
}

/// Whether the player can choose the color of a detail. Others, such as dirt, keep the one that they have.
fn has_own_color(detail: &TintChoice) -> bool {
    matches!(detail.slot, slot::FIRST_SEEN..=slot::PAINT | slot::LOWER_CHEEKS)
}
