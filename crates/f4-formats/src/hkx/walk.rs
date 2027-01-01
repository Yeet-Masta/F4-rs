//! Goes through everything in a file once, and makes sure that it is what the classes say.

use std::ops::Range;

use super::{Class, Kind, Object, Packfile};
use crate::{Error, Result};

/// The first ancestor of all classes with virtual functions. All that it has is their address in the running game.
const WITH_FUNCTIONS: &str = "hkBaseObject";

/// The way through a file.
struct Walk<'a, F> {
    file: &'a Packfile<'a>,
    /// Gets the place of each value.
    visit: F,
    /// How many more bytes lists can have. They share nothing, so all of them together fit into the file. This also
    /// ends the walk through a broken file whose lists contain each other.
    left: usize,
    /// How many links belong to members so far.
    links: usize,
}

impl Packfile<'_> {
    /// Calls `visit` with the place of everything that a member stands for, and checks it.
    pub(super) fn walk(&self, visit: &mut impl FnMut(Range<usize>)) -> Result<()> {
        let mut walk = Walk { file: self, visit, left: self.data.len(), links: 0 };
        for object in self.objects() {
            let end = self.end_of(object.place);
            let size = object.class().map_or(end.saturating_sub(object.place), |class| class.size);
            if !object.place.checked_add(size).is_some_and(|own_end| own_end <= end) {
                return Err(invalid(object.place, format!("{object:?} goes on after its end")));
            }
            if object.class().is_some() {
                walk.object(object)?;
            } else {
                (walk.visit)(object.place..end);
                walk.links += count_in(&self.near_links, object.place..end);
                walk.links += count_in(&self.far_links, object.place..end);
            }
        }
        let links = self.near_links.len() + self.far_links.len();
        if walk.links != links {
            return Err(invalid(0, format!("members have {} of {links} links", walk.links)));
        }
        Ok(())
    }
}

impl<'a, F: FnMut(Range<usize>)> Walk<'a, F> {
    /// Checks the members of an object whose own bytes are known to be there.
    fn object(&mut self, object: Object<'a>) -> Result<()> {
        for class in object.class().into_iter().flat_map(Class::ancestry) {
            if class.name == WITH_FUNCTIONS {
                self.empty(object.place..object.place + class.size);
            }
            for member in class.members {
                self.value(object.place + member.offset, member.kind).map_err(|error| match error {
                    Error::Invalid { position, problem } => {
                        Error::Invalid { position, problem: format!("{}: {problem}", member.name) }
                    }
                    other => other,
                })?;
            }
        }
        Ok(())
    }

    /// Checks a value whose own bytes are known to be there.
    fn value(&mut self, place: usize, kind: Kind) -> Result<()> {
        let own = place..place + kind.size();
        match kind {
            Kind::Struct(class) => self.object(Object::part(self.file, place, class))?,
            Kind::Several(count, kind) => self.values(place, count, *kind)?,
            Kind::Unsaved(_) => self.empty(own),
            Kind::UnsavedArray => self.array(place, 0),
            Kind::Text => {
                if let Some(target) = self.file.near_link(place) {
                    self.links += 1;
                    let text = self.file.data.get(target..).unwrap_or_default();
                    let length = text.iter().position(|&byte| byte == 0);
                    let length = length.ok_or_else(|| invalid(place, "text without an end"))?;
                    (self.visit)(target..target + length + 1);
                }
                self.empty(own);
            }
            Kind::Link(class) => {
                if let Some(target) = self.link(place)?
                    && target.class().is_some()
                    && !target.is_a(class)
                {
                    return Err(invalid(place, format!("{target:?} instead of {class}")));
                }
                self.empty(own);
            }
            Kind::AnyLink => {
                self.link(place)?;
                self.empty(own);
            }
            Kind::Array(kind) => {
                let (values, count) = self.file.array_at(place);
                match self.file.near_link(place) {
                    Some(_) => self.links += 1,
                    None if count > 0 => return Err(invalid(place, "a list without its values")),
                    None => {}
                }
                self.array(place, count);
                self.list(place, values, count, *kind)?;
            }
            Kind::NearArray(kind) => {
                let (values, count) = self.file.near_array_at(place);
                (self.visit)(own);
                self.list(place, values, count, *kind)?;
            }
            Kind::Bool
            | Kind::I8
            | Kind::U8
            | Kind::I16
            | Kind::U16
            | Kind::I32
            | Kind::U32
            | Kind::I64
            | Kind::U64
            | Kind::Real
            | Kind::Half
            | Kind::Vector
            | Kind::Quaternion
            | Kind::Matrix3
            | Kind::Matrix4
            | Kind::Pose => (self.visit)(own),
        }
        Ok(())
    }

    /// Visits bytes that the game fills when it runs, if they are empty as they should be.
    fn empty(&mut self, place: Range<usize>) {
        if self.file.data[place.clone()].iter().all(|&byte| byte == 0) {
            (self.visit)(place);
        }
    }

    /// Visits the description of an array: an address that is filled in later, how many values there are and for how many
    /// there is room.
    fn array(&mut self, place: usize, count: usize) {
        /// Marks room that the array does not own, as it is a part of the file.
        const NOT_OWNED: usize = 0x8000_0000;
        const COUNT: usize = 8;
        const ROOM: usize = 12;
        const END: usize = 16;

        self.empty(place..place + COUNT);
        let [stored, room] = [COUNT, ROOM].map(|offset| u32::from_le_bytes(self.file.array(place + offset)) as usize);
        if (stored, room) == (count, count | NOT_OWNED) {
            (self.visit)(place + COUNT..place + END);
        }
    }

    /// The object that the link at a place refers to.
    fn link(&mut self, place: usize) -> Result<Option<Object<'a>>> {
        let Some(target) = self.file.far_link(place) else { return Ok(None) };
        self.links += 1;
        let object = self.file.object_at(target);
        object.map(Some).ok_or_else(|| invalid(place, format!("a link to {target:#x}, where no object is")))
    }

    /// Checks the values of a list that is described at `place`.
    fn list(&mut self, place: usize, values: usize, count: usize, kind: Kind) -> Result<()> {
        let size = count.checked_mul(kind.size()).filter(|&size| size <= self.left);
        let size = size.filter(|&size| values.checked_add(size).is_some_and(|end| end <= self.file.data.len()));
        let size = size.ok_or_else(|| invalid(place, format!("a list with {count} values")))?;
        self.left -= size;
        self.values(values, count, kind)
    }

    fn values(&mut self, place: usize, count: usize, kind: Kind) -> Result<()> {
        if kind.is_plain() {
            (self.visit)(place..place + count * kind.size());
            return Ok(());
        }
        (0..count).try_for_each(|index| self.value(place + index * kind.size(), kind))
    }
}

/// How many links are in this part of the file.
fn count_in(links: &[(usize, usize)], part: Range<usize>) -> usize {
    let before = |end| links.partition_point(|&(place, _)| place < end);
    before(part.end) - before(part.start)
}

fn invalid(position: usize, problem: impl Into<String>) -> Error {
    Error::Invalid { position, problem: problem.into() }
}
