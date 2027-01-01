//! Files of the physics and animation engine Havok (`.hkx`), which meshes and cloth have inside of them too.
//!
//! Such a file is a picture of Havok's objects in memory. It has the names of their classes, the objects, and lists of
//! the places where one refers to another. What an object's bytes mean is not in the file: [`Class`] has it.
//!
//! [`Packfile::read`] checks everything that is needed to look at any object safely. [`Object`], [`List`] and [`Value`]
//! then only look into the file's bytes, and copy nothing large.
//!
//! ```
//! use f4_formats::{Result, hkx::Packfile};
//!
//! /// The radius of every ball in a file.
//! fn radii(data: &[u8]) -> Result<Vec<f32>> {
//!     let file = Packfile::read(data)?;
//!     let balls = file.objects().filter(|object| object.is_a("hknpSphereShape"));
//!     Ok(balls.filter_map(|ball| ball.get("convexRadius")?.as_real()).collect())
//! }
//! assert!(radii(b"something else").is_err());
//! ```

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

/// The parts of a section.
struct Section<'a> {
    /// The names of classes, or objects with all that they refer to.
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
    /// what its class stores. All links must belong to members, too.
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        let header = Header::read(&mut reader)?;
        let sections = (0..header.sections).map(|_| Section::read(&mut reader, data)).collect::<Result<Vec<_>>>()?;
        let section = |index: u32| sections.get(index as usize).ok_or_else(|| reader.invalid("no such section"));

        let has_objects = |section: &&Section| {
            [section.near_links, section.far_links, section.objects].iter().any(|list| !list.is_empty())
        };
        if sections.iter().filter(has_objects).count() > 1 {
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
        // Places come from the file, so the next one can be anywhere.
        self.entries.get(next).map_or(self.data.len(), |entry| entry.place.min(self.data.len()))
    }

    /// Finds bytes that no member of any object accounts for, and that do not merely fill up space.
    ///
    /// The data of objects whose class is not known counts as theirs.
    pub fn leftovers(&self) -> Vec<Range<usize>> {
        /// Everything starts at a multiple of this, at most.
        const ALIGNMENT: usize = 16;

        let mut used = Vec::new();
        // Reading the file has made sure that this finds no error.
        if self.walk(&mut |range| used.push(range)).is_err() {
            return std::iter::once(0..self.data.len()).collect();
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

#[cfg(test)]
mod tests {
    use glam::Vec4;

    use super::*;

    /// A file with these objects, which starts with the root, the names of classes, and lists of links. The places of
    /// everything are those that the game's loader uses.
    struct Parts {
        classes: &'static [&'static str],
        data: Vec<u8>,
        near: Vec<[u32; 2]>,
        far: Vec<[u32; 2]>,
        /// The place of each object and the index of its class.
        objects: Vec<[u32; 2]>,
    }

    impl Parts {
        /// A root with one named object, which is a ball.
        fn ball() -> Self {
            let mut data = vec![0; 0x90];
            let mut put = |place: usize, bytes: &[u8]| data[place..place + bytes.len()].copy_from_slice(bytes);
            // The root: a list with one value, at 0x10.
            put(0x08, &[1, 0, 0, 0, 1, 0, 0, 0x80]);
            // That value has two texts and a link.
            put(0x28, b"Ball\0");
            put(0x30, b"hknpSphereShape\0");
            // The ball starts at 0x40: its type, its radius and a list with one value, 0x10 after the list.
            put(0x53, &[2]);
            put(0x54, &0.5f32.to_le_bytes());
            put(0x70, &[1, 0, 0x10, 0]);
            put(0x80, &[0, 0, 0x80, 0x3f, 0, 0, 0, 0x40, 0, 0, 0x40, 0x40, 0, 0, 0, 0x3f]);
            Self {
                classes: &["hkRootLevelContainer", "hknpSphereShape"],
                data,
                near: vec![[0, 0x10], [0x10, 0x28], [0x18, 0x30]],
                far: vec![[0x20, 0x40]],
                objects: vec![[0, 0], [0x40, 1]],
            }
        }

        fn write(&self) -> Vec<u8> {
            const NAMES: u32 = 0;
            const OBJECTS: u32 = 1;
            let mut names = vec![];
            let mut name_at = vec![];
            for name in self.classes {
                names.extend([0x11, 0x22, 0x33, 0x44, 9]);
                name_at.push(names.len() as u32);
                names.extend(name.bytes().chain([0]));
            }
            let near = self.near.as_flattened().to_vec();
            let far: Vec<u32> = self.far.iter().flat_map(|&[from, to]| [from, OBJECTS, to]).collect();
            let objects = self.objects.iter().flat_map(|&[place, class]| [place, NAMES, name_at[class as usize]]);
            // Two numbers fill up the last list.
            let objects: Vec<u32> = objects.chain([FILLER; 2]).collect();

            let mut file = vec![];
            let numbers = |file: &mut Vec<u8>, numbers: &[u32]| {
                file.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
            };
            numbers(&mut file, &[0x57e0_e057, 0x10c0_c010, 0, 11]);
            file.extend([8, 1, 0, 1]);
            numbers(&mut file, &[2, OBJECTS, 0, NAMES, name_at[0]]);
            file.extend(b"hk_2014.1.0-r1\0\xff");
            numbers(&mut file, &[0]);
            file.extend([21, 0, 16, 0]);
            file.extend([0; 16]);

            let start = file.len() as u32 + 2 * 0x40;
            let mut section = |name: &[u8], start: u32, sizes: [usize; 4]| {
                file.extend(name);
                file.resize(file.len().next_multiple_of(0x10) + 0x10 - 12, 0xff);
                let mut ends = sizes.map(|size| size as u32);
                (1..4).for_each(|index| ends[index] += ends[index - 1]);
                let [contents, near, far, objects] = ends;
                numbers(&mut file, &[start, contents, near, far, objects, objects, objects]);
                file.extend([0xff; 16]);
            };
            section(b"names", start, [names.len(), 0, 0, 0]);
            let sizes = [self.data.len(), near.len() * 4, far.len() * 4, objects.len() * 4];
            section(b"data", start + names.len() as u32, sizes);
            file.extend(names);
            file.extend(&self.data);
            [near, far, objects].iter().for_each(|list| numbers(&mut file, list));
            file
        }

        fn error(&self) -> String {
            Packfile::read(&self.write()).unwrap_err().to_string()
        }
    }

    #[test]
    fn reads_objects_and_what_they_refer_to() {
        let data = Parts::ball().write();
        let file = Packfile::read(&data).unwrap();
        assert_eq!(file.leftovers(), []);
        assert_eq!(file.objects().len(), 2);

        let variants = file.root().get("namedVariants").unwrap().as_list().unwrap();
        assert_eq!(variants.len(), 1);
        let variant = variants.get(0).unwrap().as_object().unwrap();
        let Some(Value::Text(Some(name))) = variant.get("name") else { panic!("no name") };
        assert_eq!(name, "Ball");

        let ball = variant.get("variant").unwrap().as_object().unwrap();
        assert_eq!((ball.class_name(), ball.place(), ball.signature()), ("hknpSphereShape", 0x40, 0x4433_2211));
        assert!(ball.is_a("hknpShape") && !ball.is_a("hkRootLevelContainer"));
        assert_eq!(ball.get("convexRadius").unwrap().as_real(), Some(0.5));
        assert_eq!(ball.get("dispatchType").unwrap().as_integer(), Some(2));
        assert!(ball.get("properties").unwrap().as_object().is_none());
        assert!(ball.get("nothing").is_none());
        let corners = ball.get("vertices").unwrap().as_list().unwrap();
        assert_eq!(corners.get(0).unwrap().as_vector(), Some(Vec4::new(1.0, 2.0, 3.0, 0.5)));
        assert!(corners.get(1).is_none());
        let names: Vec<_> = ball.members().map(|(member, _)| member.name).collect();
        assert_eq!(names.first(), Some(&"memSizeAndRefCount"));
        assert_eq!(names.last(), Some(&"vertices"));
    }

    #[test]
    fn nothing_stays_unnoticed() {
        let mut parts = Parts::ball();
        // Between the end of a text and the ball, in the address of the ball's functions, and after its list.
        parts.data[0x2d] = 1;
        parts.data[0x47] = 1;
        parts.data.extend([0; 16]);
        let data = parts.write();
        assert_eq!(Packfile::read(&data).unwrap().leftovers(), [0x2d..0x30, 0x40..0x48, 0x90..0xa0]);
    }

    #[test]
    fn classes_that_are_not_known_stay_in_the_list() {
        let mut parts = Parts::ball();
        parts.classes = &["hkRootLevelContainer", "modShape"];
        let data = parts.write();
        let file = Packfile::read(&data).unwrap();
        let shape = file.objects().nth(1).unwrap();
        assert_eq!((shape.class_name(), shape.class().is_none(), shape.bytes().len()), ("modShape", true, 0x50));
        assert_eq!((shape.members().count(), file.leftovers()), (0, vec![]));
    }

    #[test]
    fn broken_links_are_errors() {
        let with = |change: &dyn Fn(&mut Parts)| {
            let mut parts = Parts::ball();
            change(&mut parts);
            parts.error()
        };
        assert!(with(&|parts| parts.far[0][1] = 0x50).contains("no object is"));
        assert!(with(&|parts| parts.objects.truncate(1)).contains("no object is"));
        assert!(
            with(&|parts| parts.classes = &["hkRootLevelContainer", "hkRootLevelContainer"]).contains("instead of")
        );
        assert!(with(&|parts| parts.near[0][1] = 0x80).contains("1 values"));
        assert!(with(&|parts| parts.near[1][1] = 0x90).contains("text without an end"));
        assert!(with(&|parts| parts.near.clear()).contains("without its values"));
        assert!(with(&|parts| parts.near.push([0x54, 0])).contains("4 of 5 links"));
        assert!(with(&|parts| parts.near.push([0, 0])).contains("same place"));
        assert!(with(&|parts| parts.data[0x0b] = 0xff).contains("values"));
        let beyond = |parts: &mut Parts| {
            parts.objects[1][0] = 0x88;
            parts.far[0][1] = 0x88;
        };
        assert!(with(&beyond).contains("goes on after"));
        let overlapping = |parts: &mut Parts| {
            parts.objects[1][0] = 8;
            parts.far[0][1] = 8;
        };
        assert!(with(&overlapping).contains("goes on after"));
        let both_outside = |parts: &mut Parts| {
            parts.objects[1][0] = 0x1000;
            parts.objects.push([0x2000, 1]);
            parts.far[0][1] = 0x1000;
        };
        assert!(with(&both_outside).contains("goes on after"));
        assert!(with(&|parts| parts.objects[0][0] = 8).contains("the root is no object"));
    }

    #[test]
    fn other_files_are_errors() {
        let good = Parts::ball().write();
        for (place, problem) in [(0, "no file of Havok"), (0xc, "format"), (0x10, "format"), (0x2a, "format")] {
            let mut bad = good.clone();
            bad[place] ^= 1;
            assert!(Packfile::read(&bad).unwrap_err().to_string().contains(problem), "{place:#x}");
        }
        for length in 0..good.len() {
            // Only the filler at the end of the last list may be missing, and nothing may panic.
            assert!(Packfile::read(&good[..length]).is_err(), "{length:#x}");
        }
    }

    /// Looks at everything that an object has of its own.
    fn look_at(object: Object) {
        object.bytes();
        object.members().for_each(|(_, value)| look_at_value(&value));
    }

    fn look_at_value(value: &Value) {
        match value {
            Value::Struct(part) => look_at(*part),
            Value::List(list) => {
                list.bytes();
                list.iter().for_each(|value| look_at_value(&value));
            }
            _ => {}
        }
    }

    #[test]
    fn broken_files_never_panic() {
        let good = Parts::ball().write();
        for place in 0..good.len() {
            for value in [0, 1, 0x10, 0x7f, 0x80, 0xff] {
                let mut bad = good.clone();
                bad[place] = value;
                if let Ok(file) = Packfile::read(&bad) {
                    file.leftovers();
                    file.objects().for_each(look_at);
                }
            }
        }
    }

    #[test]
    fn lists_share_nothing() {
        let mut data = vec![0; 0x80];
        for count in [0x18, 0x28] {
            data[count..count + 8].copy_from_slice(&[1, 0, 0, 0, 1, 0, 0, 0x80]);
        }
        // Each of a system's materials has 80 bytes, and each of its properties of motion 64. Only one list fits.
        let classes = &["hknpPhysicsSystemData"];
        let parts = Parts { classes, data, near: vec![[0x10, 0], [0x20, 0]], far: vec![], objects: vec![[0, 0]] };
        assert!(parts.error().contains("motionProperties: a list with 1 values"), "{}", parts.error());
    }

    #[test]
    fn values_are_read_as_their_kind() {
        let floats: Vec<u8> = (1..=16u8).flat_map(|number| f32::from(number).to_le_bytes()).collect();
        let at = |data: &[u8], kind| {
            let file = Packfile { data, entries: vec![], root: 0, near_links: vec![], far_links: vec![] };
            format!("{:?}", Value::at(&file, 0, kind))
        };
        let high = [0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
        for (kind, expected) in [
            (Kind::Bool, "Bool(true)"),
            (Kind::I8, "Signed(-2)"),
            (Kind::U8, "Unsigned(254)"),
            (Kind::I16, "Signed(-2)"),
            (Kind::U16, "Unsigned(65534)"),
            (Kind::I32, "Signed(-2)"),
            (Kind::U32, "Unsigned(4294967294)"),
            (Kind::I64, "Signed(-2)"),
            (Kind::U64, "Unsigned(18446744073709551614)"),
        ] {
            assert_eq!(at(&high, kind), expected);
        }
        // The upper half of 1.5, which is 0x3fc0_0000.
        assert_eq!(at(&[0xc0, 0x3f], Kind::Half), "Real(1.5)");
        assert_eq!(at(&floats, Kind::Real), "Real(1.0)");
        let vectors = ["Vec4(1.0, 2.0, 3.0, 4.0)", "Vec4(5.0, 6.0, 7.0, 8.0)", "Vec4(9.0, 10.0, 11.0, 12.0)"];
        assert_eq!(at(&floats, Kind::Vector), format!("Vector({})", vectors[0]));
        assert_eq!(at(&floats, Kind::Quaternion), "Quaternion(Quat(1.0, 2.0, 3.0, 4.0))");
        assert_eq!(at(&floats, Kind::Matrix3), format!("Matrix3([{}])", vectors.join(", ")));
        let last = "Vec4(13.0, 14.0, 15.0, 16.0)";
        assert_eq!(at(&floats, Kind::Matrix4), format!("Matrix4([{}, {last}])", vectors.join(", ")));
        let pose = "Pose { translation: Vec3(1.0, 2.0, 3.0), rotation: Quat(5.0, 6.0, 7.0, 8.0), scale: Vec3(9.0, 10.0, 11.0) }";
        assert_eq!(at(&floats, Kind::Pose), pose);
        assert_eq!(at(&[2, 0, 4, 0, 7, 8], Kind::NearArray(&Kind::U8)), "List([Unsigned(7), Unsigned(8)])");
        assert_eq!(at(&[7, 8], Kind::Several(2, &Kind::U8)), "List([Unsigned(7), Unsigned(8)])");
    }
}
