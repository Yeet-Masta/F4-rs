//! Members of Havok's objects as the types that they should have.

use f4_formats::{
    Error, Result,
    hkx::{List, Object, Value},
};
use glam::{Quat, Vec4};

/// An object whose members are asked for by name.
#[derive(Clone, Copy, Debug)]
pub struct Members<'a>(pub Object<'a>);

impl<'a> Members<'a> {
    /// A member, as what `convert` makes of it.
    fn member<T>(self, name: &str, convert: impl FnOnce(Value<'a>) -> Option<T>) -> Result<T> {
        self.0
            .get(name)
            .and_then(convert)
            .ok_or_else(|| self.invalid(format!("no usable {name} in a {}", self.0.class_name())))
    }

    /// A number that counts or measures something, so that it is not negative.
    pub fn count(self, name: &str) -> Result<usize> {
        self.member(name, |value| usize::try_from(value.as_integer()?).ok())
    }

    /// Any whole number.
    pub fn integer(self, name: &str) -> Result<i64> {
        self.member(name, |value| value.as_integer())
    }

    /// A number with a fraction.
    pub fn real(self, name: &str) -> Result<f32> {
        self.member(name, |value| value.as_real())
    }

    /// Yes or no.
    pub fn flag(self, name: &str) -> Result<bool> {
        self.member(name, |value| if let Value::Bool(flag) = value { Some(flag) } else { None })
    }

    /// Four numbers.
    pub fn vector(self, name: &str) -> Result<Vec4> {
        self.member(name, |value| value.as_vector())
    }

    /// A rotation.
    pub fn rotation(self, name: &str) -> Result<Quat> {
        self.member(name, |value| if let Value::Quaternion(rotation) = value { Some(rotation) } else { None })
    }

    /// Text, which is empty if there is none.
    pub fn text(self, name: &str) -> Result<String> {
        self.member(name, |value| text(&value))
    }

    /// Another object, which can be missing.
    pub fn object(self, name: &str) -> Result<Option<Object<'a>>> {
        self.member(name, |value| if let Value::Link(object) = value { Some(object) } else { None })
    }

    /// A part of this object, with members of its own.
    pub fn part(self, name: &str) -> Result<Self> {
        self.member(name, |value| if let Value::Struct(part) = value { Some(Self(part)) } else { None })
    }

    /// A list of any kind.
    pub fn list(self, name: &str) -> Result<List<'a>> {
        self.member(name, |value| value.as_list())
    }

    /// The values of a list, as what `convert` makes of each.
    fn values<T>(self, name: &str, convert: impl Fn(Value<'a>) -> Option<T>) -> Result<Vec<T>> {
        self.member(name, |value| value.as_list()?.iter().map(convert).collect())
    }

    /// A list of other objects or of parts, none of which may be missing.
    pub fn objects(self, name: &str) -> Result<Vec<Object<'a>>> {
        self.values(name, |value| value.as_object())
    }

    /// A list of whole numbers.
    pub fn integers(self, name: &str) -> Result<Vec<i64>> {
        self.values(name, |value| value.as_integer())
    }

    /// A list of numbers that count or measure something, so that none is negative.
    pub fn counts(self, name: &str) -> Result<Vec<usize>> {
        self.values(name, |value| usize::try_from(value.as_integer()?).ok())
    }

    /// A list of numbers with fractions.
    pub fn reals(self, name: &str) -> Result<Vec<f32>> {
        self.values(name, |value| value.as_real())
    }

    /// A list of four numbers each.
    pub fn vectors(self, name: &str) -> Result<Vec<Vec4>> {
        self.values(name, |value| value.as_vector())
    }

    /// A list of rotations.
    pub fn rotations(self, name: &str) -> Result<Vec<Quat>> {
        self.values(name, |value| if let Value::Quaternion(rotation) = value { Some(rotation) } else { None })
    }

    /// A list of texts.
    pub fn texts(self, name: &str) -> Result<Vec<String>> {
        self.values(name, |value| text(&value))
    }

    /// An error about this object.
    pub fn invalid(self, problem: impl Into<String>) -> Error {
        Error::Invalid { position: self.0.place(), problem: problem.into() }
    }
}

fn text(value: &Value) -> Option<String> {
    if let Value::Text(text) = value { Some(text.as_deref().unwrap_or_default().to_owned()) } else { None }
}
