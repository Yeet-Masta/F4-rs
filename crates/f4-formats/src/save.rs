//! Saves (`.fos`): what one sees of a save in the menu, and what changed since the plugins were read.
//!
//! What is inside of [`GlobalData`] and of a [`ChangedForm`] stays bytes here. How many bytes a part of them has can
//! depend on the forms of the plugins, which this crate does not know.

mod kind;
mod write;

use std::{borrow::Cow, io::Read, num::NonZero};

use flate2::read::ZlibDecoder;

pub use self::kind::Kind;
use crate::{Result, reader::Reader};

/// What every save begins with.
const MAGIC: &[u8] = b"FO4_SAVEGAME";

/// The versions of the header that the game accepts.
const HEADER_VERSIONS: std::ops::RangeInclusive<u32> = 11..=15;

/// The first layout that has small plugins.
const SMALL_PLUGINS: u8 = 68;

/// A whole save.
///
/// Text is as in the file, which does not say its encoding. [`reader::text`](crate::reader::text) decodes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Save<'a> {
    /// What the menu shows.
    pub header: Header<'a>,
    /// What the player saw.
    pub picture: Picture<'a>,
    /// Version of the layout of [global data](GlobalData). Forms have [one of their own](ChangedForm::layout).
    pub layout: u8,
    /// Version of the game that saved, such as `1.10.163.0`.
    pub game_version: &'a [u8],
    /// File names of the plugins that were loaded, without the small ones. The highest byte of a form's number is an
    /// index into these.
    pub plugins: Vec<&'a [u8]>,
    /// File names of the small plugins, which share `0xfe` as the highest byte of their forms. The next three digits
    /// are an index into these. Layouts before 68 have none.
    pub small_plugins: Vec<&'a [u8]>,
    /// What is loaded before forms.
    pub first: Vec<GlobalData<'a>>,
    /// What is loaded after forms went back to their records, and before they change.
    pub second: Vec<GlobalData<'a>>,
    /// What is loaded after everything else.
    pub third: Vec<GlobalData<'a>>,
    /// What changed about forms.
    pub changed_forms: Vec<ChangedForm<'a>>,
    /// The numbers of the forms that the save names by their place in this list. The first has place 1.
    ///
    /// 0 stands for a form whose plugin was gone when the game was loaded before this save.
    pub form_numbers: Vec<u32>,
    /// The same for worlds that the save names by their place.
    pub world_numbers: Vec<u32>,
    /// When the game was saved and loaded, if the setting `bUseSaveGameHistory` was on.
    pub history: Vec<&'a [u8]>,
}

/// What the menu shows about a save.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Header<'a> {
    /// Version of this header.
    pub version: u32,
    /// The number of the save, which goes up with each.
    pub number: u32,
    /// The name of the character.
    pub name: &'a [u8],
    /// The level of the character.
    pub level: u32,
    /// Where the character is.
    pub place: &'a [u8],
    /// How long the game was played, such as `0d.1h.23m.0 days.1 hours.23 minutes`.
    pub play_time: &'a [u8],
    /// The editor's name for the character's race.
    pub race: &'a [u8],
    /// 0 for a man and 1 for a woman.
    pub sex: u16,
    /// The experience since the last level.
    pub experience: f32,
    /// The experience between the last level and the next.
    pub needed_experience: f32,
    /// When it was saved, in units of 100 ns since the year 1601 began, in UTC.
    pub time: u64,
}

/// What the player saw when the game was saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture<'a> {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Red, green, blue and alpha of each pixel, row by row from the top.
    pub pixels: &'a [u8],
}

/// A part of the game's state that belongs to no form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalData<'a> {
    /// Says what it is.
    pub kind: u32,
    /// Its contents.
    pub data: &'a [u8],
}

/// What changed about a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangedForm<'a> {
    /// Which form it is, in the way in which the contents of a save name forms.
    ///
    /// The two highest bits of the first byte say what the rest is: with `0x40` the number of a form of the first
    /// plugin, with `0x80` that of a form that the game made, and otherwise a place in [`Save::form_numbers`].
    pub form: [u8; 3],
    /// Has a bit for each thing that changed. What a bit means depends on the kind.
    pub changes: u32,
    /// The kind of form.
    pub kind: Kind,
    /// Version of the layout of the contents. It is older than that of the save if the game kept the data of a form
    /// that it could not load.
    pub layout: u8,
    /// The contents, which may be compressed.
    pub data: FormData<'a>,
}

/// The contents of a [`ChangedForm`] as the file has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormData<'a> {
    /// As they are.
    Plain(&'a [u8]),
    /// Compressed with zlib.
    Packed {
        /// The compressed bytes.
        bytes: &'a [u8],
        /// How many there are unpacked.
        size: NonZero<u32>,
    },
}

/// Where the lists of a save begin, counted from the start of the file, and how long they are.
#[derive(Clone, Copy, Debug)]
struct Places {
    form_numbers: u32,
    history: u32,
    first: u32,
    second: u32,
    changed_forms: u32,
    third: u32,
    first_count: u32,
    second_count: u32,
    third_count: u32,
    changed_form_count: u32,
}

impl Places {
    /// How many numbers follow that are always 0. The game would skip as many bytes after the changed forms as the
    /// first of them says, and ignores the others. It never writes anything but 0.
    const UNUSED: usize = 15;
}

impl<'a> Save<'a> {
    /// Reads a whole save.
    ///
    /// # Errors
    ///
    /// If the data is no save, or has bytes that belong to nothing.
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        let (header, picture) = read_header(&mut reader)?;
        let layout = reader.read()?;
        let game_version = text(&mut reader)?;
        let (plugins, small_plugins) = read_plugins(block(&mut reader)?, layout)?;
        let places = read_places(&mut reader)?;

        expect_place(&reader, "global data of the first group", places.first)?;
        let first = read_global_data(&mut reader, places.first_count)?;
        expect_place(&reader, "global data of the second group", places.second)?;
        let second = read_global_data(&mut reader, places.second_count)?;
        expect_place(&reader, "changed forms", places.changed_forms)?;
        let changed_forms = list(&mut reader, places.changed_form_count, read_changed_form)?;
        expect_place(&reader, "global data of the third group", places.third)?;
        let third = read_global_data(&mut reader, places.third_count)?;
        expect_place(&reader, "numbers of forms", places.form_numbers)?;
        let form_numbers = read_numbers(&mut reader)?;
        let world_numbers = read_numbers(&mut reader)?;
        expect_place(&reader, "history", places.history)?;
        let history = read_history(block(&mut reader)?)?;
        reader.finish()?;

        Ok(Self {
            header,
            picture,
            layout,
            game_version,
            plugins,
            small_plugins,
            first,
            second,
            third,
            changed_forms,
            form_numbers,
            world_numbers,
            history,
        })
    }
}

impl<'a> ChangedForm<'a> {
    /// The contents, unpacked if they were compressed.
    ///
    /// # Errors
    ///
    /// If they were compressed and cannot be unpacked, or have another size than they should.
    pub fn contents(&self) -> Result<Cow<'a, [u8]>> {
        let (bytes, size) = match self.data {
            FormData::Plain(bytes) => return Ok(Cow::Borrowed(bytes)),
            FormData::Packed { bytes, size } => (bytes, size.get()),
        };
        // A broken size must not reserve more memory than the data can fill. One more byte shows if there are too many.
        let mut contents = Vec::new();
        ZlibDecoder::new(bytes).take(u64::from(size) + 1).read_to_end(&mut contents)?;
        if contents.len() != size as usize {
            let problem = format!("a changed form has {} bytes or more, not {size}", contents.len());
            return Err(Reader::new(bytes).invalid(problem));
        }
        Ok(Cow::Owned(contents))
    }
}

fn read_header<'a>(reader: &mut Reader<'a>) -> Result<(Header<'a>, Picture<'a>)> {
    if reader.bytes(MAGIC.len())? != MAGIC {
        return Err(reader.invalid("this is not a save"));
    }
    let mut block = block(reader)?;
    let version = block.read()?;
    if !HEADER_VERSIONS.contains(&version) {
        return Err(block.invalid(format!("version {version} of saves is not known")));
    }
    let header = Header {
        version,
        number: block.read()?,
        name: text(&mut block)?,
        level: block.read()?,
        place: text(&mut block)?,
        play_time: text(&mut block)?,
        race: text(&mut block)?,
        sex: block.read()?,
        experience: block.read()?,
        needed_experience: block.read()?,
        time: block.read()?,
    };
    let [width, height]: [u32; 2] = block.read()?;
    block.finish()?;

    let size = Picture::size(width, height).ok_or_else(|| reader.invalid("the picture is too large"))?;
    Ok((header, Picture { width, height, pixels: reader.bytes(size)? }))
}

impl Picture<'_> {
    /// How many bytes the pixels take.
    fn size(width: u32, height: u32) -> Option<usize> {
        const BYTES_PER_PIXEL: usize = 4;
        (width as usize).checked_mul(height as usize)?.checked_mul(BYTES_PER_PIXEL)
    }
}

/// The names of the plugins, and of the small ones.
type Plugins<'a> = (Vec<&'a [u8]>, Vec<&'a [u8]>);

fn read_plugins(mut block: Reader<'_>, layout: u8) -> Result<Plugins<'_>> {
    let count: u8 = block.read()?;
    let plugins = list(&mut block, count.into(), text)?;
    let small_count: u16 = if layout >= SMALL_PLUGINS { block.read()? } else { 0 };
    let small_plugins = list(&mut block, small_count.into(), text)?;
    block.finish()?;
    Ok((plugins, small_plugins))
}

fn read_places(reader: &mut Reader<'_>) -> Result<Places> {
    let places = Places {
        form_numbers: reader.read()?,
        history: reader.read()?,
        first: reader.read()?,
        second: reader.read()?,
        changed_forms: reader.read()?,
        third: reader.read()?,
        first_count: reader.read()?,
        second_count: reader.read()?,
        third_count: reader.read()?,
        changed_form_count: reader.read()?,
    };
    let unused: [u32; Places::UNUSED] = reader.read()?;
    if unused != [0; Places::UNUSED] {
        return Err(reader.invalid("the table of places has numbers that no save has"));
    }
    Ok(places)
}

/// Checks that a list begins where the table says. All lists follow each other without a gap.
fn expect_place(reader: &Reader<'_>, what: &str, place: u32) -> Result<()> {
    if reader.position() == place as usize {
        Ok(())
    } else {
        Err(reader.invalid(format!("the {what} should begin at {place:#x}")))
    }
}

fn read_global_data<'a>(reader: &mut Reader<'a>, count: u32) -> Result<Vec<GlobalData<'a>>> {
    list(reader, count, |reader| {
        let [kind, size]: [u32; 2] = reader.read()?;
        Ok(GlobalData { kind, data: reader.bytes(size as usize)? })
    })
}

fn read_changed_form<'a>(reader: &mut Reader<'a>) -> Result<ChangedForm<'a>> {
    let form = reader.read()?;
    let changes = reader.read()?;
    let kind_and_width: u8 = reader.read()?;
    let kind = Kind::from_number(kind_and_width & Kind::BITS)
        .ok_or_else(|| reader.invalid("a changed form of an unknown kind"))?;
    let layout = reader.read()?;
    let [size, unpacked]: [u32; 2] = match kind_and_width >> Kind::BITS.count_ones() {
        0 => reader.read::<[u8; 2]>()?.map(u32::from),
        1 => reader.read::<[u16; 2]>()?.map(u32::from),
        2 => reader.read()?,
        _ => return Err(reader.invalid("a changed form whose size has an unknown width")),
    };
    let bytes = reader.bytes(size as usize)?;
    let data = NonZero::new(unpacked).map_or(FormData::Plain(bytes), |size| FormData::Packed { bytes, size });
    Ok(ChangedForm { form, changes, kind, layout, data })
}

fn read_numbers(reader: &mut Reader<'_>) -> Result<Vec<u32>> {
    let count: u32 = reader.read()?;
    reader.list(count as usize)
}

fn read_history(mut block: Reader<'_>) -> Result<Vec<&[u8]>> {
    let count = block.read()?;
    let history = list(&mut block, count, text)?;
    block.finish()?;
    Ok(history)
}

/// Reads `count` things of several bytes each.
fn list<'a, T>(
    reader: &mut Reader<'a>,
    count: u32,
    mut item: impl FnMut(&mut Reader<'a>) -> Result<T>,
) -> Result<Vec<T>> {
    (0..count).map(|_| item(reader)).collect()
}

/// Reads text with its length in front.
fn text<'a>(reader: &mut Reader<'a>) -> Result<&'a [u8]> {
    let length: u16 = reader.read()?;
    reader.bytes(length.into())
}

/// Reads a piece with its size in front, which has to be read to its end.
fn block<'a>(reader: &mut Reader<'a>) -> Result<Reader<'a>> {
    let size: u32 = reader.read()?;
    Ok(Reader::new(reader.bytes(size as usize)?))
}

#[cfg(test)]
mod tests {
    use super::{ChangedForm, FormData, GlobalData, Kind, Save};
    use crate::{Error, plugin::Tag};

    /// Where the table of places of [`small_save`] is.
    const TABLE: std::ops::Range<usize> = 0x7d..0xe1;

    /// A save with a bit of everything, written down by hand after the code that saves in the original.
    fn small_save() -> Vec<u8> {
        let pieces: [&[u8]; 20] = [
            b"FO4_SAVEGAME\x40\0\0\0",
            b"\x0f\0\0\0\x07\0\0\0\x04\0Nora\x02\0\0\0\x05\0Vault\x04\x000d.1\x05\0Human",
            // A woman with 1.0 of 2.0 experience, and the lower half of the time before the upper one.
            b"\x01\0\0\0\x80\x3f\0\0\0\x40\x03\0\0\0\x02\0\0\0",
            // One pixel.
            b"\x01\0\0\0\x01\0\0\0\x0a\x0b\x0c\xff",
            b"\x44\x0a\x001.10.163.0",
            b"\x18\0\0\0\x02\x05\0A.esm\x05\0B.esm\x01\0\x05\0C.esl",
            // The places of the numbers of forms, of the history and of the other lists. Then how long these are.
            b"\x2f\x01\0\0\x43\x01\0\0\xe1\0\0\0\xeb\0\0\0\xf3\0\0\0\x26\x01\0\0",
            b"\x01\0\0\0\x01\0\0\0\x01\0\0\0\x03\0\0\0",
            &[0; 60],
            b"\x03\0\0\0\x02\0\0\0\x08\x09",
            b"\x64\0\0\0\0\0\0\0",
            // An actor, whose sizes have one byte each.
            b"\x40\0\x14\x01\0\0\x80\x01\x44\x03\0abc",
            // A quest, whose sizes have two. It has 300 times the letter a.
            b"\0\0\x02\x02\0\0\0\x48\x3d\x0d\0\x2c\x01",
            b"\x78\x9c\x4b\x4c\x1c\x05\xc4\x02\0\xd8\xa8\x71\xad",
            // A set of rules for names, without contents.
            b"\x80\x08\x01\0\0\0\0\x31\x44\0\0",
            b"\xe9\x03\0\0\x01\0\0\0\x07",
            b"\x02\0\0\0\0\0\0\0\0\x08\0\x01",
            b"\x01\0\0\0\x3c\0\0\0",
            b"\x08\0\0\0\x01\0\0\0",
            b"\x02\0hi",
        ];
        pieces.concat()
    }

    fn kind(tag: &[u8; 4]) -> Kind {
        Kind::from_tag(Tag(*tag)).unwrap()
    }

    #[test]
    fn reads_everything_in_a_save() {
        let data = small_save();
        let save = Save::read(&data).unwrap();

        let header = &save.header;
        assert_eq!((header.version, header.number, header.level, header.sex), (15, 7, 2, 1));
        assert_eq!(
            [header.name, header.place, header.play_time, header.race],
            [&b"Nora"[..], b"Vault", b"0d.1", b"Human"]
        );
        assert_eq!([header.experience, header.needed_experience], [1.0, 2.0]);
        assert_eq!(header.time, 0x2_0000_0003);
        assert_eq!((save.picture.width, save.picture.height, save.picture.pixels), (1, 1, &[10, 11, 12, 255][..]));
        assert_eq!((save.layout, save.game_version), (68, &b"1.10.163.0"[..]));
        assert_eq!((save.plugins, save.small_plugins), (vec![&b"A.esm"[..], b"B.esm"], vec![&b"C.esl"[..]]));
        assert_eq!(save.first, [GlobalData { kind: 3, data: &[8, 9] }]);
        assert_eq!(save.second, [GlobalData { kind: 100, data: &[] }]);
        assert_eq!(save.third, [GlobalData { kind: 1001, data: &[7] }]);
        assert_eq!((save.form_numbers, save.world_numbers), (vec![0, 0x0100_0800], vec![0x3c]));
        assert_eq!(save.history, [b"hi"]);
    }

    #[test]
    fn reads_changed_forms() {
        let data = small_save();
        let [actor, quest, rules] = Save::read(&data).unwrap().changed_forms.try_into().unwrap();
        let expected = ChangedForm {
            form: [0x40, 0, 0x14],
            changes: 0x8000_0001,
            kind: kind(b"ACHR"),
            layout: 68,
            data: FormData::Plain(b"abc"),
        };
        assert_eq!(actor, expected);
        assert_eq!(actor.contents().unwrap(), &b"abc"[..]);

        assert_eq!((quest.form, quest.changes, quest.kind, quest.layout), ([0, 0, 2], 2, kind(b"QUST"), 61));
        assert!(matches!(quest.data, FormData::Packed { size, .. } if size.get() == 300));
        assert_eq!(quest.contents().unwrap(), &[b'a'; 300][..]);

        assert_eq!((rules.form, rules.kind, rules.data), ([0x80, 8, 1], kind(b"INNR"), FormData::Plain(&[])));
    }

    #[test]
    fn writes_the_same_bytes() {
        let data = small_save();
        assert_eq!(Save::read(&data).unwrap().write().unwrap(), data);
    }

    #[test]
    fn every_number_in_the_table_of_places_matters() {
        for byte in TABLE {
            let mut data = small_save();
            data[byte] ^= 1;
            assert!(Save::read(&data).is_err(), "{byte:#x}");
        }
    }

    #[test]
    fn a_save_that_ends_early_or_late_is_an_error() {
        let mut data = small_save();
        for length in 0..data.len() {
            assert!(Save::read(&data[..length]).is_err(), "{length:#x}");
        }
        data.push(0);
        assert!(matches!(Save::read(&data), Err(Error::Unread { left: 1, .. })));
    }

    #[test]
    fn older_layouts_have_no_small_plugins() {
        let data = small_save();
        let mut save = Save::read(&data).unwrap();
        save.layout = 67;
        assert!(save.write().is_err(), "there is no place for the small plugin");

        save.small_plugins.clear();
        let old = save.write().unwrap();
        // Without the number of small plugins, and without the name of the one.
        assert_eq!(old.len(), data.len() - 2 - 7);
        assert_eq!(old[0x61..0x74], *b"\x0f\0\0\0\x02\x05\0A.esm\x05\0B.esm");
        assert_eq!(Save::read(&old).unwrap(), save);
    }

    #[test]
    fn only_versions_that_the_game_loads_are_read() {
        let mut data = small_save();
        for (version, is_known) in [(10, false), (11, true), (15, true), (16, false)] {
            data[0x10] = version;
            assert_eq!(Save::read(&data).is_ok(), is_known, "{version}");
        }
    }

    #[test]
    fn sizes_take_as_few_bytes_as_they_can() {
        // The byte with the kind and the width, and the sizes. The kind is 1.
        let expected: [(usize, &[u8]); 5] = [
            (0, b"\x01\x44\0\0"),
            (0xff, b"\x01\x44\xff\0"),
            (0x100, b"\x41\x44\0\x01\0\0"),
            (0xffff, b"\x41\x44\xff\xff\0\0"),
            (0x1_0000, b"\x81\x44\0\0\x01\0\0\0\0\0"),
        ];
        for (size, expected) in expected {
            let data = small_save();
            let contents = vec![1; size];
            let mut save = Save::read(&data).unwrap();
            save.changed_forms.truncate(1);
            save.changed_forms[0].data = FormData::Plain(&contents);
            let written = save.write().unwrap();
            assert_eq!(written[0xfa..][..expected.len()], *expected, "{size}");
            assert_eq!(Save::read(&written).unwrap(), save, "{size}");
        }
    }

    #[test]
    fn contents_of_another_size_are_an_error() {
        let data = small_save();
        let mut form = Save::read(&data).unwrap().changed_forms[1];
        let FormData::Packed { bytes, .. } = form.data else { panic!("the quest is compressed") };
        for size in [1, 299, 301, u32::MAX] {
            form.data = FormData::Packed { bytes, size: size.try_into().unwrap() };
            assert!(form.contents().is_err(), "{size}");
        }
        form.data = FormData::Packed { bytes: &bytes[..5], size: 300.try_into().unwrap() };
        assert!(form.contents().is_err());
    }

    #[test]
    fn what_does_not_fit_is_not_written() {
        let data = small_save();
        let save = Save::read(&data).unwrap();
        let long = vec![b'a'; 0x1_0000];
        let too_much = [
            Save { game_version: &long, ..save.clone() },
            Save { plugins: vec![b"A.esm"; 256], ..save.clone() },
            Save { small_plugins: vec![b"C.esl"; 0x1_0000], ..save.clone() },
            Save { picture: super::Picture { width: 2, ..save.picture }, ..save.clone() },
        ];
        assert!(too_much.iter().all(|save| save.write().is_err()));

        let largest = Save {
            game_version: &long[1..],
            plugins: vec![b"A.esm"; 255],
            small_plugins: vec![b"C.esl"; 0xffff],
            ..save
        };
        assert_eq!(Save::read(&largest.write().unwrap()).unwrap(), largest);
    }

    #[test]
    fn kinds_have_the_numbers_of_files() {
        assert_eq!([b"REFR", b"CELL", b"NPC_", b"INNR"].map(|tag| kind(tag).number()), [0, 6, 9, 49]);
        assert_eq!(Kind::from_number(50), None);
        assert_eq!(Kind::from_tag(Tag(*b"GMST")), None);
        assert_eq!(kind(b"FLST").to_string(), "FLST");
    }
}
