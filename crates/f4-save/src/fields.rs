//! Values that are stored one after the other, in the same order for reading and for writing.

use std::collections::BTreeSet;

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

impl Stop {
    /// The same, as seen from `start` bytes in front of what was read.
    pub(crate) fn behind(mut self, start: usize) -> Self {
        let (Self::Unknown(error) | Self::Broken(error)) = &mut self;
        if let Error::EndOfData { position, .. } | Error::Unread { position, .. } | Error::Invalid { position, .. } =
            error
        {
            *position += start;
        }
        self
    }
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

/// Declares structs as [`fields!`] does, with the value that each field starts with.
macro_rules! fields_with_start {
    ($($(#[$about:meta])* pub struct $name:ident {
        $($(#[$field_about:meta])* pub $field:ident: $type:ty = $start:expr,)*
    })*) => {$(
        $crate::fields::fields! {
            $(#[$about])*
            pub struct $name { $($(#[$field_about])* pub $field: $type,)* }
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $start,)* }
            }
        }
    )*};
}
pub(crate) use fields_with_start;

/// The name alone, as a pattern. So a macro can name the contents of those variants that have some.
macro_rules! pattern {
    ($name:ident for $contents:ty) => {
        $name
    };
}
pub(crate) use pattern;

/// Declares an enum for things of several kinds. A number in front says which kind follows.
///
/// `read_contents` and `write_contents` are for those whose number stands somewhere else.
macro_rules! kinds {
    ($(#[$about:meta])* pub enum $name:ident: $number:ty {
        $($(#[$kind_about:meta])* $kind:ident $(($contents:ty))? = $key:expr,)*
    }) => {
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub enum $name { $($(#[$kind_about])* $kind $(($contents))?,)* }

        impl $crate::fields::Kinds for $name {
            type Number = $number;

            const NAME: &'static str = stringify!($name);

            fn has(number: Self::Number) -> bool {
                $(if number == const { $key } {
                    return true;
                })*
                false
            }
        }

        impl $name {
            /// The number that stands for its kind in a save.
            pub fn number(&self) -> $number {
                match self { $(Self::$kind { .. } => const { $key },)* }
            }

            pub(crate) fn read_contents(
                number: $number,
                reader: &mut $crate::Reader<'_>,
            ) -> $crate::fields::Result<Self> {
                $(if number == const { $key } {
                    return Ok(Self::$kind $((<$contents as $crate::fields::Field>::read(reader)?))?);
                })*
                Err(<Self as $crate::fields::Kinds>::unknown(number, reader))
            }

            pub(crate) fn write_contents(&self, writer: &mut $crate::Writer<'_>) {
                match self {
                    $(Self::$kind $(($crate::fields::pattern!(contents for $contents)))? => {
                        $(<$contents as $crate::fields::Field>::write(contents, writer);)?
                    })*
                }
            }
        }

        impl $crate::fields::Field for $name {
            fn read(reader: &mut $crate::Reader<'_>) -> $crate::fields::Result<Self> {
                let number = $crate::fields::Field::read(reader)?;
                Self::read_contents(number, reader)
            }

            fn write(&self, writer: &mut $crate::Writer<'_>) {
                $crate::fields::Field::write(&self.number(), writer);
                self.write_contents(writer);
            }
        }
    };
}
pub(crate) use kinds;

/// Something of several kinds, each with a number.
pub(crate) trait Kinds: Field {
    /// The type of the numbers.
    type Number: Copy + std::fmt::LowerHex;

    /// What to call it in errors.
    const NAME: &'static str;

    /// Whether there is a kind with this number.
    fn has(number: Self::Number) -> bool;

    /// The error for a number without a kind.
    fn unknown(number: Self::Number, reader: &Reader<'_>) -> Stop {
        reader.invalid(format!("{} of the unknown kind {number:#x}", Self::NAME)).into()
    }

    /// Fails here if there is no such kind, and not only where its contents begin.
    fn check(number: Self::Number, reader: &Reader<'_>) -> Result<()> {
        if Self::has(number) { Ok(()) } else { Err(Self::unknown(number, reader)) }
    }
}

/// Declares an enum for things of several kinds. The name of the kind in the original stands in front.
macro_rules! named {
    ($(#[$about:meta])* pub enum $name:ident {
        $($(#[$kind_about:meta])* $kind:ident $(($contents:ty))? = $key:literal,)*
    }) => {
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub enum $name { $($(#[$kind_about])* $kind $(($contents))?,)* }

        impl $crate::fields::Field for $name {
            fn read(reader: &mut $crate::Reader<'_>) -> $crate::fields::Result<Self> {
                let name = reader.text()?;
                // Names in the game are the same in capitals.
                $(if name.eq_ignore_ascii_case($key.as_bytes()) {
                    return Ok(Self::$kind $((<$contents as $crate::fields::Field>::read(reader)?))?);
                })*
                Err(reader.invalid(format!("{} called \"{}\"", stringify!($name), name.escape_ascii())).into())
            }

            fn write(&self, writer: &mut $crate::Writer<'_>) {
                writer.text(match self { $(Self::$kind { .. } => $key.as_bytes(),)* });
                match self {
                    $(Self::$kind $(($crate::fields::pattern!(contents for $contents)))? => {
                        $(<$contents as $crate::fields::Field>::write(contents, writer);)?
                    })*
                }
            }
        }
    };
}
pub(crate) use named;

/// The number that saves have for a class of the original: the checksum of its name.
pub(crate) const fn class(name: &str) -> u32 {
    /// The polynomial with its bits in reverse.
    const POLYNOMIAL: u32 = 0xedb8_8320;
    let bytes = name.as_bytes();
    let (mut checksum, mut place) = (0u32, 0);
    // A constant cannot use iterators.
    while place < bytes.len() {
        checksum ^= bytes[place] as u32;
        let mut bit = 0;
        while bit < u8::BITS {
            checksum = if checksum & 1 != 0 { checksum >> 1 ^ POLYNOMIAL } else { checksum >> 1 };
            bit += 1;
        }
        place += 1;
    }
    checksum
}

/// Something that several parts of somebody share, such as the path that they follow.
///
/// A save has all of it where it comes first, with a number, and later only its number. The original takes the lowest
/// bytes of its address for that. It only has to be the same for the same thing, and another one for others.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shared<T> {
    /// There is none.
    #[default]
    None,
    /// It is here.
    Here(u32, Box<T>),
    /// It was written before, with this number.
    Before(u32),
}

/// Something whose numbers count for one kind of things only.
pub(crate) trait Shareable: Field {
    /// The numbers of those that were read already.
    fn seen(seen: &mut Seen) -> &mut BTreeSet<u32>;
}

/// Which shared things of somebody were read already.
#[derive(Clone, Debug, Default)]
pub(crate) struct Seen {
    pub(crate) requests: BTreeSet<u32>,
    pub(crate) paths: BTreeSet<u32>,
}

impl<T: Shareable> Field for Shared<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let number = reader.read()?;
        if number == 0 {
            return Ok(Self::None);
        }
        if !T::seen(reader.seen()).insert(number) {
            return Ok(Self::Before(number));
        }
        Ok(Self::Here(number, Field::read(reader)?))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::None => 0u32.write(writer),
            Self::Here(number, thing) => {
                number.write(writer);
                thing.write(writer);
            }
            Self::Before(number) => number.write(writer),
        }
    }
}

/// Something with its length in front, which is 0 if there is nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured<T>(pub Option<T>);

// Not derived, as that would ask for a default of `T`.
impl<T> Default for Measured<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Field> Field for Measured<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.count()? as usize {
            0 => Ok(Self(None)),
            length => reader.part(length, T::read).map(Some).map(Self),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.sized(|writer| write_part(&self.0, writer));
    }
}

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
