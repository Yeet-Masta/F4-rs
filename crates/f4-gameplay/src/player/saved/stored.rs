//! Values that are stored one after the other, in the same order for reading and for writing.

use f4_formats::{Error, Result, reader::Number};
use f4_forms::FormId;
use f4_save::{LongList, Reader, Text, Writer, base_actor::Tint};

/// The bytes of the player, and how many there were at first. Errors say with that where something is wrong.
pub(super) struct Source<'r, 'a> {
    reader: &'r mut Reader<'a>,
    length: usize,
}

impl<'r, 'a> Source<'r, 'a> {
    pub(super) fn new(reader: &'r mut Reader<'a>) -> Self {
        let length = reader.left();
        Self { reader, length }
    }

    pub(super) fn number<T: Number>(&mut self) -> Result<T> {
        self.reader.read()
    }

    pub(super) fn invalid(&self, problem: impl Into<String>) -> Error {
        Error::Invalid { position: self.length - self.reader.left(), problem: problem.into() }
    }
}

/// Something that the player's part of a save stores in one way.
pub(super) trait Stored: Sized {
    fn read(source: &mut Source<'_, '_>) -> Result<Self>;
    fn write(&self, writer: &mut Writer<'_>);
}

/// Declares structs that are stored as their fields in order. Each field has the value that it starts with.
macro_rules! stored {
    ($($(#[$about:meta])* pub struct $name:ident {
        $($(#[$field_about:meta])* pub $field:ident: $type:ty = $start:expr,)*
    })*) => {$(
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $($(#[$field_about])* pub $field: $type,)* }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $start,)* }
            }
        }

        impl $crate::player::saved::stored::Stored for $name {
            fn read(source: &mut $crate::player::saved::stored::Source<'_, '_>) -> f4_formats::Result<Self> {
                Ok(Self { $($field: $crate::player::saved::stored::Stored::read(source)?,)* })
            }

            fn write(&self, writer: &mut f4_save::Writer<'_>) {
                $($crate::player::saved::stored::Stored::write(&self.$field, writer);)*
            }
        }
    )*};
}
pub(super) use stored;

macro_rules! numbers {
    ($($type:ty)*) => {$(
        impl Stored for $type {
            fn read(source: &mut Source<'_, '_>) -> Result<Self> {
                source.number()
            }

            fn write(&self, writer: &mut Writer<'_>) {
                writer.bytes(self.to_le_bytes());
            }
        }
    )*};
}
numbers!(u8 u16 u32 u64 i8 i32 f32);

impl Stored for bool {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        Ok(source.number::<u8>()? != 0)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.bytes([u8::from(*self)]);
    }
}

impl Stored for FormId {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        source.reader.form()
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.form(*self);
    }
}

impl Stored for Text {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        Ok(Self(source.reader.text()?.into()))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.text(&self.0);
    }
}

impl Stored for Tint {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        Ok(Self { number: source.number()?, color: source.number()?, strength: source.number()? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.number.write(writer);
        self.color.write(writer);
        self.strength.write(writer);
    }
}

impl<T: Stored + Default + Copy, const N: usize> Stored for [T; N] {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        let mut values = [T::default(); N];
        for value in &mut values {
            *value = T::read(source)?;
        }
        Ok(values)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.iter().for_each(|value| value.write(writer));
    }
}

/// Something that may be there, which the byte in front says.
impl<T: Stored> Stored for Option<T> {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        bool::read(source)?.then(|| T::read(source)).transpose()
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.is_some().write(writer);
        if let Some(value) = self {
            value.write(writer);
        }
    }
}

impl<T: Stored> Stored for Vec<T> {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        let count = source.reader.count()?;
        list(source, count)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.count(length(self));
        self.iter().for_each(|value| value.write(writer));
    }
}

impl<T: Stored> Stored for LongList<T> {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        let count = source.number()?;
        list(source, count).map(Self)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        length(&self.0).write(writer);
        self.0.iter().for_each(|value| value.write(writer));
    }
}

fn list<T: Stored>(source: &mut Source<'_, '_>, count: u32) -> Result<Vec<T>> {
    // Everything in a list takes a byte at least, so a broken count ends here and reserves nothing.
    if count as usize > source.reader.left() {
        return Err(source.invalid(format!("a list of {count}")));
    }
    (0..count).map(|_| T::read(source)).collect()
}

/// How long a list is. No save has room for one that does not fit.
fn length<T>(list: &[T]) -> u32 {
    u32::try_from(list.len()).unwrap_or(u32::MAX)
}
