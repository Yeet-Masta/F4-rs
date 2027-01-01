//! Files of the physics and animation engine Havok (`.hkx`), which meshes and cloth have inside of them too.
//!
//! Such a file is a picture of Havok's objects in memory. It has the names of their classes, the objects, and lists of
//! the places where one refers to another. What an object's bytes mean is not in the file: [`Class`] has it.
//!
//! [`Packfile::read`] checks everything that is needed to look at any object safely. [`Object`], [`List`] and [`Value`]
//! then only look into the file's bytes, and copy nothing large.

mod class;
mod classes;
mod object;
mod walk;

use std::ops::Range;

pub use self::{
    class::{Class, Kind, Member},
    object::{List, Object, Value},
};
use crate::{Error, Result, reader::Reader};

/// A file of Havok.
///
/// Places in it are counted from the start of the section with the objects.
#[derive(Clone, Debug)]
pub struct Packfile<'a> {
    /// The section with the objects.
    data: &'a [u8],
    /// The objects by their places.
    entries: Vec<Entry<'a>>,
    /// Which of them has everything else.
    root: usize,
    /// Where values refer to data of the same object, and to which place, by the first.
    near_links: Vec<(usize, usize)>,
    /// The same for links to other objects.
    far_links: Vec<(usize, usize)>,
}

/// An object in the list of a file.
#[derive(Clone, Debug)]
struct Entry<'a> {
    place: usize,
    name: &'a str,
    signature: u32,
    /// Nothing for classes that the game does not know either.
    class: Option<&'static Class>,
}

/// Where the parts of a section are in the file.
struct Section<'a> {
    /// What it is for.
    contents: &'a [u8],
    near_links: &'a [u8],
    far_links: &'a [u8],
    objects: &'a [u8],
}

/// Fills up the lists of links and names.
const FILLER: u32 = u32::MAX;

impl<'a> Packfile<'a> {
    /// Reads a file.
    ///
    /// Objects of classes that are not known stay in the list, without members.
    ///
    /// # Errors
    ///
    /// If the data is no such file, is for another version of Havok or kind of computer, or if an object does not fit
    /// what its class stores.
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        let header = Header::read(&mut reader)?;
        let sections = (0..header.sections).map(|_| Section::read(&mut reader, data)).collect::<Result<Vec<_>>>()?;
        let section = |index: u32| sections.get(index as usize).ok_or_else(|| reader.invalid("no such section"));

        let linked = |section: &&Section| ![section.near_links, section.far_links, section.objects].concat().is_empty();
        if sections.iter().filter(linked).count() > 1 {
            return Err(reader.invalid("objects in more than one section"));
        }
        let (root_section, root) = header.root;
        let objects = section(root_section)?;

        let near_links = links(objects.near_links, |reader| Ok(reader.read::<u32>()? as usize))?;
        let far_links = links(objects.far_links, |reader| {
            let [target_section, target]: [u32; 2] = reader.read()?;
            if target_section != root_section {
                return Err(reader.invalid("a link into another section"));
            }
            Ok(target as usize)
        })?;
        let entries = links(objects.objects, |reader| {
            let [name_section, name]: [u32; 2] = reader.read()?;
            class_name(section(name_section)?.contents, name as usize)
        })?;
        let entries: Vec<_> = entries
            .into_iter()
            .map(|(place, (name, signature))| Entry { place, name, signature, class: Class::find(name) })
            .collect();

        let root = entries.binary_search_by_key(&(root as usize), |entry| entry.place);
        let root = root.map_err(|_| reader.invalid("the root is no object"))?;
        let (name_section, name) = header.root_class;
        if class_name(section(name_section)?.contents, name as usize)?.0 != entries[root].name {
            return Err(reader.invalid("the root has another class than the file says"));
        }

        let file = Self { data: objects.contents, entries, root, near_links, far_links };
        file.walk(&mut |_| ())?;
        Ok(file)
    }

    /// The object that has everything else.
    pub fn root(&self) -> Object<'_> {
        Object::listed(self, &self.entries[self.root])
    }

    /// All objects, in the order of the file.
    pub fn objects(&self) -> impl ExactSizeIterator<Item = Object<'_>> {
        self.entries.iter().map(|entry| Object::listed(self, entry))
    }

    /// The object at a place.
    fn object_at(&self, place: usize) -> Option<Object<'_>> {
        let index = self.entries.binary_search_by_key(&place, |entry| entry.place).ok()?;
        Some(Object::listed(self, &self.entries[index]))
    }

    /// Where the object ends whose place this is, if its class does not say so.
    fn end_of(&self, place: usize) -> usize {
        let next = self.entries.partition_point(|entry| entry.place <= place);
        self.entries.get(next).map_or(self.data.len(), |entry| entry.place)
    }

    /// Finds bytes that no member of any object accounts for, and that do not merely fill up space.
    ///
    /// The data of objects whose class is not known counts as theirs. Links that no member has are found too.
    pub fn leftovers(&self) -> Vec<Range<usize>> {
        /// Everything starts at a multiple of this, at most.
        const ALIGNMENT: usize = 16;

        let mut used = Vec::new();
        // Reading the file has made sure that this finds no error.
        if self.walk(&mut |range| used.push(range)).is_err() {
            return vec![0..self.data.len()];
        }
        used.push(self.data.len()..self.data.len());
        used.sort_unstable_by_key(|range| range.start);

        let mut leftovers = Vec::new();
        let mut end = 0;
        for range in used {
            if range.start > end {
                let gap = end..range.start;
                if gap.len() >= ALIGNMENT || self.data[gap.clone()].iter().any(|&byte| byte != 0) {
                    leftovers.push(gap);
                }
            }
            end = end.max(range.end);
        }
        leftovers
    }
}

/// The start of a file.
struct Header {
    /// How many sections follow.
    sections: u32,
    /// The section and the place of the first object.
    root: (u32, u32),
    /// The section and the place of the name of its class.
    root_class: (u32, u32),
}

impl Header {
    fn read(reader: &mut Reader) -> Result<Self> {
        const MAGIC: [u32; 2] = [0x57e0_e057, 0x10c0_c010];
        const FORMAT: u32 = 11;
        /// Addresses of 8 bytes, lowest byte first, and two choices of the compiler about the places of members.
        const LAYOUT: [u8; 4] = [8, 1, 0, 1];
        const VERSION: &[u8] = b"hk_2014.1.0-r1\0";

        if reader.read::<[u32; 2]>()? != MAGIC {
            return Err(Error::Invalid { position: 0, problem: "this is no file of Havok".into() });
        }
        let _user_tag: u32 = reader.read()?;
        let format: u32 = reader.read()?;
        let layout: [u8; 4] = reader.read()?;
        let [sections, root_section, root, name_section, name] = reader.read()?;
        let version = reader.bytes(16)?;
        if format != FORMAT || layout != LAYOUT || !version.starts_with(VERSION) {
            return Err(reader.invalid(format!("files of format {format}, {layout:?} are not known")));
        }
        let flags: u32 = reader.read()?;
        if flags != 0 {
            return Err(reader.invalid("a file that was loaded before"));
        }
        // Numbers of optional parts that the file needs. The game's loader skips them too.
        let [_highest, size]: [u16; 2] = reader.read()?;
        reader.bytes(size.into())?;
        Ok(Self { sections, root: (root_section, root), root_class: (name_section, name) })
    }
}

impl<'a> Section<'a> {
    /// Reads what the header says about a section of the file `data`.
    fn read(reader: &mut Reader, data: &'a [u8]) -> Result<Self> {
        let _name = reader.bytes(20)?;
        let [start, near_links, far_links, objects, exports, imports, end]: [u32; 7] = reader.read()?;
        let _unused = reader.bytes(16)?;
        if exports != end || imports != end {
            return Err(reader.invalid("links to other files are not known"));
        }
        let part = |from: u32, to: u32| {
            let part = start.checked_add(from).zip(start.checked_add(to));
            let part = part.and_then(|(from, to)| data.get(from as usize..to as usize));
            part.ok_or_else(|| reader.invalid("a section outside of the file"))
        };
        Ok(Self {
            contents: part(0, near_links)?,
            near_links: part(near_links, far_links)?,
            far_links: part(far_links, objects)?,
            objects: part(objects, exports)?,
        })
    }
}

/// Reads a list of places, each with something about it, and sorts it by the places.
fn links<'a, T>(data: &'a [u8], mut target: impl FnMut(&mut Reader<'a>) -> Result<T>) -> Result<Vec<(usize, T)>> {
    let mut reader = Reader::new(data);
    let mut links = Vec::with_capacity(data.len() / 8);
    while reader.left() > 0 {
        match reader.read::<u32>()? {
            FILLER => break,
            place => links.push((place as usize, target(&mut reader)?)),
        }
    }
    while reader.left() > 0 {
        if reader.read::<u32>()? != FILLER {
            return Err(reader.invalid("links after the end of a list"));
        }
    }
    links.sort_by_key(|&(place, _)| place);
    if links.array_windows().any(|[(first, _), (second, _)]| first == second) {
        return Err(reader.invalid("two links at the same place"));
    }
    Ok(links)
}

/// The name of a class and its signature, which is before the name.
fn class_name(names: &[u8], place: usize) -> Result<(&str, u32)> {
    /// Four bytes for the signature, and one that is always the same.
    const BEFORE: usize = 5;
    const MARK: u8 = 9;

    let invalid = || Error::Invalid { position: place, problem: "this is not the name of a class".into() };
    let entry = place.checked_sub(BEFORE).and_then(|start| names.get(start..)).ok_or_else(invalid)?;
    let mut reader = Reader::new(entry);
    let signature = reader.read()?;
    if reader.read::<u8>()? != MARK {
        return Err(invalid());
    }
    let name = str::from_utf8(reader.until_zero()?).map_err(|_| invalid())?;
    Ok((name, signature))
}
