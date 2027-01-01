//! Looks at objects in a file whose links and lists have been checked.

use std::{borrow::Cow, fmt};

use glam::{Quat, Vec3, Vec4};

use super::{Class, Entry, Kind, Member, Packfile};
use crate::reader::text;

/// An object in a [`Packfile`], or a part of one that has members of its own.
#[derive(Clone, Copy)]
pub struct Object<'a> {
    pub(super) file: &'a Packfile<'a>,
    pub(super) place: usize,
    name: &'a str,
    signature: u32,
    class: Option<&'static Class>,
}

/// Some values of the same kind, one after another.
#[derive(Clone, Copy)]
pub struct List<'a> {
    file: &'a Packfile<'a>,
    place: usize,
    count: usize,
    kind: Kind,
}

/// What a member of an [`Object`] holds.
#[derive(Clone, Debug)]
pub enum Value<'a> {
    /// Yes or no.
    Bool(bool),
    /// A number that could be negative.
    Signed(i64),
    /// A number that could not.
    Unsigned(u64),
    /// A number with a fraction.
    Real(f32),
    /// Four numbers, of which a place or a direction uses three.
    Vector(Vec4),
    /// A rotation.
    Quaternion(Quat),
    /// Three columns.
    Matrix3([Vec4; 3]),
    /// Four columns. The last one is the place.
    Matrix4([Vec4; 4]),
    /// A place, a rotation and a size.
    Pose {
        /// The place.
        translation: Vec3,
        /// The rotation.
        rotation: Quat,
        /// The size along each axis.
        scale: Vec3,
    },
    /// Text. Nothing is not the same as an empty one.
    Text(Option<Cow<'a, str>>),
    /// Another object, or none.
    Link(Option<Object<'a>>),
    /// A part with members of its own.
    Struct(Object<'a>),
    /// Several values.
    List(List<'a>),
    /// Something that only the running game uses.
    Unsaved,
}

impl<'a> Object<'a> {
    pub(super) fn listed(file: &'a Packfile<'a>, entry: &Entry<'a>) -> Self {
        Self { file, place: entry.place, name: entry.name, signature: entry.signature, class: entry.class }
    }

    pub(super) fn part(file: &'a Packfile<'a>, place: usize, class: &'static Class) -> Self {
        Self { file, place, name: class.name, signature: class.signature, class: Some(class) }
    }

    /// Where it is, which tells it from other objects of the same file.
    pub fn place(&self) -> usize {
        self.place
    }

    /// The name of its class.
    pub fn class_name(&self) -> &'a str {
        self.name
    }

    /// The signature that the file has for its class. [`Class::signature`] should be the same.
    pub fn signature(&self) -> u32 {
        self.signature
    }

    /// Its class. Without it nothing is known about the object but its [`bytes`](Self::bytes).
    pub fn class(&self) -> Option<&'static Class> {
        self.class
    }

    /// Whether it has this class or one that extends it.
    pub fn is_a(&self, class: &str) -> bool {
        self.class.map_or(self.name == class, |own| own.is_a(class))
    }

    /// Its own bytes, without what its lists and links refer to.
    ///
    /// If its class is not known, they go on to the next object.
    pub fn bytes(&self) -> &'a [u8] {
        let end = self.class.map_or_else(|| self.file.end_of(self.place), |class| self.place + class.size);
        &self.file.data[self.place..end]
    }

    /// Its members with their values, those of the first ancestor first.
    pub fn members(&self) -> impl Iterator<Item = (&'static Member, Value<'a>)> {
        let Self { file, place, .. } = *self;
        let mut classes: Vec<_> = self.class.into_iter().flat_map(Class::ancestry).collect();
        classes.reverse();
        let members = classes.into_iter().flat_map(|class| class.members);
        members.map(move |member| (member, Value::at(file, place + member.offset, member.kind)))
    }

    /// The value of a member, or nothing if the class has no such member.
    pub fn get(&self, member: &str) -> Option<Value<'a>> {
        let mut members = self.class?.ancestry().flat_map(|class| class.members);
        let member = members.find(|found| found.name == member)?;
        Some(Value::at(self.file, self.place + member.offset, member.kind))
    }
}

impl fmt::Debug for Object<'_> {
    /// Shows only what it is, as objects can refer to each other in circles.
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{} at {:#x}", self.name, self.place)
    }
}

impl<'a> List<'a> {
    /// How many values there are.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// What each of them is.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// One of the values.
    pub fn get(&self, index: usize) -> Option<Value<'a>> {
        (index < self.count).then(|| Value::at(self.file, self.place + index * self.kind.size(), self.kind))
    }

    /// All values.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Value<'a>> + use<'a> {
        let list = *self;
        (0..self.count).map(move |index| Value::at(list.file, list.place + index * list.kind.size(), list.kind))
    }

    /// The values as the file has them, for large lists of numbers.
    pub fn bytes(&self) -> &'a [u8] {
        &self.file.data[self.place..self.place + self.count * self.kind.size()]
    }
}

impl<'a> IntoIterator for List<'a> {
    type Item = Value<'a>;
    type IntoIter = Box<dyn Iterator<Item = Value<'a>> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

impl fmt::Debug for List<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.debug_list().entries(self.iter()).finish()
    }
}

impl<'a> Value<'a> {
    /// Looks at a value. The walk through the file has made sure that it is there, with all that it refers to.
    pub(super) fn at(file: &'a Packfile<'a>, place: usize, kind: Kind) -> Self {
        let real = |place| f32::from_le_bytes(file.array(place));
        let vector = |place| Vec4::from_array([0, 4, 8, 12].map(|offset| real(place + offset)));
        match kind {
            Kind::Bool => Self::Bool(file.data[place] != 0),
            Kind::I8 => Self::Signed(i8::from_le_bytes(file.array(place)).into()),
            Kind::U8 => Self::Unsigned(file.data[place].into()),
            Kind::I16 => Self::Signed(i16::from_le_bytes(file.array(place)).into()),
            Kind::U16 => Self::Unsigned(u16::from_le_bytes(file.array(place)).into()),
            Kind::I32 => Self::Signed(i32::from_le_bytes(file.array(place)).into()),
            Kind::U32 => Self::Unsigned(u32::from_le_bytes(file.array(place)).into()),
            Kind::I64 => Self::Signed(i64::from_le_bytes(file.array(place))),
            Kind::U64 => Self::Unsigned(u64::from_le_bytes(file.array(place))),
            Kind::Real => Self::Real(real(place)),
            Kind::Half => {
                let [low, high] = file.array(place);
                Self::Real(f32::from_le_bytes([0, 0, low, high]))
            }
            Kind::Vector => Self::Vector(vector(place)),
            Kind::Quaternion => Self::Quaternion(Quat::from_vec4(vector(place))),
            Kind::Matrix3 => Self::Matrix3([0, 16, 32].map(|offset| vector(place + offset))),
            Kind::Matrix4 => Self::Matrix4([0, 16, 32, 48].map(|offset| vector(place + offset))),
            Kind::Pose => Self::Pose {
                translation: vector(place).truncate(),
                rotation: Quat::from_vec4(vector(place + 16)),
                scale: vector(place + 32).truncate(),
            },
            Kind::Text => Self::Text(file.near_link(place).map(|target| text(&file.data[target..]))),
            Kind::Link(_) | Kind::AnyLink => Self::Link(file.far_link(place).and_then(|target| file.object_at(target))),
            Kind::Struct(class) => Self::Struct(Object::part(file, place, class)),
            Kind::Array(kind) => {
                let (place, count) = file.array_at(place);
                Self::List(List { file, place, count, kind: *kind })
            }
            Kind::NearArray(kind) => {
                let (place, count) = file.near_array_at(place);
                Self::List(List { file, place, count, kind: *kind })
            }
            Kind::Several(count, kind) => Self::List(List { file, place, count, kind: *kind }),
            Kind::Unsaved(_) | Kind::UnsavedArray => Self::Unsaved,
        }
    }

    /// The number, if it is one without a fraction.
    pub fn as_integer(&self) -> Option<i64> {
        match *self {
            Self::Signed(number) => Some(number),
            Self::Unsigned(number) => i64::try_from(number).ok(),
            _ => None,
        }
    }

    /// The number, if it is one with a fraction.
    pub fn as_real(&self) -> Option<f32> {
        match *self {
            Self::Real(number) => Some(number),
            _ => None,
        }
    }

    /// The four numbers of a vector.
    pub fn as_vector(&self) -> Option<Vec4> {
        match *self {
            Self::Vector(vector) => Some(vector),
            _ => None,
        }
    }

    /// The object that this is or refers to.
    pub fn as_object(&self) -> Option<Object<'a>> {
        match *self {
            Self::Link(object) => object,
            Self::Struct(object) => Some(object),
            _ => None,
        }
    }

    /// The values of a list.
    pub fn as_list(&self) -> Option<List<'a>> {
        match *self {
            Self::List(list) => Some(list),
            _ => None,
        }
    }
}

impl Packfile<'_> {
    /// Some bytes, which must be there.
    pub(super) fn array<const N: usize>(&self, place: usize) -> [u8; N] {
        let mut bytes = [0; N];
        bytes.copy_from_slice(&self.data[place..place + N]);
        bytes
    }

    /// What the link at a place refers to, if there is one.
    pub(super) fn near_link(&self, place: usize) -> Option<usize> {
        find(&self.near_links, place)
    }

    /// The same for links to other objects.
    pub(super) fn far_link(&self, place: usize) -> Option<usize> {
        find(&self.far_links, place)
    }

    /// Where the values of a list are that is described at a place, and how many.
    ///
    /// After the link, which is empty in files, comes the count.
    pub(super) fn array_at(&self, place: usize) -> (usize, usize) {
        const COUNT: usize = 8;
        let count = u32::from_le_bytes(self.array(place + COUNT));
        (self.near_link(place).unwrap_or(0), count as usize)
    }

    /// The same for a list near its object: the count, and how far away the values are from here.
    pub(super) fn near_array_at(&self, place: usize) -> (usize, usize) {
        let count = u16::from_le_bytes(self.array(place));
        let distance = u16::from_le_bytes(self.array(place + 2));
        (place + usize::from(distance), count.into())
    }
}

fn find(links: &[(usize, usize)], place: usize) -> Option<usize> {
    links.binary_search_by_key(&place, |&(place, _)| place).ok().map(|index| links[index].1)
}
