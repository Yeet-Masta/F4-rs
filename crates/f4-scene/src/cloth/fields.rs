//! Members of Havok's objects for cloth, which have to be there.

use f4_formats::{
    Error, Result,
    hkx::{Object, Value},
};
use glam::{Affine3A, Mat3A, Vec3, Vec4};

/// An object, whose members are found by Havok's names.
#[derive(Clone, Copy, Debug)]
pub struct Fields<'a>(pub Object<'a>);

/// Something of which an object names one by its number.
#[derive(Clone, Copy, Debug)]
pub struct Count {
    pub of: &'static str,
    pub count: usize,
}

impl<'a> Fields<'a> {
    /// Says that this object is not what it should be.
    pub fn invalid(self, problem: &str) -> Error {
        Error::Invalid { position: self.0.place(), problem: format!("{}: {problem}", self.0.class_name()) }
    }

    /// A member, if `read` makes something of it.
    fn member<T>(self, name: &str, read: impl FnOnce(Value<'a>) -> Option<T>) -> Result<T> {
        self.0.get(name).and_then(read).ok_or_else(|| self.invalid(&format!("there is no {name}")))
    }

    /// The values of a list.
    fn values<T>(self, name: &str, read: impl Fn(Value<'a>) -> Option<T>) -> Result<Vec<T>> {
        self.member(name, |value| value.as_list()?.iter().map(read).collect())
    }

    pub fn integer(self, name: &str) -> Result<i64> {
        self.member(name, |value| value.as_integer())
    }

    /// A number that is not negative.
    pub fn number(self, name: &str) -> Result<usize> {
        self.member(name, |value| value.as_integer()?.try_into().ok())
    }

    /// The same as a number of something, which there has to be.
    pub fn index(self, name: &str, of: Count) -> Result<usize> {
        self.check(self.number(name)?, of)
    }

    pub fn check(self, index: usize, of: Count) -> Result<usize> {
        if index < of.count { Ok(index) } else { Err(self.invalid(&format!("there is no {} {index}", of.of))) }
    }

    /// The same for what files count with 16 bits.
    pub fn short_index(self, name: &str, of: Count) -> Result<u16> {
        self.short(self.number(name)?, of)
    }

    pub fn short(self, index: usize, of: Count) -> Result<u16> {
        let index = self.check(index, of)?;
        u16::try_from(index).map_err(|_| self.invalid(&format!("{} {index} is too high", of.of)))
    }

    pub fn real(self, name: &str) -> Result<f32> {
        self.member(name, |value| value.as_real())
    }

    pub fn flag(self, name: &str) -> Result<bool> {
        self.member(name, |value| if let Value::Bool(flag) = value { Some(flag) } else { None })
    }

    pub fn text(self, name: &str) -> Result<String> {
        self.member(name, |value| {
            if let Value::Text(text) = value { Some(text.unwrap_or_default().into_owned()) } else { None }
        })
    }

    pub fn vector(self, name: &str) -> Result<Vec4> {
        self.member(name, |value| value.as_vector())
    }

    pub fn point(self, name: &str) -> Result<Vec3> {
        Ok(self.vector(name)?.truncate())
    }

    pub fn matrix(self, name: &str) -> Result<Affine3A> {
        self.member(name, matrix)
    }

    /// An object that it refers to, or a part of it.
    pub fn object(self, name: &str) -> Result<Self> {
        self.member(name, |value| value.as_object().map(Self))
    }

    pub fn objects(self, name: &str) -> Result<Vec<Self>> {
        self.values(name, |value| value.as_object().map(Self))
    }

    /// The only object in a list, as in all files of the game.
    pub fn only_object(self, name: &str) -> Result<Self> {
        match self.objects(name)?[..] {
            [object] => Ok(object),
            _ => Err(self.invalid(&format!("{name} has more or less than one object"))),
        }
    }

    pub fn integers(self, name: &str) -> Result<Vec<i64>> {
        self.values(name, |value| value.as_integer())
    }

    /// Numbers that are not negative.
    pub fn numbers(self, name: &str) -> Result<Vec<usize>> {
        self.values(name, |value| value.as_integer()?.try_into().ok())
    }

    pub fn reals(self, name: &str) -> Result<Vec<f32>> {
        self.values(name, |value| value.as_real())
    }

    pub fn points(self, name: &str) -> Result<Vec<Vec3>> {
        self.values(name, |value| Some(value.as_vector()?.truncate()))
    }

    pub fn matrices(self, name: &str) -> Result<Vec<Affine3A>> {
        self.values(name, matrix)
    }

    /// A `hkBitField`.
    pub fn bits(self, name: &str) -> Result<Vec<bool>> {
        let storage = self.object(name)?.object("storage")?;
        let words = storage.numbers("words")?;
        let bits = (0..storage.number("numBits")?).map(|bit| Some(words.get(bit / 32)? >> (bit % 32) & 1 != 0));
        bits.collect::<Option<_>>().ok_or_else(|| self.invalid(&format!("{name} has too few bits")))
    }
}

fn matrix(value: Value) -> Option<Affine3A> {
    let Value::Matrix4([x, y, z, place]) = value else { return None };
    let [x, y, z, place] = [x, y, z, place].map(Vec4::truncate);
    Some(Affine3A { matrix3: Mat3A::from_cols(x.into(), y.into(), z.into()), translation: place.into() })
}
