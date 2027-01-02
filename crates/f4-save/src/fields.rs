//! Values that are stored one after the other, in the same order for reading and for writing.

use f4_formats::Error;
use f4_forms::FormId;

use crate::{Reader, Writer};

/// Why something could not be read.
#[derive(Debug)]
pub(crate) enum Stop {
    /// It is there, but nobody knows yet how it is stored. So its end is not known either.
    Unknown(Error),
    /// The data is broken.
    Broken(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Broken(error)
    }
}

impl From<Stop> for Error {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::Unknown(error) | Stop::Broken(error) => error,
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, Stop>;

/// Something that a save stores in one way.
pub(crate) trait Field: Sized {
    fn read(reader: &mut Reader<'_>) -> Result<Self>;
    fn write(&self, writer: &mut Writer<'_>);
}

/// Text as a save has it. Nothing says which encoding it has.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Text(pub Box<[u8]>);

impl std::fmt::Debug for Text {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "\"{}\"", self.0.escape_ascii())
    }
}

/// A list whose length takes four bytes in a save. That of a plain `Vec` takes as few as it can.
#[derive(Clone, Debug, PartialEq)]
pub struct LongList<T>(pub Vec<T>);

// Not derived, as that would ask for a default of `T`.
impl<T> Default for LongList<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// Declares structs that are stored as their fields in order.
macro_rules! fields {
    ($($(#[$about:meta])* pub struct $name:ident { $($(#[$field_about:meta])* pub $field:ident: $type:ty,)* })*) => {$(
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $($(#[$field_about])* pub $field: $type,)* }

        impl $crate::fields::Field for $name {
            fn read(reader: &mut $crate::Reader<'_>) -> $crate::fields::Result<Self> {
                Ok(Self { $($field: $crate::fields::Field::read(reader)?,)* })
            }

            fn write(&self, writer: &mut $crate::Writer<'_>) {
                $($crate::fields::Field::write(&self.$field, writer);)*
            }
        }
    )*};
}
pub(crate) use fields;

macro_rules! numbers {
    ($($type:ty)*) => {$(
        impl Field for $type {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                Ok(reader.read()?)
            }

            fn write(&self, writer: &mut Writer<'_>) {
                writer.bytes(self.to_le_bytes());
            }
        }
    )*};
}
numbers!(u8 u16 u32 u64 i8 i16 i32 f32);

impl Field for () {
    fn read(_: &mut Reader<'_>) -> Result<Self> {
        Ok(())
    }

    fn write(&self, _: &mut Writer<'_>) {}
}

impl Field for bool {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(reader.read::<u8>()? != 0)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.bytes([u8::from(*self)]);
    }
}

impl Field for FormId {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(reader.form()?)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.form(*self);
    }
}

impl Field for Text {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self(reader.text()?.into()))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.text(&self.0);
    }
}

impl<T: Field + Default + Copy, const N: usize> Field for [T; N] {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let mut values = [T::default(); N];
        for value in &mut values {
            *value = T::read(reader)?;
        }
        Ok(values)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.iter().for_each(|value| value.write(writer));
    }
}

impl<T: Field> Field for Box<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        T::read(reader).map(Self::new)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        T::write(self, writer);
    }
}

/// Something that may be there, which the byte in front says.
impl<T: Field> Field for Option<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let is_there = Field::read(reader)?;
        read_part(reader, is_there)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.is_some().write(writer);
        write_part(self, writer);
    }
}

impl<T: Field> Field for Vec<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let count = reader.count()?;
        list(reader, count)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.count(length(self));
        self.iter().for_each(|value| value.write(writer));
    }
}

impl<T: Field> Field for LongList<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let count = reader.read()?;
        list(reader, count).map(Self)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        length(&self.0).write(writer);
        self.0.iter().for_each(|value| value.write(writer));
    }
}

/// Reads something that is only there if something else says so.
pub(crate) fn read_part<T: Field>(reader: &mut Reader<'_>, is_there: bool) -> Result<Option<T>> {
    is_there.then(|| T::read(reader)).transpose()
}

/// Writes something if it is there.
pub(crate) fn write_part<T: Field>(part: &Option<T>, writer: &mut Writer<'_>) {
    if let Some(part) = part {
        part.write(writer);
    }
}

fn list<T: Field>(reader: &mut Reader<'_>, count: u32) -> Result<Vec<T>> {
    let count = count as usize;
    // Everything in a list takes a byte at least, so a broken count ends here and reserves nothing.
    if count > reader.left() {
        return Err(reader.invalid(format!("a list of {count}")).into());
    }
    (0..count).map(|_| T::read(reader)).collect()
}

/// How long a list is. No save has room for one that does not fit.
fn length<T>(list: &[T]) -> u32 {
    u32::try_from(list.len()).unwrap_or(u32::MAX)
}
