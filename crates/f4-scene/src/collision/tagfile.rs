//! Reads what Havok writes as a "binary tagfile": objects with a description of their classes.
//!
//! Only the finer ground of some cells is in this format. Everything else has [`f4_formats::hkx`], whose classes have to
//! be known before.

use f4_formats::{Error, Result, reader::Reader};
use glam::Vec4;

/// An object, as the names of its members with their values. Members that the file leaves out are 0, empty or no object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Object {
    /// The name of its class.
    pub class: String,
    members: Vec<(String, Value)>,
}

/// What a member of an [`Object`] can be.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Integer(i64),
    Real(f32),
    Vector(Vec4),
    Text(String),
    /// Refers to one of the objects of the file. 0 is none.
    Link(usize),
    Object(Object),
    List(Vec<Self>),
}

/// What a class says about a member.
#[derive(Clone, Debug)]
struct Member {
    name: String,
    kind: Kind,
}

/// What a member is.
#[derive(Clone, Debug)]
enum Kind {
    /// Nothing that files have.
    Nothing,
    Byte,
    Integer,
    Real,
    Vector,
    Text,
    Link,
    /// An object that is a part of this one, by the name of its class.
    Object(String),
    List(Box<Self>),
}

#[derive(Clone, Debug)]
struct Class {
    name: String,
    /// Those of its parents come first.
    members: Vec<Member>,
}

/// Reads the objects of a file. The first one is what the file is about. Links count them from 1.
///
/// # Errors
///
/// If it is no such file.
pub fn read(data: &[u8]) -> Result<Vec<Object>> {
    File { reader: Reader::new(data), texts: Vec::new(), classes: Vec::new(), room: data.len() }.read()
}

impl Object {
    /// A member, unless the file leaves it out.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.members.iter().find(|(own, _)| own == name).map(|(_, value)| value)
    }

    /// A whole number, or 0.
    pub fn integer(&self, name: &str) -> i64 {
        self.get(name).and_then(Value::as_integer).unwrap_or(0)
    }

    /// A number, or 0.
    pub fn real(&self, name: &str) -> f32 {
        if let Some(&Value::Real(number)) = self.get(name) { number } else { 0.0 }
    }

    /// A vector, or 0.
    pub fn vector(&self, name: &str) -> Vec4 {
        if let Some(&Value::Vector(vector)) = self.get(name) { vector } else { Vec4::ZERO }
    }

    /// The number of the object that it refers to, which is 0 for none.
    pub fn link(&self, name: &str) -> usize {
        if let Some(&Value::Link(object)) = self.get(name) { object } else { 0 }
    }

    /// A list, which can be empty.
    pub fn list(&self, name: &str) -> &[Value] {
        if let Some(Value::List(list)) = self.get(name) { list } else { &[] }
    }

    /// The objects in a list.
    pub fn objects(&self, name: &str) -> impl Iterator<Item = &Self> {
        self.list(name).iter().filter_map(|value| if let Value::Object(object) = value { Some(object) } else { None })
    }
}

impl Value {
    /// A whole number, if it is one.
    pub fn as_integer(&self) -> Option<i64> {
        if let Self::Integer(number) = self { Some(*number) } else { None }
    }
}

struct File<'a> {
    reader: Reader<'a>,
    /// The texts so far. Later ones refer to them.
    texts: Vec<String>,
    classes: Vec<Class>,
    /// How many objects can still be in lists. Those without members take no data, so a broken file could have any number.
    room: usize,
}

impl File<'_> {
    /// Objects in objects in the game's files are not deeper than this.
    const DEEPEST: u32 = 16;

    fn read(mut self) -> Result<Vec<Object>> {
        const MAGIC: [u32; 2] = [0xcab0_0d1e, 0xd011_face];
        const VERSION: i64 = 5;
        /// What can come next.
        mod tag {
            pub const FILE: i64 = 1;
            pub const CLASS: i64 = 2;
            pub const OBJECT: i64 = 4;
            pub const END: i64 = 7;
        }

        if self.reader.read::<[u32; 2]>()? != MAGIC {
            return Err(Error::Invalid { position: 0, problem: "this is no tagfile".into() });
        }
        let mut objects = Vec::new();
        loop {
            match self.integer()? {
                tag::FILE => {
                    let version = self.integer()?;
                    if version != VERSION {
                        return Err(self.reader.invalid(format!("tagfiles of version {version} are not known")));
                    }
                    // The version of Havok.
                    self.text()?;
                    let [_, platforms] = self.reader.read::<[u16; 2]>()?;
                    self.reader.list::<u16>(platforms.into())?;
                }
                tag::CLASS => {
                    let class = self.class()?;
                    self.classes.push(class);
                }
                tag::OBJECT => {
                    let class = self.count()?;
                    let object = self.object(class, 0)?;
                    objects.push(object);
                }
                tag::END => break,
                other => return Err(self.reader.invalid(format!("unknown tag {other}"))),
            }
        }
        self.reader.finish()?;
        Ok(objects)
    }

    /// A whole number. The lowest bit says whether it is less than 0, and the highest one of each byte whether another
    /// byte follows.
    fn integer(&mut self) -> Result<i64> {
        const MORE: u8 = 0x80;
        let first: u8 = self.reader.read()?;
        let mut number = u64::from(first & !MORE) >> 1;
        let mut byte = first;
        let mut bits = 6;
        while byte & MORE != 0 {
            byte = self.reader.read()?;
            let part = u64::from(byte & !MORE);
            number |= part.checked_shl(bits).ok_or_else(|| self.reader.invalid("a number is too long"))?;
            bits += 7;
        }
        let number = number as i64;
        Ok(if first & 1 == 0 { number } else { number.wrapping_neg() })
    }

    /// A number of something, or the place of something in a list.
    fn count(&mut self) -> Result<usize> {
        let number = self.integer()?;
        usize::try_from(number).map_err(|_| self.reader.invalid(format!("there cannot be {number}")))
    }

    /// A text, or the place of an earlier one as a number below 0.
    fn text(&mut self) -> Result<String> {
        /// The first two are no text at all.
        const BUILT_IN: usize = 2;
        let length = self.integer()?;
        if let Ok(length @ 1..) = usize::try_from(length) {
            let text = String::from_utf8_lossy(self.reader.bytes(length)?).into_owned();
            self.texts.push(text.clone());
            return Ok(text);
        }
        let Some(place) = (length.unsigned_abs() as usize).checked_sub(BUILT_IN) else { return Ok(String::new()) };
        self.texts.get(place).cloned().ok_or_else(|| self.reader.invalid(format!("there is no text {place}")))
    }

    fn class(&mut self) -> Result<Class> {
        let name = self.text()?;
        let _version = self.integer()?;
        let parent = self.count()?;
        let count = self.count()?;
        // Classes count from 1, too.
        let mut members = match parent.checked_sub(1) {
            Some(parent) => self.class_at(parent)?.members.clone(),
            None => Vec::new(),
        };
        for _ in 0..count {
            members.push(Member { name: self.text()?, kind: self.kind()? });
        }
        Ok(Class { name, members })
    }

    fn class_at(&self, place: usize) -> Result<&Class> {
        self.classes.get(place).ok_or_else(|| self.reader.invalid(format!("there is no class {place}")))
    }

    fn kind(&mut self) -> Result<Kind> {
        const IS_LIST: i64 = 16;
        let number = self.integer()?;
        let kind = match number & !IS_LIST {
            0 => Kind::Nothing,
            1 => Kind::Byte,
            2 => Kind::Integer,
            3 => Kind::Real,
            4 => Kind::Vector,
            8 => {
                // The name of its class, which the object says itself.
                self.text()?;
                Kind::Link
            }
            9 => Kind::Object(self.text()?),
            10 => Kind::Text,
            _ => return Err(self.reader.invalid(format!("members of the kind {number} are not known"))),
        };
        Ok(if number & IS_LIST == 0 { kind } else { Kind::List(Box::new(kind)) })
    }

    /// Which of a number of members are there: a bit for each.
    fn present(&mut self, count: usize) -> Result<Vec<bool>> {
        let bits = self.reader.bytes(count.div_ceil(8))?;
        Ok((0..count).map(|member| bits[member / 8] >> (member % 8) & 1 != 0).collect())
    }

    /// An object of the class with a number, which counts from 1.
    fn object(&mut self, class: usize, depth: u32) -> Result<Object> {
        if depth > Self::DEEPEST {
            return Err(self.reader.invalid("objects are in each other without an end"));
        }
        let Class { name, members } = self.class_at(class.wrapping_sub(1))?.clone();
        let present = self.present(members.len())?;
        let mut object = Object { class: name, members: Vec::new() };
        for (Member { name, kind }, _) in members.into_iter().zip(present).filter(|(_, is_there)| *is_there) {
            object.members.push((name, self.value(&kind, depth)?));
        }
        Ok(object)
    }

    fn value(&mut self, kind: &Kind, depth: u32) -> Result<Value> {
        Ok(match kind {
            Kind::Nothing => return Err(self.reader.invalid("a member has a value that it cannot have")),
            Kind::Byte => Value::Integer(self.reader.read::<u8>()?.into()),
            Kind::Integer => Value::Integer(self.integer()?),
            Kind::Real => Value::Real(self.reader.read()?),
            Kind::Vector => Value::Vector(Vec4::from_array(self.reader.read()?)),
            Kind::Text => Value::Text(self.text()?),
            Kind::Link => Value::Link(self.count()?),
            Kind::Object(class) => Value::Object(self.object(self.number_of(class)?, depth + 1)?),
            Kind::List(of) => {
                let count = self.count()?;
                Value::List(self.values(of, count, depth + 1)?)
            }
        })
    }

    /// The number of a class with a name.
    fn number_of(&self, name: &str) -> Result<usize> {
        let place = self.classes.iter().position(|class| class.name == name);
        place.map(|place| place + 1).ok_or_else(|| self.reader.invalid(format!("there is no class {name}")))
    }

    /// The values of a list. Those of objects stand member by member: first this one of all, and then the next one.
    fn values(&mut self, kind: &Kind, count: usize, depth: u32) -> Result<Vec<Value>> {
        if count > self.reader.left() {
            return Err(self.reader.invalid(format!("{count} values are more than there is data")));
        }
        match kind {
            Kind::Integer if count > 0 => {
                // How many bytes each has in memory.
                self.integer()?;
            }
            Kind::Vector if count > 0 => {
                let numbers = self.integer()?;
                if numbers != 4 {
                    return Err(self.reader.invalid(format!("vectors of {numbers} numbers are not known")));
                }
            }
            Kind::Object(class) => return self.objects(class, count, depth),
            Kind::Nothing
            | Kind::Integer
            | Kind::Vector
            | Kind::Byte
            | Kind::Real
            | Kind::Text
            | Kind::Link
            | Kind::List(_) => {}
        }
        (0..count).map(|_| self.value(kind, depth)).collect()
    }

    fn objects(&mut self, class: &str, count: usize, depth: u32) -> Result<Vec<Value>> {
        if depth > Self::DEEPEST {
            return Err(self.reader.invalid("lists are in each other without an end"));
        }
        let room = self.room.checked_sub(count);
        self.room = room.ok_or_else(|| self.reader.invalid("there are more objects than there is data"))?;
        let Class { name, members } = self.class_at(self.number_of(class)? - 1)?.clone();
        let present = self.present(members.len())?;
        let mut objects = vec![Object { class: name, members: Vec::new() }; count];
        for (Member { name, kind }, _) in members.into_iter().zip(present).filter(|(_, is_there)| *is_there) {
            let values = self.values(&kind, count, depth + 1)?;
            for (object, value) in objects.iter_mut().zip(values) {
                object.members.push((name.clone(), value));
            }
        }
        Ok(objects.into_iter().map(Value::Object).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with a class `A`, a class `B` that builds on it, and an object of `B`.
    ///
    /// Numbers are as the format has them: twice their value, and one more if they are below 0.
    fn file() -> Vec<u8> {
        let mut data = vec![0x1e, 0x0d, 0xb0, 0xca, 0xce, 0xfa, 0x11, 0xd0];
        // A file of version 5 from Havok "x", with two platforms.
        data.extend([1 << 1, 5 << 1, 1 << 1, b'x', 21, 0, 2, 0, 1, 0, 2, 0]);
        // `A`, without a parent, has two members: the number `n` and the list `l` of numbers.
        data.extend([2 << 1, 1 << 1, b'A', 0, 0, 2 << 1]);
        data.extend([1 << 1, b'n', 2 << 1, 1 << 1, b'l', 18 << 1]);
        // `B` builds on the first class. It has an `A`, a list of `A`, a vector and a link to an `A`. The text `A` is the
        // second one of the file, before which two are built in.
        data.extend([2 << 1, 1 << 1, b'B', 0, 1 << 1, 4 << 1]);
        data.extend([1 << 1, b'a', 9 << 1, 3 << 1 | 1, 1 << 1, b's', 25 << 1, 3 << 1 | 1]);
        data.extend([1 << 1, b'v', 4 << 1, 1 << 1, b'o', 8 << 1, 3 << 1 | 1]);
        // An object of the second class that has all but `n`.
        data.extend([4 << 1, 2 << 1, 0b11_1110]);
        // `l` has 3 numbers of 4 bytes: 1, -64, which needs a second byte, and 300, which is 4 times 64 and 44.
        data.extend([3 << 1, 4 << 1, 1 << 1, 0x81, 1, 0x80 | 44 << 1, 4]);
        // `a` only has `n`, which is 7.
        data.extend([0b01, 7 << 1]);
        // `s` has two objects with `n`: 8 and 9.
        data.extend([2 << 1, 0b01, 4 << 1, 8 << 1, 9 << 1]);
        data.extend([1.0_f32, 2.0, 3.0, 4.0].iter().flat_map(|number| number.to_le_bytes()));
        data.extend([1 << 1, 7 << 1]);
        data
    }

    #[test]
    fn reads_objects_by_the_classes_of_the_file() {
        let objects = read(&file()).unwrap();
        let [object] = &objects[..] else { panic!("{objects:?}") };
        assert_eq!((&*object.class, object.get("n"), object.integer("n")), ("B", None, 0));
        assert_eq!(object.list("l"), [1, -64, 300].map(Value::Integer));
        let Some(Value::Object(inner)) = object.get("a") else { panic!("{object:?}") };
        assert_eq!((&*inner.class, inner.integer("n")), ("A", 7));
        assert_eq!(object.objects("s").map(|inner| inner.integer("n")).collect::<Vec<_>>(), [8, 9]);
        assert_eq!((object.vector("v"), object.link("o")), (Vec4::new(1.0, 2.0, 3.0, 4.0), 1));
    }

    #[test]
    fn broken_files_are_errors() {
        let file = file();
        for length in 0..file.len() {
            assert!(read(&file[..length]).is_err(), "{length} bytes");
        }
        // Whatever a byte is, reading comes to an end.
        for place in 0..file.len() {
            for byte in 0..=u8::MAX {
                let mut broken = file.clone();
                broken[place] = byte;
                _ = read(&broken);
            }
        }
    }
}
