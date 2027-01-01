//! What is kept of values: only those that somebody asked for or changed.

use std::ops::{Index, IndexMut};

use f4_formats::Result;
use f4_forms::{Forms, Link, actor_value::ActorValue};
use f4_save::{Reader, Writer};

use crate::saved::{read_count, write_count};

/// Which of the changes of a value is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// What stays, such as what scripts add.
    Permanent,
    /// What effects add as long as they work.
    Temporary,
    /// What was taken and can come back.
    Damage,
}

/// What is added to the base of a value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Changes {
    /// For [`Layer::Permanent`].
    pub permanent: f32,
    /// For [`Layer::Temporary`].
    pub temporary: f32,
    /// For [`Layer::Damage`]. Negative, unless harm makes the value larger.
    pub damage: f32,
}

impl Changes {
    /// All of them together.
    pub fn sum(&self) -> f32 {
        self.permanent + self.temporary + self.damage
    }

    /// Whether they change nothing.
    pub fn is_nothing(&self) -> bool {
        *self == Self::default()
    }

    /// Writes them in the order of the layers.
    pub fn save(&self, writer: &mut Writer<'_>) {
        for change in [self.permanent, self.temporary, self.damage] {
            writer.bytes(change.to_le_bytes());
        }
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    pub fn load(reader: &mut Reader<'_>) -> Result<Self> {
        let [permanent, temporary, damage] = reader.read()?;
        Ok(Self { permanent, temporary, damage })
    }
}

impl Index<Layer> for Changes {
    type Output = f32;

    fn index(&self, layer: Layer) -> &f32 {
        match layer {
            Layer::Permanent => &self.permanent,
            Layer::Temporary => &self.temporary,
            Layer::Damage => &self.damage,
        }
    }
}

impl IndexMut<Layer> for Changes {
    fn index_mut(&mut self, layer: Layer) -> &mut f32 {
        match layer {
            Layer::Permanent => &mut self.permanent,
            Layer::Temporary => &mut self.temporary,
            Layer::Damage => &mut self.damage,
        }
    }
}

/// Bases and changes of values, in the order in which they came. Saves have that order.
///
/// Objects can have them as well as actors, such as the power that a generator makes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoredValues {
    bases: Vec<(Link<ActorValue>, f32)>,
    changes: Vec<(Link<ActorValue>, Changes)>,
}

impl StoredValues {
    /// Whether there is nothing that a save would need.
    pub fn is_empty(&self) -> bool {
        self.bases.is_empty() && self.changes.is_empty()
    }

    /// The base, if there is one.
    pub fn base(&self, value: Link<ActorValue>) -> Option<f32> {
        find(&self.bases, value).copied()
    }

    /// Keeps a base.
    pub fn set_base(&mut self, value: Link<ActorValue>, base: f32) {
        set(&mut self.bases, value, base);
    }

    /// Forgets a base. It is worked out again when somebody asks.
    pub fn forget_base(&mut self, value: Link<ActorValue>) {
        self.bases.retain(|(link, _)| *link != value);
    }

    /// Forgets all bases.
    pub fn forget_bases(&mut self) {
        self.bases.clear();
    }

    /// What was added to a value, if anything was.
    pub fn changes(&self, value: Link<ActorValue>) -> Option<Changes> {
        find(&self.changes, value).copied()
    }

    /// Keeps what is added to a value, also if that is 0.
    pub fn set_changes(&mut self, value: Link<ActorValue>, changes: Changes) {
        set(&mut self.changes, value, changes);
    }

    /// Forgets what was added to a value.
    pub fn forget_changes(&mut self, value: Link<ActorValue>) {
        self.changes.retain(|(link, _)| *link != value);
    }

    /// Writes all bases, then all changes.
    pub fn save(&self, writer: &mut Writer<'_>) {
        write_count(writer, self.bases.len());
        for (value, base) in &self.bases {
            writer.form(value.id);
            writer.bytes(base.to_le_bytes());
        }
        write_count(writer, self.changes.len());
        for (value, changes) in &self.changes {
            writer.form(value.id);
            changes.save(writer);
        }
    }

    /// Reads what [`save`](Self::save) wrote. Values that are not in `forms` anymore are left out.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(reader: &mut Reader<'_>, forms: &Forms) -> Result<Self> {
        Ok(Self { bases: load_list(reader, forms, Reader::read)?, changes: load_list(reader, forms, Changes::load)? })
    }
}

fn find<T>(list: &[(Link<ActorValue>, T)], value: Link<ActorValue>) -> Option<&T> {
    list.iter().find(|(link, _)| *link == value).map(|(_, item)| item)
}

fn set<T>(list: &mut Vec<(Link<ActorValue>, T)>, value: Link<ActorValue>, item: T) {
    match list.iter_mut().find(|(link, _)| *link == value) {
        Some((_, old)) => *old = item,
        None => list.push((value, item)),
    }
}

fn load_list<'a, T>(
    reader: &mut Reader<'a>,
    forms: &Forms,
    load: impl Fn(&mut Reader<'a>) -> Result<T>,
) -> Result<Vec<(Link<ActorValue>, T)>> {
    let mut list = Vec::new();
    for _ in 0..read_count(reader)? {
        let value = Link::new(reader.form()?);
        let item = load(reader)?;
        if forms.get(value).is_some() {
            list.push((value, item));
        }
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Forms, Link};
    use f4_save::{FormNumbers, Reader, Writer};

    use super::{Changes, StoredValues};
    use crate::values::Known;

    #[test]
    fn values_that_are_gone_are_left_out() {
        let mut values = StoredValues::default();
        values.set_base(Link::new(FormId(0x1234)), 3.0);
        values.set_base(Known::Luck.link(), 4.0);
        values.set_changes(Known::Luck.link(), Changes { damage: -1.0, ..Changes::default() });

        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        values.save(&mut writer);
        let data = writer.finish();
        // Two bases, and the first one with the number of its form in the first plugin.
        assert_eq!(data[..8], [2 << 2, 0x40, 0x12, 0x34, 0, 0, 0x40, 0x40]);

        let mut reader = Reader::new(&data, &numbers, 0);
        let loaded = StoredValues::load(&mut reader, &Forms::default()).unwrap();
        reader.finish().unwrap();
        values.forget_base(Link::new(FormId(0x1234)));
        assert_eq!(loaded, values);
    }
}
