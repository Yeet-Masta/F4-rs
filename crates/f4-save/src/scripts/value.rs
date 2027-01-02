//! Values of variables, and what they name.

use f4_forms::FormId;

use crate::{
    Reader, Writer,
    fields::{Field, Result},
};

/// A text, by its place among [those of the machine](super::Machine::texts). The first has place 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextId(pub u32);

impl Field for TextId {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Field::read(reader).map(Self)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.0.write(writer);
    }
}

macro_rules! numbers {
    ($($(#[$about:meta])* $name:ident;)*) => {$(
        $(#[$about])*
        ///
        /// 0 is none. The original takes the address that it has while it saves.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u64);

        impl Field for $name {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                Ok(Self(reader.read()?))
            }

            fn write(&self, writer: &mut Writer<'_>) {
                writer.bytes(self.0.to_le_bytes());
            }
        }
    )*};
}
numbers! {
    /// Names an [object](super::Object).
    ObjectNumber;
    /// Names a [struct](super::Struct).
    StructNumber;
    /// Names an [array](super::Array).
    ArrayNumber;
}

/// Something that scripts can be on. This is the number that `f4_script::Handle` has for it, in the load order of today.
///
/// Forms count here that are gone: they are 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Thing(pub u64);

impl Thing {
    /// The highest two bytes of something that forbids the player some controls. Its number is not that of a form.
    const INPUT_LAYER: u16 = 3;

    /// The form that it is or belongs to, if it has anything to do with one.
    pub fn form(self) -> Option<FormId> {
        (self.kind() != Self::INPUT_LAYER).then_some(FormId(self.0 as u32))
    }

    fn kind(self) -> u16 {
        (self.0 >> 48) as u16
    }
}

impl Field for Thing {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let [kind, part]: [u16; 2] = Field::read(reader)?;
        let number = match kind {
            Self::INPUT_LAYER => reader.read()?,
            0..Self::INPUT_LAYER => reader.form()?.0,
            _ => return Err(reader.invalid(format!("a script on something of kind {kind}")).into()),
        };
        Ok(Self(u64::from(kind) << 48 | u64::from(part) << 32 | u64::from(number)))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        [self.kind(), (self.0 >> 32) as u16].write(writer);
        match self.form() {
            Some(form) => form.write(writer),
            None => (self.0 as u32).write(writer),
        }
    }
}

/// What a variable has. It always says its type, also if there is nothing in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    /// Nothing, without a type.
    #[default]
    None,
    /// An object.
    Object {
        /// The class that the variable is for.
        class: TextId,
        /// The object.
        object: ObjectNumber,
    },
    /// Text.
    Text(TextId),
    /// A whole number.
    Integer(i32),
    /// Any number.
    Number(f32),
    /// Yes or no.
    Bool(bool),
    /// A variable that takes values of all types but arrays, with the one that it has.
    Any(Box<Value>),
    /// A struct.
    Struct {
        /// Its type, as `Class#Struct`.
        kind: TextId,
        /// The struct.
        record: StructNumber,
    },
    /// An array.
    Array {
        /// What the variable takes arrays of.
        of: ElementType,
        /// The array.
        array: ArrayNumber,
    },
}

/// The type of the items of an array.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElementType {
    /// None. No script can make such an array.
    #[default]
    None,
    /// Objects of this class, or of those that extend it.
    Object(TextId),
    /// Text.
    Text,
    /// Whole numbers.
    Integer,
    /// Any numbers.
    Number,
    /// Yes or no.
    Bool,
    /// Anything but arrays.
    Any,
    /// Structs of this type, as `Class#Struct`.
    Struct(TextId),
}

/// The numbers of types. Arrays have that of their items and [`ARRAY`].
mod number {
    pub const NONE: u8 = 0;
    pub const OBJECT: u8 = 1;
    pub const TEXT: u8 = 2;
    pub const INTEGER: u8 = 3;
    pub const NUMBER: u8 = 4;
    pub const BOOL: u8 = 5;
    pub const ANY: u8 = 6;
    pub const STRUCT: u8 = 7;
    pub const ARRAY: u8 = 10;
}

impl ElementType {
    /// Reads what follows the number of a type.
    fn read_after(reader: &mut Reader<'_>, kind: u8) -> Result<Self> {
        Ok(match kind {
            number::NONE => Self::None,
            number::OBJECT => Self::Object(Field::read(reader)?),
            number::TEXT => Self::Text,
            number::INTEGER => Self::Integer,
            number::NUMBER => Self::Number,
            number::BOOL => Self::Bool,
            number::ANY => Self::Any,
            number::STRUCT => Self::Struct(Field::read(reader)?),
            _ => return Err(reader.invalid(format!("a value of type {kind}")).into()),
        })
    }

    /// Writes the number of the type and `more`, and then the name if it has one.
    fn write_with(self, writer: &mut Writer<'_>, more: u8) {
        let (kind, name) = match self {
            Self::None => (number::NONE, None),
            Self::Object(class) => (number::OBJECT, Some(class)),
            Self::Text => (number::TEXT, None),
            Self::Integer => (number::INTEGER, None),
            Self::Number => (number::NUMBER, None),
            Self::Bool => (number::BOOL, None),
            Self::Any => (number::ANY, None),
            Self::Struct(kind) => (number::STRUCT, Some(kind)),
        };
        (kind + more).write(writer);
        if let Some(name) = name {
            name.write(writer);
        }
    }
}

impl Field for ElementType {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let kind = reader.read()?;
        Self::read_after(reader, kind)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.write_with(writer, 0);
    }
}

impl Value {
    /// `is_inside` says that this is what a variable for anything has.
    fn read_in(reader: &mut Reader<'_>, is_inside: bool) -> Result<Self> {
        let kind: u8 = reader.read()?;
        if let Some(element @ number::OBJECT..) = kind.checked_sub(number::ARRAY) {
            return Ok(Self::Array { of: ElementType::read_after(reader, element)?, array: Field::read(reader)? });
        }
        Ok(match ElementType::read_after(reader, kind)? {
            ElementType::None => {
                // The original has four bytes for everything that is none of the others.
                reader.read::<u32>()?;
                Self::None
            }
            ElementType::Object(class) => Self::Object { class, object: Field::read(reader)? },
            ElementType::Text => Self::Text(Field::read(reader)?),
            ElementType::Integer => Self::Integer(Field::read(reader)?),
            ElementType::Number => Self::Number(Field::read(reader)?),
            ElementType::Bool => Self::Bool(reader.read::<u32>()? != 0),
            // The machine never puts one into another, and a broken save must not do so without end.
            ElementType::Any if is_inside => return Err(reader.invalid("a value for anything in another").into()),
            ElementType::Any => Self::Any(Box::new(Self::read_in(reader, true)?)),
            ElementType::Struct(kind) => Self::Struct { kind, record: Field::read(reader)? },
        })
    }
}

impl Field for Value {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Self::read_in(reader, false)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let kind = match *self {
            Self::None => ElementType::None,
            Self::Object { class, .. } => ElementType::Object(class),
            Self::Text(_) => ElementType::Text,
            Self::Integer(_) => ElementType::Integer,
            Self::Number(_) => ElementType::Number,
            Self::Bool(_) => ElementType::Bool,
            Self::Any(_) => ElementType::Any,
            Self::Struct { kind, .. } => ElementType::Struct(kind),
            Self::Array { of, array } => {
                of.write_with(writer, number::ARRAY);
                return array.write(writer);
            }
        };
        kind.write(writer);
        match self {
            Self::None => 0_u32.write(writer),
            Self::Object { object, .. } => object.write(writer),
            Self::Text(text) => text.write(writer),
            Self::Integer(number) => number.write(writer),
            Self::Number(number) => number.write(writer),
            Self::Bool(yes) => u32::from(*yes).write(writer),
            Self::Any(value) => value.write(writer),
            Self::Struct { record, .. } => record.write(writer),
            Self::Array { array, .. } => array.write(writer),
        }
    }
}
