//! Changes of the face that a race has, by their numbers and names.

use crate::{
    Forms, Link,
    head::HeadPart,
    race::{FaceRegion, Head, Race, ShapeChoice, ShapeGroup},
};

impl Race {
    /// The change of the face with this number, and its group. Those of men come first, then those of women.
    pub fn face_shape(&self, id: u32) -> Option<(&ShapeGroup, &ShapeChoice)> {
        self.heads.iter().find_map(|head| head.shape(id))
    }
}

impl Head {
    /// The change of the face with this number, and its group.
    pub fn shape(&self, id: u32) -> Option<(&ShapeGroup, &ShapeChoice)> {
        let in_group = |group: &'_ ShapeGroup| group.choices.iter().position(|choice| choice.id == id);
        self.shapes.iter().find_map(|group| Some((group, &group.choices[in_group(group)?])))
    }

    /// The part of the face with this name.
    pub fn region(&self, title: &str) -> Option<&FaceRegion> {
        self.regions.iter().find(|region| region.title.eq_ignore_ascii_case(title))
    }
}

/// The group that has this pair of opposite changes, by its number.
pub fn group_of_slider(groups: &[ShapeGroup], slider: u32) -> Option<&ShapeGroup> {
    groups.iter().find(|group| group.sliders.contains(&slider))
}

/// The names of the two opposite changes with this number.
pub fn slider(sliders: &[(u32, [String; 2])], id: u32) -> Option<&[String; 2]> {
    sliders.iter().find(|(other, _)| *other == id).map(|(_, names)| names)
}

/// The first of some parts of a head that is of this [kind](HeadPart::kind), such as the hair.
pub fn part_of_kind(
    parts: impl IntoIterator<Item = Link<HeadPart>>,
    kind: u32,
    forms: &Forms,
) -> Option<Link<HeadPart>> {
    parts.into_iter().find(|part| forms.get(*part).is_some_and(|part| part.data.kind == kind))
}
