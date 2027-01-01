//! Values that go between scripts and the game.
//!
//! [`Value`] is any of them. Functions of the game have ordinary Rust types instead: [`Argument`] and [`Answer`]
//! say which those are, and which type scripts see.

use std::{fmt, marker::PhantomData, sync::Arc};

use f4_core::name::Name;

use crate::Handle;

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

/// Something that has a script of class `K`, or of one that extends it.
pub struct Object<K> {
    /// What it is.
    pub handle: Handle,
    class: PhantomData<fn() -> K>,
}

impl<K> Object<K> {
    /// The thing with this handle. Nobody checks whether it is a `K`.
    pub fn new(handle: Handle) -> Self {
        Self { handle, class: PhantomData }
    }
}

// Derived ones would need `K` to have the same trait.
impl<K> Clone for Object<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for Object<K> {}

impl<K> PartialEq for Object<K> {
    fn eq(&self, other: &Self) -> bool {
        self.handle == other.handle
    }
}

impl<K> Eq for Object<K> {}

impl<K> fmt::Debug for Object<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.handle.fmt(f)
    }
}

/// A Rust type that functions of the game can take from scripts.
pub trait Argument: Sized {
    /// What scripts see.
    fn value_type() -> ValueType;

    /// The value, if it has the right type. The machine has already converted what scripts may mix up.
    fn from_value(value: Value) -> Option<Self>;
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

            fn from_value(value: Value) -> Option<Self> {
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

impl Argument for Value {
    fn value_type() -> ValueType {
        ValueType::Any
    }

    fn from_value(value: Value) -> Option<Self> {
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

/// Scripts can always give nothing in the place of an object, so a function must be ready for it.
impl<K: Class> Argument for Option<Object<K>> {
    fn value_type() -> ValueType {
        ValueType::Object(Name::new(K::NAME))
    }

    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::None => Some(None),
            Value::Object { handle, .. } => Some(Some(Object::new(handle))),
            _ => None,
        }
    }
}

impl<K: Class> Answer for Option<Object<K>> {
    fn value_type() -> ValueType {
        ValueType::Object(Name::new(K::NAME))
    }

    fn into_value(self) -> Value {
        self.map_or(Value::None, |object| Value::Object { handle: object.handle, class: Name::new(K::NAME) })
    }
}

/// Nothing counts as an empty list.
impl<T: Argument> Argument for Vec<T> {
    fn value_type() -> ValueType {
        ValueType::List(Box::new(T::value_type()))
    }

    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::None => Some(Self::new()),
            Value::List(values) => values.into_iter().map(T::from_value).collect(),
            _ => None,
        }
    }
}

impl<T: Answer> Answer for Vec<T> {
    fn value_type() -> ValueType {
        ValueType::List(Box::new(T::value_type()))
    }

    fn into_value(self) -> Value {
        Value::List(self.into_iter().map(T::into_value).collect())
    }
}
