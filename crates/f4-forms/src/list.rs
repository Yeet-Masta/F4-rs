//! Lists of forms.

mod contents;
mod idles;
mod needed;
mod packages;
pub mod reactions;
mod spells;

use std::collections::BTreeMap;

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Forms, Link, equipment::Armor, leveled::LeveledItem, record::Field};

/// A list of forms, for scripts, conditions and other forms.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormList {
    /// The name that players see, for the few that have one.
    pub title: Option<String>,
    /// The forms.
    pub forms: Vec<Option<Link<Any>>>,
}

impl FormType for FormList {
    const TAG: Tag = Tag(*b"FLST");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"LNAM" => {
                let form = field.link();
                self.forms.push(form);
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.forms.retain(|form| form.is_some_and(|form| forms.exists(form)));
    }
}

/// What somebody wears.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outfit {
    /// Clothes, and lists from which one piece is chosen.
    pub items: Vec<Option<Link<Any>>>,
}

impl FormType for Outfit {
    const TAG: Tag = Tag(*b"OTFT");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"INAM" {
            self.items = field.links();
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.keep_types(&mut self.items, &[Armor::TAG, LeveledItem::TAG]);
    }
}

/// A form that the game's own code needs. The name of this form says what for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DefaultObject {
    /// The form.
    pub form: Option<Link<Any>>,
}

impl FormType for DefaultObject {
    const TAG: Tag = Tag(*b"DFOB");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DATA" {
            self.form = field.link();
        }
    }
}

/// The forms that the game's own code needs, all in one record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DefaultObjects {
    /// The forms. The four letters say what each one is for; the game ignores those that it does not know.
    pub forms: BTreeMap<[u8; 4], Option<Link<Any>>>,
}

impl FormType for DefaultObjects {
    const TAG: Tag = Tag(*b"DOBJ");

    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DNAM" {
            while field.left() >= 8 {
                let key = field.number().unwrap_or_default();
                let form = field.link();
                if key == [0; 4] {
                    // For the original, the place then says what it is for.
                    field.reject();
                } else {
                    self.forms.insert(key, form);
                }
            }
        }
    }
}

/// A group of references, which only has a name for the game. What else its record says is for the editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReferenceGroup;

impl FormType for ReferenceGroup {
    const TAG: Tag = Tag(*b"RFGP");

    fn read(&mut self, field: &mut Field<'_>) {
        if matches!(&field.tag.0, b"RNAM" | b"NNAM" | b"PNAM") {
            field.skip();
        }
    }
}
