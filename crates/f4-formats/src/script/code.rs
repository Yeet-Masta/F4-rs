//! What the functions of scripts do.

use f4_core::name::Name;

use super::Input;
use crate::Result;

/// One step of a function.
#[derive(Clone, Debug)]
pub struct Instruction {
    /// What to do.
    pub operation: Operation,
    /// With what. The types fit the operation, see [`Operation::arguments`].
    pub arguments: Box<[Value]>,
}

/// A value in a script.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// No object.
    None,
    /// The value of this variable.
    Variable(Name),
    /// Text, or the name of a class, function, property or member.
    Text(Name),
    /// A whole number.
    Int(i32),
    /// A number.
    Float(f32),
    /// Yes or no.
    Bool(bool),
    /// A type.
    Type(Name),
}

macro_rules! operations {
    ($($(#[$about:meta])* $name:ident = $arguments:literal,)*) => {
        /// What an instruction does. The comments list its arguments.
        ///
        /// The number of an operation is its place in this list.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Operation { $($(#[$about])* $name,)* }

        impl Operation {
            /// All operations in order of their numbers.
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            /// The types of its arguments, one letter each, as in the original.
            ///
            /// `S` is a variable. `I`, `u`, `F` and `Q` are a whole number, one that is not negative, a number and
            /// text, or a variable with that. `L` is a distance, `N` a name, `T` a type and `A` anything.
            /// `*` is any number of values.
            pub fn arguments(self) -> &'static str {
                match self { $(Self::$name => $arguments,)* }
            }
        }
    };
}

operations! {
    /// Does nothing.
    Nothing = "",
    /// Result, two whole numbers.
    AddInts = "SII",
    /// Result, two numbers.
    AddFloats = "SFF",
    /// Result, two whole numbers.
    SubtractInts = "SII",
    /// Result, two numbers.
    SubtractFloats = "SFF",
    /// Result, two whole numbers.
    MultiplyInts = "SII",
    /// Result, two numbers.
    MultiplyFloats = "SFF",
    /// Result, two whole numbers.
    DivideInts = "SII",
    /// Result, two numbers.
    DivideFloats = "SFF",
    /// Result, two whole numbers.
    Remainder = "SII",
    /// Result, value.
    Not = "SA",
    /// Result, whole number.
    NegateInt = "SI",
    /// Result, number.
    NegateFloat = "SF",
    /// Variable, value.
    Assign = "SA",
    /// Variable whose type to change to, value.
    Cast = "SA",
    /// Result, two values.
    Equal = "SAA",
    /// Result, two values.
    Less = "SAA",
    /// Result, two values.
    LessOrEqual = "SAA",
    /// Result, two values.
    Greater = "SAA",
    /// Result, two values.
    GreaterOrEqual = "SAA",
    /// How many instructions to go.
    Jump = "L",
    /// Condition, how many instructions to go.
    JumpIf = "AL",
    /// Condition, how many instructions to go.
    JumpUnless = "AL",
    /// Function, object, result, values to give.
    CallMethod = "NSS*",
    /// Function of the parent, result, values to give.
    CallParent = "NS*",
    /// Class, function, result, values to give.
    CallStatic = "NNS*",
    /// Value to return.
    Return = "A",
    /// Result, two texts.
    JoinTexts = "SQQ",
    /// Property, object, result.
    GetProperty = "NSS",
    /// Property, object, value.
    SetProperty = "NSA",
    /// Result, length.
    ArrayCreate = "Su",
    /// Result, array.
    ArrayLength = "SS",
    /// Result, array, index.
    ArrayGet = "SSI",
    /// Array, index, value.
    ArraySet = "SIA",
    /// Array, result, value, index to start at.
    ArrayFind = "SSAI",
    /// Array, result, value, index to start at.
    ArrayFindLast = "SSAI",
    /// Result, value, type.
    Is = "SAT",
    /// Result.
    StructCreate = "S",
    /// Result, struct, member.
    StructGet = "SSN",
    /// Struct, member, value.
    StructSet = "SNA",
    /// Array, result, member, value, index to start at.
    ArrayFindStruct = "SSQAI",
    /// Array, result, member, value, index to start at.
    ArrayFindLastStruct = "SSQAI",
    /// Array, value, how many.
    ArrayAdd = "SAI",
    /// Array, value, index.
    ArrayInsert = "SAI",
    /// Array.
    ArrayRemoveLast = "S",
    /// Array, first index, how many.
    ArrayRemove = "SII",
    /// Array.
    ArrayClear = "S",
}

impl Value {
    pub(super) fn read(input: &mut Input) -> Result<Self> {
        Ok(match input.number::<u8>()? {
            0 => Self::None,
            1 => Self::Variable(input.name()?),
            2 => Self::Text(input.name()?),
            3 => Self::Int(input.number()?),
            4 => Self::Float(input.number()?),
            5 => Self::Bool(input.flag()?),
            kind => return Err(input.reader.invalid(format!("no such kind of value: {kind}"))),
        })
    }
}

impl Instruction {
    pub(super) fn read(input: &mut Input) -> Result<Self> {
        let number: u8 = input.number()?;
        let operation = Operation::ALL.get(usize::from(number)).copied();
        let operation = operation.ok_or_else(|| input.reader.invalid(format!("no such operation: {number}")))?;
        let mut arguments = Vec::with_capacity(operation.arguments().len());
        for kind in operation.arguments().chars() {
            if kind == '*' {
                arguments.extend(read_values(input)?);
                continue;
            }
            let value = Value::read(input)?;
            let value = fit(kind, value);
            arguments.push(value.ok_or_else(|| input.reader.invalid(format!("a wrong argument for {operation:?}")))?);
        }
        Ok(Self { operation, arguments: arguments.into() })
    }
}

/// Reads values with their number in front, which is itself a value.
fn read_values(input: &mut Input) -> Result<Vec<Value>> {
    /// The original takes less than this.
    const LIMIT: i32 = 0x200;
    match Value::read(input)? {
        Value::Int(count @ 0..LIMIT) => (0..count).map(|_| Value::read(input)).collect(),
        count => Err(input.reader.invalid(format!("{count:?} as the number of values"))),
    }
}

/// Turns names into what the operation takes them for. Returns nothing if the type is wrong.
fn fit(kind: char, value: Value) -> Option<Value> {
    match (kind, value) {
        ('N', Value::Variable(name)) => Some(Value::Text(name)),
        ('T', Value::Variable(name)) => Some(Value::Type(name)),
        ('A', _)
        | ('S' | 'I' | 'u' | 'F' | 'Q', Value::Variable(_))
        | ('I' | 'L', Value::Int(_))
        | ('u', Value::Int(0..))
        | ('F', Value::Float(_))
        | ('Q' | 'N', Value::Text(_)) => Some(value),
        _ => None,
    }
}
