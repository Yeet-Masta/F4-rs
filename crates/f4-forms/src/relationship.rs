//! What people are to each other.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Forms, Link, person::Person, record::Field};

/// What two people are to each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Relationship {
    /// The two people. The association may give the first another role than the second, such as parent and child.
    pub people: [Option<Link<Any>>; 2],
    /// The kind of family or other bond.
    pub association: Option<Link<Association>>,
    /// How well they like each other. A lower number is better.
    pub level: u32,
    /// Whether others do not know about it.
    pub is_secret: bool,
}

impl Default for Relationship {
    fn default() -> Self {
        Self { people: [None; 2], association: None, level: 3, is_secret: false }
    }
}

impl FormType for Relationship {
    const TAG: Tag = Tag(*b"RELA");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DATA" {
            self.people = [field.link(), field.link()];
            let packed: u32 = field.number().unwrap_or(0);
            self.level = packed & 0x7fff_ffff;
            self.is_secret = packed >> 31 != 0;
            self.association = field.link();
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.people.iter_mut().for_each(|person| forms.only(person, &[Person::TAG]));
    }
}

/// A kind of bond, such as that of parent and child.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Association {
    /// What the first person is to the second, if it is a man and if it is a woman.
    pub parent_titles: [String; 2],
    /// What the second person is to the first.
    pub child_titles: [String; 2],
    /// Whether they are a family.
    pub is_family: bool,
}

impl FormType for Association {
    const TAG: Tag = Tag(*b"ASTP");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"MPRT" => self.parent_titles[0] = field.text(),
            b"FPRT" => self.parent_titles[1] = field.text(),
            b"MCHT" => self.child_titles[0] = field.text(),
            b"FCHT" => self.child_titles[1] = field.text(),
            b"DATA" => self.is_family = field.number::<u32>().unwrap_or(0) & 1 != 0,
            _ => {}
        }
    }
}
