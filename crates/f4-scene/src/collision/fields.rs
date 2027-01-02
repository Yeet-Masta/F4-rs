//! Members of Havok's objects, which have to be there.

use f4_core::maths::Transform;
use f4_formats::{
    Error, Result,
    hkx::{List, Object, Value},
};
use f4_physics::METER;
use glam::{Mat3, Quat, Vec3};

use super::unit;

/// An object, whose members are found by Havok's names.
#[derive(Clone, Copy, Debug)]
pub struct Fields<'a>(pub Object<'a>);

/// Says that an object is not what it should be.
pub fn invalid(object: &Object, problem: &str) -> Error {
    Error::Invalid { position: object.place(), problem: format!("{}: {problem}", object.class_name()) }
}

impl<'a> Fields<'a> {
    /// A member, if `read` makes something of it.
    fn member<T>(self, name: &str, read: impl FnOnce(Value<'a>) -> Option<T>) -> Result<T> {
        self.0.get(name).and_then(read).ok_or_else(|| invalid(&self.0, &format!("there is no {name}")))
    }

    pub fn number(self, name: &str) -> Result<usize> {
        self.member(name, |value| value.as_integer()?.try_into().ok())
    }

    /// A number that can be negative, or flags.
    pub fn integer(self, name: &str) -> Result<i64> {
        self.member(name, |value| value.as_integer())
    }

    pub fn real(self, name: &str) -> Result<f32> {
        self.member(name, |value| value.as_real())
    }

    pub fn flag(self, name: &str) -> Result<bool> {
        self.member(name, |value| match value {
            Value::Bool(flag) => Some(flag),
            number => number.as_integer().map(|number| number != 0),
        })
    }

    pub fn vector(self, name: &str) -> Result<Vec3> {
        self.member(name, |value| value.as_vector().map(|vector| vector.truncate()))
    }

    pub fn rotation(self, name: &str) -> Result<Quat> {
        self.member(name, |value| if let Value::Quaternion(rotation) = value { Some(unit(rotation)) } else { None })
    }

    /// A rotation that is there as its three axes.
    pub fn axes(self, name: &str) -> Result<Mat3> {
        self.member(name, |value| {
            let Value::Matrix3(axes) = value else { return None };
            Some(Mat3::from_cols(axes[0].truncate(), axes[1].truncate(), axes[2].truncate()))
        })
    }

    /// A place and a rotation, whose place is in units of the game then.
    pub fn place(self, name: &str) -> Result<Transform> {
        self.member(name, |value| {
            let Value::Matrix4([x, y, z, place]) = value else { return None };
            let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
            Some(Transform { rotation, translation: place.truncate() * METER, scale: 1.0 })
        })
    }

    /// An object that it refers to.
    pub fn link(self, name: &str) -> Result<Self> {
        self.member(name, |value| value.as_object().map(Self))
    }

    /// The same, if it does.
    pub fn optional_link(self, name: &str) -> Result<Option<Self>> {
        self.member(name, |value| if let Value::Link(object) = value { Some(object.map(Self)) } else { None })
    }

    pub fn list(self, name: &str) -> Result<List<'a>> {
        self.member(name, |value| value.as_list())
    }

    /// The objects in a list.
    pub fn structs(self, name: &str) -> Result<impl ExactSizeIterator<Item = Result<Self>> + use<'a>> {
        let object = self.0;
        let list = self.list(name)?;
        Ok(list.iter().map(move |value| {
            value.as_object().map(Self).ok_or_else(|| invalid(&object, "a list has something other than objects"))
        }))
    }

    /// One of the objects in a list.
    pub fn at(self, name: &str, index: usize) -> Result<Self> {
        let object = self.list(name)?.get(index).and_then(|value| value.as_object());
        object.map(Self).ok_or_else(|| invalid(&self.0, &format!("there is no number {index} in {name}")))
    }

    /// The points in a list, in units of the game.
    pub fn points(self, name: &str) -> Result<Vec<Vec3>> {
        let points = self.list(name)?.iter().map(|value| Some(value.as_vector()?.truncate() * METER));
        points.collect::<Option<_>>().ok_or_else(|| invalid(&self.0, &format!("{name} has no points")))
    }

    /// The numbers in a list of them, each of which has `N` bytes.
    pub fn numbers<const N: usize, T>(self, name: &str, read: impl Fn([u8; N]) -> T) -> Result<Vec<T>> {
        let list = self.list(name)?;
        if list.kind().size() != N {
            return Err(invalid(&self.0, &format!("{name} has other numbers")));
        }
        Ok(list.bytes().as_chunks().0.iter().map(|&bytes| read(bytes)).collect())
    }
}
