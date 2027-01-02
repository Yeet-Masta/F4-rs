//! Functions as a save keeps them with each stack, so that they can go on if their scripts have changed since.

use f4_formats::script::Operation;

use super::value::TextId;
use crate::{
    Reader, Writer,
    fields::{Field, Result, fields},
};

/// A function that ran when the game was saved, as its script had it then.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    /// The type of its result.
    pub returns: TextId,
    /// What the source says about it. The machine does not keep that, so it is empty.
    pub documentation: TextId,
    /// Bits for tools.
    pub user_flags: u32,
    /// Whether it belongs to the class and not to an object.
    pub is_global: bool,
    /// Whether the game does it, and not the script.
    pub is_native: bool,
    /// What it takes.
    pub parameters: Vec<Local>,
    /// Its variables.
    pub locals: Vec<Local>,
    /// What it does.
    pub code: Vec<Instruction>,
}

fields! {
    /// A variable of a function.
    pub struct Local {
        /// What it is called.
        pub name: TextId,
        /// Its type.
        pub kind: TextId,
    }
}

/// One step of a function.
#[derive(Clone, Debug, PartialEq)]
pub struct Instruction {
    /// What to do.
    pub operation: Operation,
    /// With what. Calls have all that they give behind the others.
    pub arguments: Vec<Argument>,
}

/// What a step works with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Argument {
    /// Nothing.
    None,
    /// A variable.
    Name(TextId),
    /// Text.
    Text(TextId),
    /// A whole number.
    Integer(i32),
    /// Any number.
    Number(f32),
    /// Yes or no.
    Bool(bool),
    /// The name of a type.
    Type(TextId),
}

/// The version of the format of compiled scripts that functions are written in.
const VERSION: [u8; 2] = [3, 9];
/// Bits of a function.
const GLOBAL: u8 = 1;
const NATIVE: u8 = 2;

impl Field for Function {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let version: [u8; 2] = reader.read()?;
        if version != VERSION {
            return Err(reader.invalid(format!("a function in version {version:?} of scripts")).into());
        }
        let [returns, documentation] = Field::read(reader)?;
        let user_flags = Field::read(reader)?;
        let flags: u8 = reader.read()?;
        Ok(Self {
            returns,
            documentation,
            user_flags,
            is_global: flags & GLOBAL != 0,
            is_native: flags & NATIVE != 0,
            parameters: read_list(reader)?,
            locals: read_list(reader)?,
            code: read_list(reader)?,
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.bytes(VERSION);
        [self.returns, self.documentation].write(writer);
        self.user_flags.write(writer);
        let flag = |is_set, flag| if is_set { flag } else { 0 };
        (flag(self.is_global, GLOBAL) | flag(self.is_native, NATIVE)).write(writer);
        write_list(&self.parameters, writer);
        write_list(&self.locals, writer);
        write_list(&self.code, writer);
    }
}

/// Reads a list whose length has two bytes, as in compiled scripts.
fn read_list<T: Field>(reader: &mut Reader<'_>) -> Result<Vec<T>> {
    let count: u16 = reader.read()?;
    (0..count).map(|_| T::read(reader)).collect()
}

fn write_list<T: Field>(list: &[T], writer: &mut Writer<'_>) {
    // No function has more, as a compiled script has no room for it either.
    let count = u16::try_from(list.len()).unwrap_or(u16::MAX);
    count.write(writer);
    list.iter().take(count.into()).for_each(|item| item.write(writer));
}

impl Instruction {
    /// How many arguments an operation has in any case, and whether others can follow.
    fn shape(operation: Operation) -> (usize, bool) {
        let kinds = operation.arguments();
        let fixed = kinds.trim_end_matches('*');
        (fixed.len(), fixed.len() < kinds.len())
    }
}

impl Field for Instruction {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let number: u8 = reader.read()?;
        let operation = Operation::ALL.get(usize::from(number)).copied();
        let operation = operation.ok_or_else(|| reader.invalid(format!("no such operation: {number}")))?;
        let (fixed, has_more) = Self::shape(operation);
        let mut arguments = (0..fixed).map(|_| Argument::read(reader)).collect::<Result<Vec<_>>>()?;
        if has_more {
            let count = match Argument::read(reader)? {
                Argument::Integer(count @ 0..) => count,
                other => return Err(reader.invalid(format!("{other:?} as the number of arguments")).into()),
            };
            // Nothing is reserved: a broken number ends with the data.
            for _ in 0..count {
                arguments.push(Argument::read(reader)?);
            }
        }
        Ok(Self { operation, arguments })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        (self.operation as u8).write(writer);
        let (fixed, has_more) = Self::shape(self.operation);
        let (first, rest) = self.arguments.split_at(fixed.min(self.arguments.len()));
        first.iter().for_each(|argument| argument.write(writer));
        if has_more {
            Argument::Integer(i32::try_from(rest.len()).unwrap_or(i32::MAX)).write(writer);
            rest.iter().for_each(|argument| argument.write(writer));
        }
    }
}

impl Field for Argument {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(match reader.read::<u8>()? {
            0 => Self::None,
            1 => Self::Name(Field::read(reader)?),
            2 => Self::Text(Field::read(reader)?),
            3 => Self::Integer(Field::read(reader)?),
            4 => Self::Number(Field::read(reader)?),
            5 => Self::Bool(Field::read(reader)?),
            8 => Self::Type(Field::read(reader)?),
            kind => return Err(reader.invalid(format!("no such kind of argument: {kind}")).into()),
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let kind: u8 = match self {
            Self::None => 0,
            Self::Name(_) => 1,
            Self::Text(_) => 2,
            Self::Integer(_) => 3,
            Self::Number(_) => 4,
            Self::Bool(_) => 5,
            Self::Type(_) => 8,
        };
        kind.write(writer);
        match self {
            Self::None => {}
            Self::Name(text) | Self::Text(text) | Self::Type(text) => text.write(writer),
            Self::Integer(number) => number.write(writer),
            Self::Number(number) => number.write(writer),
            Self::Bool(yes) => yes.write(writer),
        }
    }
}
