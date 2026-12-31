//! Lists of forms.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Link, record::Field};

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
