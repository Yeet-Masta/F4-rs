//! Values that go between scripts and the game.
//!
//! [`Value`] is any of them. Functions of the game have ordinary Rust types instead: [`Argument`] and [`Answer`]
//! say which those are, and which type scripts see.
//!
//! | A function takes or gives | Scripts see |
//! |---|---|
//! | `i32` | `int` |
//! | `u32`, where a negative number counts as 0 | `int` |
//! | `f32`, `bool`, `Arc<str>` | `float`, `bool`, `string` |
//! | `Option<Object<K>>`, which is nothing if it is no `K` or is gone | the class `K` |
//! | `Option<ReferenceOrItem>` | `ObjectReference` |
//! | `Option<FormOrItem>` | `Form` |
//! | `Option<Scripted>`, a script and not only what it is on | `ScriptObject` |
//! | [`Value`] | `Var` |
//! | `Vec` of any of them | an array |

mod thing;

use std::sync::Arc;

use f4_core::name::Name;

pub use self::thing::{Carried, FormOrItem, Object, Receiver, ReferenceOrItem, Scripted};
use crate::{Handle, Surroundings};

/// A value of a script.
///
/// Arrays and structs are copied on the way, as in the original: what the game does to one does not change that of
/// the script. Inside the machine, scripts share them.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    /// Nothing.
    #[default]
    None,
    /// A script on something.
    Object {
        /// What it is on.
        handle: Handle,
        /// The class of the script.
        class: Name,
    },
    /// Text. Scripts compare it without case.
    Text(Arc<str>),
    /// A whole number.
    Integer(i32),
    /// Any number.
    Number(f32),
    /// Yes or no.
    Bool(bool),
    /// Values with names.
    Struct {
        /// Its type, as `Class#Struct`.
        name: Name,
        /// The values.
        members: Vec<(Name, Value)>,
    },
    /// Values of one type.
    List(Vec<Value>),
}

/// The type of a value, a parameter or a result.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueType {
    /// No value.
    None,
    /// A script of this class, or of one that extends it.
    Object(Name),
    /// Text.
    Text,
    /// A whole number.
    Integer,
    /// Any number.
    Number,
    /// Yes or no.
    Bool,
    /// Whatever the script gives, which scripts call `Var`.
    Any,
    /// A struct with this name.
    Struct(Name),
    /// Values of one type. There are no lists of lists.
    List(Box<ValueType>),
}

/// A class of scripts that functions of the game belong to or ask for, such as `ObjectReference`.
///
/// The file with the functions of a class has an empty type for it.
pub trait Class: 'static {
    /// The name that scripts use.
    const NAME: &'static str;
}

/// A Rust type that functions of the game can take from scripts.
pub trait Argument: Sized {
    /// How a value is read, where its type does not say all.
    const READING: Reading = Reading::Plain;

    /// What scripts see.
    fn value_type() -> ValueType;

    /// The value, if it has the right type. The machine has already converted what scripts may mix up. The world says
    /// what became of things since the script got to know them.
    fn from_value(value: Value, world: &dyn Surroundings) -> Option<Self>;
}

/// How a function reads what it is given, where the type that scripts see does not say it. Scripts cannot tell, but the
/// function gets something else, so it has to be as in the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reading {
    /// As the type says. Things that are of another kind or gone are nothing.
    Plain,
    /// A whole number that is 0 if it is negative.
    Unsigned,
    /// A thing that can also be an item in an inventory.
    MaybeCarried,
    /// A script itself, whatever it is on.
    Script,
}

/// A Rust type that functions of the game can give to scripts.
pub trait Answer {
    /// What scripts see.
    fn value_type() -> ValueType;

    /// The value for the script.
    fn into_value(self) -> Value;
}

macro_rules! plain_values {
    ($($type:ty: $variant:ident;)*) => {$(
        impl Argument for $type {
            fn value_type() -> ValueType {
                ValueType::$variant
            }

            fn from_value(value: Value, _: &dyn Surroundings) -> Option<Self> {
                if let Value::$variant(value) = value { Some(value) } else { None }
            }
        }

        impl Answer for $type {
            fn value_type() -> ValueType {
                ValueType::$variant
            }

            fn into_value(self) -> Value {
                Value::$variant(self)
            }
        }
    )*};
}
plain_values! {
    Arc<str>: Text;
    i32: Integer;
    f32: Number;
    bool: Bool;
}

/// A negative number becomes 0 on the way in.
impl Argument for u32 {
    const READING: Reading = Reading::Unsigned;

    fn value_type() -> ValueType {
        ValueType::Integer
    }

    fn from_value(value: Value, world: &dyn Surroundings) -> Option<Self> {
        i32::from_value(value, world).map(|number| number.max(0).cast_unsigned())
    }
}

/// Numbers that are too high for scripts become negative.
impl Answer for u32 {
    fn value_type() -> ValueType {
        ValueType::Integer
    }

    fn into_value(self) -> Value {
        Value::Integer(self.cast_signed())
    }
}

impl Argument for Value {
    fn value_type() -> ValueType {
        ValueType::Any
    }

    fn from_value(value: Value, _: &dyn Surroundings) -> Option<Self> {
        Some(value)
    }
}

impl Answer for Value {
    fn value_type() -> ValueType {
        ValueType::Any
    }

    fn into_value(self) -> Value {
        self
    }
}

impl Answer for () {
    fn value_type() -> ValueType {
        ValueType::None
    }

    fn into_value(self) -> Value {
        Value::None
    }
}

/// Nothing counts as an empty list.
impl<T: Argument> Argument for Vec<T> {
    const READING: Reading = T::READING;

    fn value_type() -> ValueType {
        ValueType::List(Box::new(T::value_type()))
    }

    fn from_value(value: Value, world: &dyn Surroundings) -> Option<Self> {
        match value {
            Value::None => Some(Self::new()),
            Value::List(values) => values.into_iter().map(|value| T::from_value(value, world)).collect(),
            _ => None,
        }
    }
}

/// An empty list becomes nothing, as in the original: scripts see `None` and no array without items.
impl<T: Answer> Answer for Vec<T> {
    fn value_type() -> ValueType {
        ValueType::List(Box::new(T::value_type()))
    }

    fn into_value(self) -> Value {
        if self.is_empty() { Value::None } else { Value::List(self.into_iter().map(T::into_value).collect()) }
    }
}
