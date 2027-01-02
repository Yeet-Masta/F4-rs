//! What the movie asks about: the regions of faces, and lists of what one can choose.

use std::sync::Arc;

use super::{Axis, Choices, Editor};
use crate::{
    movie::{Movie, Object, Value},
    objects,
};

/// Something that people can have one of, by the numbers of the movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Feature {
    Hair,
    HairColor,
    Beard,
    Eyes,
    Details,
    /// The skin. Where the movie only asks for numbers, it can also be the eyes.
    Skin,
    /// What belongs to a region.
    Shapes,
}

impl Feature {
    pub fn from_number(number: i32) -> Option<Self> {
        const ALL: [Feature; 7] = [
            Feature::Hair,
            Feature::HairColor,
            Feature::Beard,
            Feature::Eyes,
            Feature::Details,
            Feature::Skin,
            Feature::Shapes,
        ];
        ALL.get(usize::try_from(number).ok()?).copied()
    }
}

/// The number that the movie has for no place, no region and no group.
pub(super) const NONE: u32 = u32::MAX;

/// A place as the movie knows it.
pub(super) fn number_of(place: Option<usize>) -> u32 {
    place.and_then(|place| u32::try_from(place).ok()).unwrap_or(NONE)
}

/// How many there are, for the movie.
pub(super) fn count_of(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(NONE)
}

impl Editor {
    /// How many there are of something. `group` is that of details, or [`NONE`] for the number of groups.
    pub(super) fn count(&self, feature: Feature, group: u32) -> Option<u32> {
        let parts = |kind: u32| self.choices.parts[kind as usize].len();
        let count = match feature {
            Feature::Hair => parts(Choices::HAIR),
            Feature::HairColor => self.choices.hair_colors.len(),
            Feature::Beard => parts(Choices::BEARD),
            Feature::Eyes => parts(Choices::EYES),
            Feature::Details if group == NONE => self.details().len(),
            Feature::Details => self.details().get(group as usize).map_or(0, |group| group.choices.len()),
            Feature::Skin => self.skin_names().len(),
            Feature::Shapes => return None,
        };
        Some(count_of(count))
    }

    /// The place of what somebody has.
    pub(super) fn chosen(&self, feature: Feature) -> Option<u32> {
        let place = match feature {
            Feature::Hair => self.part(Choices::HAIR),
            Feature::HairColor => {
                let last = count_of(self.choices.hair_colors.len()).wrapping_sub(1);
                return Some(number_of(self.hair_color()).min(last));
            }
            Feature::Beard => self.part(Choices::BEARD),
            Feature::Eyes => self.part(Choices::EYES),
            Feature::Skin => self.skin(),
            Feature::Details | Feature::Shapes => return None,
        };
        Some(number_of(place))
    }

    /// The name of a group of details.
    pub(super) fn group_name(&self, group: u32) -> Option<Arc<str>> {
        self.details().get(group as usize).map(|group| Arc::clone(&group.name))
    }

    /// The names of all there is of something, and the place of what somebody has. `within` is a group of details or a
    /// region.
    fn names(&self, feature: Feature, within: u32) -> (Vec<Arc<str>>, Option<usize>) {
        let parts = |kind: u32| {
            let names = self.choices.parts[kind as usize].iter();
            let names = names.map(|part| part.as_ref().map_or_else(|| "$None".into(), |part| Arc::clone(&part.name)));
            (names.collect(), self.part(kind))
        };
        match feature {
            Feature::Hair => parts(Choices::HAIR),
            Feature::HairColor => {
                let names = self.choices.hair_colors.iter().map(|color| Arc::clone(&color.name));
                (names.collect(), self.hair_color())
            }
            Feature::Beard => parts(Choices::BEARD),
            Feature::Eyes => parts(Choices::EYES),
            Feature::Details if within == NONE => {
                (self.details().iter().map(|group| Arc::clone(&group.name)).collect(), None)
            }
            Feature::Details => {
                let details = self.details().get(within as usize).map(|group| group.choices.as_slice());
                (details.unwrap_or_default().iter().map(|detail| detail.title.as_str().into()).collect(), None)
            }
            Feature::Skin => (self.skin_names(), self.skin()),
            Feature::Shapes if within == NONE => (Vec::new(), None),
            Feature::Shapes if self.choices.shapes_of(within).is_some() => {
                (self.shape_names(within).collect(), Some(self.chosen_shape(within).0))
            }
            Feature::Shapes => {
                let Some(part) = self.choices.face_part_of(within) else { return (Vec::new(), None) };
                let choices = &self.choices.face_parts[part].choices;
                let names = choices.iter().map(|tint| tint.title.as_str().into()).collect();
                (names, self.chosen_face_part(part))
            }
        }
    }

    /// Fills a list of the movie with names, and says which one somebody has.
    pub(super) fn fill_list(&self, list: &Object, feature: Feature, within: u32, movie: &mut dyn Movie) -> u32 {
        objects::clear(movie, list);
        let (names, chosen) = self.names(feature, within);
        let is_group = feature == Feature::Details && within != NONE;
        for (place, name) in names.into_iter().enumerate() {
            let is_there = if is_group {
                self.detail_strength(within as usize, place, false) > 0.0
            } else {
                chosen == Some(place)
            };
            let Value::Object(entry) = movie.create_object(None) else { break };
            movie.set_member(&entry, "text", name.into());
            movie.set_member(&entry, "applied", is_there.into());
            objects::push(movie, list, entry.into());
        }
        number_of(chosen)
    }

    /// The regions of the face as the movie wants them.
    pub(super) fn regions(&self, movie: &mut dyn Movie) -> Value {
        let list = movie.create_array(&[]);
        let Some(regions) = list.object() else { return list };
        for region in &self.choices.regions[..self.choices.own_regions] {
            let Value::Object(entry) = movie.create_object(None) else { break };
            movie.set_member(&entry, "name", Arc::clone(&region.name).into());
            movie.set_member(&entry, "regionID", region.id.into());
            movie.set_member(&entry, "banterFlavor", self.choices.mapping.remark(region.id).into());
            let axes = self.axes(region.id, movie);
            movie.set_member(&entry, "axisArray", axes);
            for (name, value) in self.shapes_for_movie(region.id) {
                movie.set_member(&entry, name, value);
            }
            if let Some(part) = region.part {
                movie.set_member(&entry, "headPart", part.into());
            }
            objects::push(movie, regions, entry.into());
        }
        list
    }

    /// What can be changed in a region by moving something. An axis that changes nothing has no members.
    fn axes(&self, region: u32, movie: &mut dyn Movie) -> Value {
        /// The axes of the movie, each with those of the face that it can stand for. Without any, it is the last one.
        const SHOWN: [(Axis, &[Axis]); 5] = [
            (Axis::MoveX, &[Axis::MoveX]),
            (Axis::MoveY, &[Axis::MoveY]),
            (Axis::MoveZ, &[Axis::MoveZ]),
            (Axis::TurnX, &[Axis::TurnX, Axis::TurnY, Axis::TurnZ]),
            (Axis::SizeX, &[Axis::SizeX, Axis::SizeY, Axis::SizeZ]),
        ];
        let list = movie.create_array(&[]);
        let Some(axes) = list.object() else { return list };
        for (shown, candidates) in SHOWN {
            let Value::Object(entry) = movie.create_object(None) else { break };
            let movable = candidates.iter().copied().find(|axis| self.can_change(region, *axis));
            let axis = movable.or(candidates.last().copied()).unwrap_or(shown);
            let has_slider = self.has_slider(region, shown);
            let mut members = Vec::new();
            if movable.is_some() || has_slider {
                members.push(("buttonMapping", Value::Unsigned(shown as u32)));
                members.push(("axisIndex", Value::Unsigned(axis as u32)));
            }
            if has_slider {
                members.push(("isSlider", true.into()));
                members.push(("axisSliderValue", self.slider_amount(region, axis).into()));
            }
            if movable.is_some() {
                members.push(("isScalingAxis", true.into()));
                members.push(("axisScalingValue", self.region(region, axis).into()));
            }
            for (name, value) in members {
                movie.set_member(&entry, name, value);
            }
            objects::push(movie, axes, entry.into());
        }
        list
    }

    /// What can be chosen for a region.
    fn shapes_for_movie(&self, region: u32) -> Vec<(&'static str, Value)> {
        /// What the movie takes for something that is there or not.
        const ALL_OR_NOTHING: f32 = -1.0;

        if let Some(shapes) = self.choices.shapes_of(region) {
            let (place, amount) = self.chosen_shape(region);
            return vec![
                ("presetCount", count_of(shapes.choices.len()).into()),
                ("presetIndex", count_of(place).into()),
                ("presetIntensity", if place == 0 { ALL_OR_NOTHING } else { amount }.into()),
                ("presetsSupportIntensity", true.into()),
                ("associatedPresetGroup", Arc::clone(&shapes.name).into()),
            ];
        }
        let part = self.choices.face_part_of(region).map(|part| &self.choices.face_parts[part]);
        part.map_or_else(Vec::new, |part| {
            vec![
                ("presetCount", count_of(part.choices.len()).into()),
                ("presetIntensity", ALL_OR_NOTHING.into()),
                ("associatedPresetGroup", Arc::clone(&part.name).into()),
            ]
        })
    }
}
