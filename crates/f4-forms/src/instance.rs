//! What an object is with its parts: which parts it has, where they fit, and what they change.
//!
//! An [`Assembly`] says which parts an object has. It is all that differs from one object of a form to another one.
//! [`MadeWeapon`], [`MadeArmor`] and [`MadePerson`] are calculated from it. They borrow from the forms what no part
//! changes, so that one can make them anew whenever they are needed.

mod armor;
mod change;
mod choice;
mod person;
mod weapon;

pub use armor::MadeArmor;
pub use change::{Additions, Block, Labels, Tuned};
pub use choice::{Assembler, PartSettings, Wanted};
pub use person::MadePerson;
pub use weapon::MadeWeapon;

use std::{iter, slice};

use f4_formats::plugin::Tag;

use crate::{
    Form, FormId, FormType, Forms, Link,
    activator::Furniture,
    equipment::{Armor, Weapon},
    keyword::{Keyword, KeywordKind},
    part::Part,
    person::Person,
    template::Template,
};

/// The parts that an object has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assembly {
    /// The place of its template among those of the form. What the template changes counts too.
    pub template: Option<u16>,
    /// The parts. Collections, from which parts were chosen, are among them.
    pub parts: Vec<Attached>,
}

/// A part that an object has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attached {
    /// The part.
    pub part: Link<Part>,
    /// Which of several places with the same label it is at.
    pub index: u8,
    /// How good it is, from 1.
    pub rank: u8,
    /// Whether it changes nothing for now.
    pub is_disabled: bool,
}

/// What a form says about the parts that its objects can have.
#[derive(Clone, Copy, Debug)]
pub struct Buildable<'a> {
    /// The type of the form.
    pub tag: Tag,
    /// Ways to put one together.
    pub templates: &'a [Template],
    /// Labels of the places for parts.
    pub attach_points: &'a [Option<Link<Keyword>>],
}

impl<'a> Buildable<'a> {
    /// What a form says, or nothing if it is of a type without places for parts.
    pub fn find(forms: &'a Forms, id: FormId) -> Option<Self> {
        match forms.type_of(id)? {
            Weapon::TAG => forms.weapons.get(id).map(Self::from),
            Armor::TAG => forms.armor.get(id).map(Self::from),
            Person::TAG => forms.people.get(id).map(Self::from),
            Furniture::TAG => forms.furniture.get(id).map(Self::from),
            _ => None,
        }
    }

    /// A template and those that it adds to, beginning with itself. None comes twice, where the original would never
    /// end.
    fn lineage(&self, template: u16) -> impl Iterator<Item = &'a Template> + use<'a> {
        let templates = self.templates;
        let find = move |place: u16| templates.get(usize::from(place));
        iter::successors(find(template), move |template| find(template.parent?)).take(templates.len())
    }
}

macro_rules! buildable {
    ($($type:ident: $($attach_points:ident).+;)*) => {$(
        impl<'a> From<&'a Form<$type>> for Buildable<'a> {
            fn from(form: &'a Form<$type>) -> Self {
                Self {
                    tag: $type::TAG,
                    templates: &form.templates,
                    attach_points: &form.data.$($attach_points).+,
                }
            }
        }
    )*};
}
buildable! {
    Weapon: equipment.attach_points;
    Armor: equipment.attach_points;
    Person: attach_points;
    Furniture: attach_points;
}

/// Whether a part only stands for others, of which an object has some or one.
fn is_collection(part: &Form<Part>) -> bool {
    /// The flag of the record of such a part.
    const IS_COLLECTION: u32 = 1 << 7;
    part.flags & IS_COLLECTION != 0
}

/// The labels that there are and that are of this kind. The original forgets others when it reads them.
fn labels<'a>(
    labels: &'a [Option<Link<Keyword>>],
    kind: KeywordKind,
    forms: &'a Forms,
) -> impl Iterator<Item = Link<Keyword>> + use<'a> {
    labels.iter().flatten().copied().filter(move |&label| forms.get(label).is_some_and(|label| label.data.kind == kind))
}

/// The label of the places where a part can be attached.
fn point_of(part: &Part, forms: &Forms) -> Option<Link<Keyword>> {
    labels(slice::from_ref(&part.attach_point), KeywordKind::AttachPoint, forms).next()
}

/// The labels of places for parts.
fn points<'a>(points: &'a [Option<Link<Keyword>>], forms: &'a Forms) -> impl Iterator<Item = Link<Keyword>> + use<'a> {
    labels(points, KeywordKind::AttachPoint, forms)
}

impl Assembly {
    /// The parts that there are, with the form of each.
    fn known_parts<'a>(&self, forms: &'a Forms) -> impl Iterator<Item = (&Attached, &'a Form<Part>)> {
        self.parts.iter().filter_map(|attached| Some((attached, forms.get(attached.part)?)))
    }

    /// Whether an object with these parts can have another one.
    ///
    /// It must be of the right type, have a place for the part, which may be taken, and all labels that the part asks
    /// for. `keywords` are those that the object has with its parts.
    pub fn can_have(&self, part: &Part, object: Buildable<'_>, keywords: &[Link<Keyword>], forms: &Forms) -> bool {
        let Some(point) = point_of(part, forms) else { return false };
        let is_free_on = |labels| points(labels, forms).any(|label| label == point);
        part.target.is_none_or(|target| target == object.tag)
            && labels(&part.associations, KeywordKind::ModAssociation, forms).all(|label| keywords.contains(&label))
            && (is_free_on(object.attach_points)
                || self
                    .known_parts(forms)
                    .any(|(attached, part)| !attached.is_disabled && is_free_on(&part.data.attach_points)))
    }

    /// Attaches a part, and says whether it stays on.
    ///
    /// It takes the place of another one with the same label and index. Parts that have no place any more go away.
    pub fn attach(&mut self, new: Attached, object: Buildable<'_>, forms: &Forms) -> bool {
        let Some(part) = forms.get(new.part) else { return false };
        let point = point_of(&part.data, forms);
        self.parts.retain(|old| {
            let is_in_the_way = |old: &Form<Part>| !is_collection(old) && point_of(&old.data, forms) == point;
            old.index != new.index || !forms.get(old.part).is_some_and(is_in_the_way)
        });
        self.parts.push(new);
        self.remove_loose(object, forms);
        self.parts.iter().any(|attached| attached.part == new.part)
    }

    /// Takes off a part that is at one of several places with the same label. Parts that were on it stay until
    /// [`Self::remove_loose`].
    pub fn detach(&mut self, part: Link<Part>, index: u8) {
        if let Some(place) = self.parts.iter().position(|attached| attached.part == part && attached.index == index) {
            self.parts.remove(place);
        }
    }

    /// Takes off all parts that have no place, and gives their number.
    ///
    /// Each place has room for one part. Of places in the same group, only one is used.
    pub fn remove_loose(&mut self, object: Buildable<'_>, forms: &Forms) -> usize {
        let count = self.parts.len();
        while let Some(loose) = self.first_loose(object, forms) {
            self.detach(loose.part, loose.index);
        }
        count - self.parts.len()
    }

    /// The first part that has no place on the object.
    fn first_loose(&self, object: Buildable<'_>, forms: &Forms) -> Option<Attached> {
        let mut free: Vec<_> = points(object.attach_points, forms).collect();
        for (_, part) in self.known_parts(forms) {
            free.extend(points(&part.data.attach_points, forms));
        }
        let mut take = |point| free.iter().position(|free| *free == point).map(|place| free.remove(place));
        let mut parts = self.known_parts(forms).filter(|(_, part)| !is_collection(part));
        parts.find_map(|(attached, part)| {
            let point = point_of(&part.data, forms)?;
            if take(point).is_none() {
                return Some(*attached);
            }
            for other in self.group_of(point, forms) {
                take(other);
            }
            None
        })
    }

    /// The labels of all places in the group of this one. The last part with such a place defines the group.
    fn group_of(&self, point: Link<Keyword>, forms: &Forms) -> Vec<Link<Keyword>> {
        let groups = self.known_parts(forms).filter_map(|(_, part)| {
            let Part { attach_points, attach_point_groups: groups, .. } = &part.data;
            let (_, group) = groups.iter().find(|(label, _)| *label == point)?;
            attach_points.contains(&Some(point)).then_some((groups, *group))
        });
        let Some((groups, group)) = groups.last() else { return Vec::new() };
        groups.iter().filter(|(_, other)| *other == group).map(|(label, _)| *label).collect()
    }
}
