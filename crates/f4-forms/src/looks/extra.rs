//! The color of hair and beard, and changes of the parts of a head.

use super::HeadParts;
use crate::{
    Any, Forms, Link,
    color::ColorForm,
    head::HeadPart,
    material::TextureSet,
    person::{Person, PersonStats},
    race::Head,
};

impl Person {
    /// The color of the hair: their own, or else that of their race.
    pub fn hair_color(&self, forms: &Forms) -> Option<Link<ColorForm>> {
        let sex = usize::from(self.stats.flags & PersonStats::IS_FEMALE != 0);
        let own = self.looks.hair_color.filter(|&color| forms.get(color).is_some());
        own.or_else(|| forms.get(self.race?)?.data.heads[sex].hair_color)
    }

    /// The color of the beard, or else that of the hair.
    pub fn beard_color(&self, forms: &Forms) -> Option<Link<ColorForm>> {
        let own = self.looks.beard_color.filter(|&color| forms.get(color).is_some());
        own.or_else(|| self.hair_color(forms))
    }

    /// Takes the first part of a [kind](HeadPart::kind) off the head, such as the beard, with the parts that come with
    /// it. All others get the parts that come with them, and none is there twice.
    pub fn remove_head_part(&mut self, kind: u32, forms: &Forms) {
        let own = &self.looks.head_parts;
        let removed = own.iter().flatten().find_map(|&part| {
            let form = forms.get(part)?;
            (form.data.kind == kind).then_some((part, &form.data.extra_parts))
        });
        let goes = |part| removed.is_some_and(|(first, extra)| part == first || extra.contains(&Some(part)));
        let mut parts = HeadParts::default();
        for &part in own.iter().flatten().filter(|part| !goes(**part)) {
            parts.add(part, forms);
        }
        self.looks.head_parts = parts.parts;
    }
}

impl Head {
    /// Gives all heads of a race a part if nothing else is said. Of hair, eyes and the like there is one, so the part
    /// takes the place of another one of its kind. Says whether it was not there yet.
    pub fn add_part(&mut self, part: Link<HeadPart>, forms: &Forms) -> bool {
        let kind_of = |part: Link<Any>| forms.head_parts.get(part.id).map(|part| part.data.kind);
        let part = Link::<Any>::new(part.id);
        let kind = kind_of(part);
        if kind.is_some_and(HeadPart::is_single)
            && let Some(other) = self.parts.iter().position(|&other| kind_of(other) == kind)
        {
            self.parts.remove(other);
        }
        let is_new = !self.parts.contains(&part);
        if is_new {
            self.parts.push(part);
        }
        is_new
    }

    /// Puts a part in the place of another one, or behind all if there are not so many.
    pub fn set_part(&mut self, place: usize, part: Link<HeadPart>) {
        set_or_push(&mut self.parts, place, Link::new(part.id));
    }

    /// Takes a part away that all heads of a race have if nothing else is said.
    pub fn remove_part(&mut self, part: Link<HeadPart>) {
        if let Some(place) = self.parts.iter().position(|other| other.id == part.id) {
            self.parts.remove(place);
        }
    }

    /// Puts textures of the face in the place of others, or behind all if there are not so many.
    pub fn set_face(&mut self, place: usize, textures: Link<TextureSet>) {
        set_or_push(&mut self.faces, place, textures);
    }
}

fn set_or_push<T>(list: &mut Vec<T>, place: usize, item: T) {
    match list.get_mut(place) {
        Some(old) => *old = item,
        None => list.push(item),
    }
}
