//! What all forms share.

mod bounds;
pub mod extra;
pub mod file_names;
mod find;
pub mod flags;
pub mod made;
mod marker;
pub mod number;
pub mod parts;
mod sounds;
pub mod sources;
mod title;

use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
};

use f4_core::name::Name;
use f4_formats::{
    Result,
    plugin::{Fields, Record, Tag},
};

use crate::{
    Forms,
    record::{Field, Origin},
    script::Scripts,
    sound::SoundTags,
    template::{self, Template},
    transform::Transform,
};

/// The number of a form in the running game.
///
/// Its highest byte says which plugin defined it, by the plugin's place in the
/// [load order](crate::load_order::LoadOrder). For small plugins that byte is `FE`, and the next 12 bits say
/// which.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FormId(pub u32);

impl FormId {
    /// A link to the form, or nothing for 0.
    pub fn link<T>(self) -> Option<Link<T>> {
        (self != Self(0)).then(|| Link::new(self))
    }
}

impl fmt::Debug for FormId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for FormId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08X}", self.0)
    }
}

/// A form's number, where the form should be a `T`. There may be no such form.
pub struct Link<T> {
    /// The number.
    pub id: FormId,
    form: PhantomData<fn() -> T>,
}

/// Stands for all types of forms in a [`Link`].
#[derive(Clone, Copy, Debug)]
pub enum Any {}

impl<T> Link<T> {
    /// A link to the form with this number.
    pub fn new(id: FormId) -> Self {
        Self { id, form: PhantomData }
    }
}

// Derived ones would need `T` to have the same trait.
impl<T> Clone for Link<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Link<T> {}

impl<T> PartialEq for Link<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Link<T> {}

impl<T> Ord for Link<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl<T> PartialOrd for Link<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Hash for Link<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<T> fmt::Debug for Link<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.id.fmt(f)
    }
}

/// A type of form.
pub trait FormType: Clone + Default {
    /// What its records are called.
    const TAG: Tag;

    /// What a form begins with when another record replaces it. For most types, nothing is left.
    #[must_use]
    fn again(&self) -> Self {
        Self::default()
    }

    /// What a form begins with when a record changes a part of it, or nothing if the type has no such records.
    fn part(&self) -> Option<Self> {
        None
    }

    /// Takes what a field of its record says. Fields that it does not know are left alone.
    ///
    /// The form begins with its default values, and what a field is too short for keeps them.
    fn read(&mut self, field: &mut Field<'_>);

    /// Takes what a field of a record says that only changes a part.
    fn read_part(&mut self, field: &mut Field<'_>) {
        self.read(field);
    }

    /// Puts right what the fields of a record left wrong.
    fn finish(&mut self, _record_flags: u32) {}

    /// Puts right what only shows when all plugins are read, such as lists with forms that do not exist.
    ///
    /// `forms` has no contents of the forms of this type meanwhile, and all others.
    fn link(&mut self, _: &Forms) {}
}

/// A form of one type.
#[derive(Clone, Debug, Default)]
pub struct Form<T> {
    /// Its number.
    pub id: FormId,
    /// The flags of its record. What most of them mean depends on the type.
    pub flags: u32,
    /// Its name for the editor, scripts and the console.
    pub name: Option<Name>,
    /// The corners of the box around its model.
    pub bounds: Option<[[i16; 3]; 2]>,
    /// How menus show it.
    pub preview: Option<Link<Transform>>,
    /// Its scripts.
    pub scripts: Scripts,
    /// Ways to put it together from parts.
    pub templates: Vec<Template>,
    /// Sounds for what its animations say.
    pub sound_tags: Option<Link<SoundTags>>,
    /// What only this type of form has.
    pub data: T,
}

impl<T> Form<T> {
    /// The flag of a form that a plugin took out of the game.
    pub const DELETED: u32 = 0x20;

    /// Whether a plugin took it out of the game.
    pub fn is_deleted(&self) -> bool {
        self.flags & Self::DELETED != 0
    }
}

impl<T: FormType> Form<T> {
    /// Reads a form from its record, which replaces `old`.
    ///
    /// The second value has the fields that nothing knows, or that are too long.
    ///
    /// # Errors
    ///
    /// If the record cannot be unpacked, or its fields are broken.
    pub fn read(record: &Record<'_>, origin: Origin<'_>, old: Option<&Self>) -> Result<(Self, Vec<Tag>)> {
        let data = old.map_or_else(T::default, |old| old.data.again());
        let form = Self { id: origin.plugin.form_id(record.id), flags: record.flags, data, ..Self::default() };
        form.read_fields(record, origin, T::read)
    }

    /// Reads a record that only changes a part of a form, or gives nothing if the type has no such records.
    ///
    /// The second value is that of [`read`](Self::read).
    pub fn read_part(&self, record: &Record<'_>, origin: Origin<'_>) -> Option<Result<(Self, Vec<Tag>)>> {
        let data = self.data.part()?;
        Some(Self { data, ..self.clone() }.read_fields(record, origin, T::read_part))
    }

    fn read_fields(
        mut self,
        record: &Record<'_>,
        origin: Origin<'_>,
        read: impl Fn(&mut T, &mut Field<'_>),
    ) -> Result<(Self, Vec<Tag>)> {
        let mut unread = Vec::new();
        let mut templates = template::Reader::default();
        for field in Fields::new(&record.data()?) {
            let field = field?;
            let mut field = Field::new(field.tag, field.data, record.version, origin);
            if !templates.read(&mut self.templates, &mut field) {
                read(&mut self.data, &mut field);
                if !field.is_used() {
                    self.read_common(&mut field);
                }
            }
            if !field.is_used() || field.left() > 0 {
                unread.push(field.tag);
            }
        }
        self.data.finish(record.flags);
        Ok((self, unread))
    }

    /// Puts right what only shows when all plugins are read.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.data.link(forms);
        let count = self.templates.len();
        for template in &mut self.templates {
            template.parent = template.parent.filter(|&parent| usize::from(parent) < count);
        }
        template::take_levels_of_parents(&mut self.templates);
    }

    fn read_common(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"EDID" => self.name = Some(Name::new(&field.text())),
            b"OBND" => {
                let mut bounds = [[0; 3]; 2];
                bounds.as_flattened_mut().iter_mut().for_each(|value| field.set(value));
                self.bounds = Some(bounds);
            }
            b"PTRN" => self.preview = field.link(),
            b"STCP" => self.sound_tags = field.link(),
            b"VMAD" => {
                if self.scripts.read(T::TAG, field).is_none() {
                    field.reject();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::plugin::Header;

    use super::*;
    use crate::{
        equipment::{Ammo, Weapon},
        load_order::{Plugin, Slot},
        part::Part,
    };

    /// Reads a record with one field, and gives the form and the fields that stay unread.
    fn read<T: FormType>(version: u16, tag: &[u8; 4], data: &[u8]) -> (Form<T>, Vec<Tag>) {
        let plugin =
            Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
        let field = [&tag[..], &u16::try_from(data.len()).unwrap().to_le_bytes(), data].concat();
        let record = Record::new(T::TAG, 0x800, version, &field);
        Form::<T>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap()
    }

    /// Checks that a field is not read in a version, but in the next one.
    fn check_first_version<T: FormType + PartialEq + std::fmt::Debug>(version: u16, tag: &[u8; 4], size: usize) {
        let (form, unread) = read::<T>(version - 1, tag, &[1; 200][..size]);
        assert_eq!((form.data, unread), (T::default(), vec![Tag(*tag)]));
        assert_ne!(read::<T>(version, tag, &[1; 200][..size]).0.data, T::default());
    }

    #[test]
    fn fields_in_an_unknown_order_are_reported() {
        check_first_version::<Ammo>(62, b"DATA", 24);
        check_first_version::<Weapon>(0x4e, b"DNAM", 132);
        check_first_version::<Part>(0x3f, b"DATA", 28);
    }

    #[test]
    fn fields_that_end_too_early_are_reported() {
        // One change is missing.
        let data = [&[0, 0, 0, 0, 1, 0, 0, 0][..], &[0; 20]].concat();
        assert_eq!(read::<Part>(0x83, b"DATA", &data).1, [Tag(*b"DATA")]);
    }
}
