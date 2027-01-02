//! Plugins (`.esm`, `.esp`, `.esl`): the records of everything in the game's world.
//!
//! A plugin is a list of [`Record`]s in nested [`Group`]s, and a record is a list of [`Field`]s. What
//! the fields mean depends on the type of record and is not known here.

use std::{borrow::Cow, fmt, io::Read};

use flate2::read::ZlibDecoder;

use crate::{
    Error, Result,
    reader::{Reader, text},
};

/// The four letters that name a type of record or field.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag(pub [u8; 4]);

/// What a plugin says about itself in its first record.
#[derive(Clone, Debug, Default)]
pub struct Header {
    /// Whether other plugins may build on this one. A file name ending in `.esm` or `.esl` means the same.
    pub master: bool,
    /// Whether its forms share one place in the load order with other small plugins. A file name ending
    /// in `.esl` means the same.
    pub small: bool,
    /// Whether text is in string tables, and fields only have its number.
    pub localized: bool,
    /// Version of the plugin format.
    pub version: f32,
    /// How many records and groups follow, by the editor's count. `Fallout4.esm` has fewer.
    pub items: u32,
    /// The number for the next new form.
    pub next_id: u32,
    /// Who made it.
    pub author: String,
    /// What it is.
    pub description: String,
    /// File names of the plugins that it builds on. The highest byte of a form's number is an index into
    /// these; past the end it means this plugin.
    pub masters: Vec<String>,
    /// How many of the interior cells it changes.
    pub interior_cells: u32,
}

/// A record or a group.
#[derive(Clone, Debug)]
pub enum Item<'a> {
    /// A record.
    Record(Record<'a>),
    /// A group.
    Group(Group<'a>),
}

/// Everything about one form, such as a weapon or a door in a cell.
#[derive(Clone, Debug)]
pub struct Record<'a> {
    /// The type of form.
    pub tag: Tag,
    /// Some of the constants of this type, and others that depend on the type of form.
    pub flags: u32,
    /// The form's number. Its highest byte is an index into [`Header::masters`].
    pub id: u32,
    /// Version of the editor's format for this type of record.
    pub version: u16,
    data: &'a [u8],
}

impl Record<'_> {
    /// Flag of a form that a later plugin removes.
    pub const DELETED: u32 = 0x20;
    /// Flag of a record that the game skips.
    pub const IGNORED: u32 = 0x1000;
    /// Flag of a compressed record.
    pub const COMPRESSED: u32 = 0x4_0000;
}

/// Records and groups that belong together.
#[derive(Clone, Debug)]
pub struct Group<'a> {
    /// What the group is of.
    pub kind: GroupKind,
    /// What is in it.
    pub items: Items<'a>,
}

/// What a group is of. The numbers are of the form that the group belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    /// All records of one type, with the groups that belong to them.
    Type(Tag),
    /// The cells of a world.
    World(u32),
    /// Interior cells by the last digit of their number.
    InteriorBlock(u32),
    /// Interior cells by the second last digit of their number.
    InteriorSubBlock(u32),
    /// 32 by 32 exterior cells.
    ExteriorBlock {
        /// Position from west to east.
        x: i16,
        /// Position from south to north.
        y: i16,
    },
    /// 8 by 8 exterior cells.
    ExteriorSubBlock {
        /// Position from west to east.
        x: i16,
        /// Position from south to north.
        y: i16,
    },
    /// What is in a cell.
    Cell(u32),
    /// The answers of a topic.
    Topic(u32),
    /// What is in a cell and always loaded.
    CellPersistent(u32),
    /// What is in a cell and only loaded with it.
    CellTemporary(u32),
    /// The dialogue and scenes of a quest.
    Quest(u32),
}

/// Goes through the records and groups in some part of a plugin, but not into the groups.
#[derive(Clone, Debug)]
pub struct Items<'a> {
    reader: Reader<'a>,
}

/// A piece of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field<'a> {
    /// What the piece is, for this type of record.
    pub tag: Tag,
    /// Its contents.
    pub data: &'a [u8],
}

/// Goes through the fields of a record.
#[derive(Clone, Debug)]
pub struct Fields<'a> {
    reader: Reader<'a>,
}

/// Reads the header of a plugin and gives what follows it.
///
/// # Errors
///
/// If the data does not begin with the header of a plugin.
pub fn read(data: &[u8]) -> Result<(Header, Items<'_>)> {
    let mut items = Items { reader: Reader::new(data) };
    match items.next().transpose()? {
        Some(Item::Record(record)) if record.tag == Tag(*b"TES4") => Ok((Header::read(&record)?, items)),
        _ => Err(Error::Invalid { position: 0, problem: "this is not a plugin".into() }),
    }
}

impl Header {
    fn read(record: &Record) -> Result<Self> {
        let mut header = Self {
            master: record.flags & 1 != 0,
            localized: record.flags & 0x80 != 0,
            small: record.flags & 0x200 != 0,
            ..Self::default()
        };
        for field in Fields::new(record.data) {
            let Field { tag, data } = field?;
            let mut reader = Reader::new(data);
            match &tag.0 {
                b"HEDR" => {
                    header.version = reader.read()?;
                    [header.items, header.next_id] = reader.read()?;
                    reader.finish()?;
                }
                b"CNAM" => header.author = text(data).into(),
                b"SNAM" => header.description = text(data).into(),
                b"MAST" => header.masters.push(text(data).into()),
                b"INCC" => header.interior_cells = reader.read()?,
                // Notes of the editor, which the game skips.
                _ => {}
            }
        }
        Ok(header)
    }
}

impl<'a> Record<'a> {
    /// A record without flags. `data` has its fields.
    pub fn new(tag: Tag, id: u32, version: u16, data: &'a [u8]) -> Self {
        Self { tag, flags: 0, id, version, data }
    }

    /// The fields' bytes, unpacked if they were compressed. Give them to [`Fields::new`].
    ///
    /// # Errors
    ///
    /// If they were compressed and cannot be unpacked.
    pub fn data(&self) -> Result<Cow<'a, [u8]>> {
        if self.flags & Self::COMPRESSED == 0 || self.data.is_empty() {
            return Ok(self.data.into());
        }
        let mut reader = Reader::new(self.data);
        let size: u32 = reader.read()?;
        let mut unpacked = Vec::new();
        ZlibDecoder::new(reader.bytes(reader.left())?).take(u64::from(size) + 1).read_to_end(&mut unpacked)?;
        if unpacked.len() != size as usize {
            return Err(reader.invalid(format!("record {:08X} has {} bytes, not {size}", self.id, unpacked.len())));
        }
        Ok(unpacked.into())
    }
}

impl<'a> Items<'a> {
    /// Goes through the records and groups in a part of a plugin that was found before.
    pub fn new(data: &'a [u8]) -> Self {
        Self { reader: Reader::new(data) }
    }

    /// How many bytes are still to come. With it, one can find out where in the plugin a group is.
    pub fn left(&self) -> usize {
        self.reader.left()
    }
}

impl<'a> Iterator for Items<'a> {
    type Item = Result<Item<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.reader.left() == 0 {
            return None;
        }
        let item = read_item(&mut self.reader);
        if item.is_err() {
            // There is no way to find the next one.
            self.reader = Reader::new(&[]);
        }
        Some(item)
    }
}

fn read_item<'a>(reader: &mut Reader<'a>) -> Result<Item<'a>> {
    const HEADER: usize = 24;
    let tag = Tag(reader.read()?);
    let size: u32 = reader.read()?;
    if tag == Tag(*b"GRUP") {
        let label: [u8; 4] = reader.read()?;
        let kind: u32 = reader.read()?;
        let kind =
            GroupKind::new(kind, label).ok_or_else(|| reader.invalid(format!("no such kind of group: {kind}")))?;
        // When it was changed, and by whom.
        reader.bytes(8)?;
        // Unlike that of a record, the size of a group includes its header.
        let size = (size as usize).checked_sub(HEADER).ok_or_else(|| reader.invalid("a group is too small"))?;
        return Ok(Item::Group(Group { kind, items: Items { reader: Reader::new(reader.bytes(size)?) } }));
    }
    let [flags, id] = reader.read()?;
    reader.bytes(4)?;
    let version = reader.read()?;
    reader.bytes(2)?;
    Ok(Item::Record(Record { tag, flags, id, version, data: reader.bytes(size as usize)? }))
}

impl GroupKind {
    fn new(kind: u32, label: [u8; 4]) -> Option<Self> {
        let id = u32::from_le_bytes(label);
        let [y, x] = [0, 2].map(|at| i16::from_le_bytes([label[at], label[at + 1]]));
        Some(match kind {
            0 => Self::Type(Tag(label)),
            1 => Self::World(id),
            2 => Self::InteriorBlock(id),
            3 => Self::InteriorSubBlock(id),
            4 => Self::ExteriorBlock { x, y },
            5 => Self::ExteriorSubBlock { x, y },
            6 => Self::Cell(id),
            7 => Self::Topic(id),
            8 => Self::CellPersistent(id),
            9 => Self::CellTemporary(id),
            10 => Self::Quest(id),
            _ => return None,
        })
    }
}

impl<'a> Fields<'a> {
    /// Goes through the fields in [`Record::data`].
    pub fn new(data: &'a [u8]) -> Self {
        Self { reader: Reader::new(data) }
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<Field<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.reader.left() == 0 {
            return None;
        }
        let field = read_field(&mut self.reader);
        if field.is_err() {
            self.reader = Reader::new(&[]);
        }
        Some(field)
    }
}

fn read_field<'a>(reader: &mut Reader<'a>) -> Result<Field<'a>> {
    let tag = Tag(reader.read()?);
    let size: u16 = reader.read()?;
    if tag != Tag(*b"XXXX") {
        return Ok(Field { tag, data: reader.bytes(size.into())? });
    }
    // The next field is too long for 16 bits: this one has its size.
    let size: u32 = reader.read()?;
    let tag = Tag(reader.read()?);
    reader.bytes(2)?;
    Ok(Field { tag, data: reader.bytes(size as usize)? })
}

impl fmt::Display for Tag {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        self.0.escape_ascii().fmt(formatter)
    }
}

impl fmt::Debug for Tag {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::{Field, Fields, GroupKind, Item, Record, Tag, read};

    fn record(tag: &[u8; 4], flags: u32, id: u32, data: &[u8]) -> Vec<u8> {
        let numbers = [data.len() as u32, flags, id, 0].map(u32::to_le_bytes);
        [tag, numbers.as_flattened(), &[131, 0, 0, 0], data].concat()
    }

    fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
    }

    fn group(kind: u32, label: [u8; 4], contents: &[u8]) -> Vec<u8> {
        let size = 24 + contents.len() as u32;
        [b"GRUP", &size.to_le_bytes()[..], &label, &kind.to_le_bytes(), &[0; 8], contents].concat()
    }

    #[test]
    fn reads_a_plugin() {
        let start = [&1.0f32.to_le_bytes()[..], &3u32.to_le_bytes(), &0x800u32.to_le_bytes()].concat();
        let header = [
            field(b"HEDR", &start),
            field(b"CNAM", b"me\0"),
            field(b"MAST", b"Fallout4.esm\0"),
            field(b"DATA", &[0; 8]),
        ];
        let cell = group(5, [0xff, 0xff, 2, 0], &record(b"CELL", Record::DELETED, 0x0100_0800, &[]));
        let plugin = [record(b"TES4", 0x81, 0, &header.concat()), group(0, *b"WRLD", &cell)].concat();

        let (header, mut items) = read(&plugin).unwrap();
        assert!(header.master && header.localized && !header.small);
        assert_eq!((header.items, header.next_id, header.author.as_str()), (3, 0x800, "me"));
        assert_eq!(header.masters, ["Fallout4.esm"]);
        let Item::Group(mut worlds) = items.next().unwrap().unwrap() else { panic!("no group") };
        assert_eq!(worlds.kind, GroupKind::Type(Tag(*b"WRLD")));
        let Item::Group(mut cells) = worlds.items.next().unwrap().unwrap() else { panic!("no group") };
        assert_eq!(cells.kind, GroupKind::ExteriorSubBlock { x: 2, y: -1 });
        let Item::Record(cell) = cells.items.next().unwrap().unwrap() else { panic!("no record") };
        assert_eq!((cell.tag, cell.flags, cell.id, cell.version), (Tag(*b"CELL"), 0x20, 0x0100_0800, 131));
        assert!(cells.items.next().is_none() && worlds.items.next().is_none() && items.next().is_none());
    }

    #[test]
    fn a_long_field_has_its_size_in_front() {
        let long = vec![7; 70_000];
        let data = [field(b"XXXX", &70_000u32.to_le_bytes()), field(b"OFST", &[]), long.clone(), field(b"FULL", b"x")]
            .concat();
        let fields: Vec<_> = Fields::new(&data).map(Result::unwrap).collect();
        assert_eq!(fields, [Field { tag: Tag(*b"OFST"), data: &long }, Field { tag: Tag(*b"FULL"), data: b"x" }]);
    }

    #[test]
    fn broken_data_is_an_error_and_ends_the_list() {
        assert!(read(b"TES3").is_err());
        assert!(read(&record(b"CELL", 0, 0, &[])).is_err());
        let mut fields = Fields::new(b"FULL\x05\0x");
        assert!(fields.next().unwrap().is_err() && fields.next().is_none());
        let packed = record(b"NPC_", Record::COMPRESSED, 1, b"\x01\0\0\0nothing");
        let Item::Record(packed) = super::read_item(&mut super::Reader::new(&packed)).unwrap() else {
            panic!("no record")
        };
        assert!(packed.data().is_err());
    }
}
