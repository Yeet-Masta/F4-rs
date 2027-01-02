//! Reading and writing the data of one part or one changed form.

use std::collections::HashMap;

use f4_formats::{
    Error, Result,
    reader::{self, Number},
};
use f4_forms::FormId;

use crate::fields::{self, Seen};

/// The numbers of forms that a save names, each once.
///
/// Three bytes stand for a form in a save. Their two highest bits say what the others are. Places in this list count
/// from 1, as place 0 always means no form.
#[derive(Clone, Debug, Default)]
pub struct FormNumbers {
    numbers: Vec<FormId>,
    places: HashMap<FormId, u32>,
}

/// The highest byte of forms that the game itself makes.
const CREATED: u32 = 0xff;
/// For a form of the first plugin: the rest is its number.
const OF_FIRST_PLUGIN: u32 = 0x40_0000;
/// For a form that the game made: the rest is its number.
const OF_GAME: u32 = 0x80_0000;
/// The place in the list that no number has.
const NO_FORM: u32 = 0;
/// What is left for a number, or for a place in the list.
const REST: u32 = 0x3f_ffff;

/// The highest number that has room in one of variable size.
const HIGHEST_COUNT: u32 = 0x3fff_ffff;

impl FormNumbers {
    /// The list that a file has. A 0 in it takes a place, such as that of a form whose plugin is gone.
    pub fn new(numbers: Vec<FormId>) -> Self {
        let places = (1..).zip(&numbers).map(|(place, &number)| (number, place)).collect();
        Self { numbers, places }
    }

    /// The list for the file, in the order of first use.
    pub fn numbers(&self) -> &[FormId] {
        &self.numbers
    }

    fn encode(&mut self, form: FormId) -> u32 {
        let (plugin, rest) = (form.0 >> 24, form.0 & 0xff_ffff);
        match plugin {
            0 if rest == 0 => NO_FORM,
            0 if rest <= REST => OF_FIRST_PLUGIN | rest,
            CREATED if rest <= REST => OF_GAME | rest,
            _ => *self.places.entry(form).or_insert_with(|| {
                self.numbers.push(form);
                // Never more than there are numbers of forms.
                self.numbers.len() as u32
            }),
        }
    }

    fn decode(&self, code: u32) -> Option<FormId> {
        let rest = code & REST;
        if code & OF_FIRST_PLUGIN != 0 {
            Some(FormId(rest))
        } else if code & OF_GAME != 0 {
            Some(FormId(CREATED << 24 | rest))
        } else if rest == NO_FORM {
            Some(FormId(0))
        } else {
            self.numbers.get(rest as usize - 1).copied()
        }
    }
}

/// Collects the data of one part or one form for a save.
#[derive(Debug)]
pub struct Writer<'a> {
    data: Vec<u8>,
    forms: &'a mut FormNumbers,
}

impl<'a> Writer<'a> {
    /// Starts with nothing. New numbers of forms go into `forms`.
    pub fn new(forms: &'a mut FormNumbers) -> Self {
        Self { data: Vec::new(), forms }
    }

    /// Writes bytes as they are. For a number, these are its `to_le_bytes`.
    pub fn bytes(&mut self, bytes: impl AsRef<[u8]>) {
        self.data.extend_from_slice(bytes.as_ref());
    }

    /// Writes which form is meant, or 0 for none.
    pub fn form(&mut self, form: FormId) {
        let [_, code @ ..] = self.forms.encode(form).to_be_bytes();
        self.bytes(code);
    }

    /// Writes a number of variable size: one, two or four bytes, whose two lowest bits say how many.
    ///
    /// Two bits are missing for higher numbers than 2^30 - 1, which nothing in a save comes near. They are written as
    /// that.
    pub fn count(&mut self, count: u32) {
        match count {
            0..0x40 => self.bytes([(count << 2) as u8]),
            0x40..0x4000 => self.bytes(((count << 2) as u16 | 1).to_le_bytes()),
            _ => self.bytes((count.min(HIGHEST_COUNT) << 2 | 2).to_le_bytes()),
        }
    }

    /// Writes text as it is, with its length in front. Only the first 65,535 bytes have room.
    pub fn text(&mut self, text: &[u8]) {
        let length = u16::try_from(text.len()).unwrap_or(u16::MAX);
        self.bytes(length.to_le_bytes());
        self.bytes(&text[..length.into()]);
    }

    /// Writes something with its length in front, as a [`count`](Self::count) of bytes.
    pub fn sized(&mut self, write: impl FnOnce(&mut Writer<'_>)) {
        let mut inner = Writer::new(self.forms);
        write(&mut inner);
        let data = inner.finish();
        // Nothing in a save comes near the highest count.
        self.count(u32::try_from(data.len()).unwrap_or(u32::MAX));
        self.bytes(data);
    }

    /// What was written.
    pub fn finish(self) -> Vec<u8> {
        self.data
    }
}

/// Reads the data of one part or one form from a save.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    data: reader::Reader<'a>,
    forms: &'a FormNumbers,
    version: u8,
    seen: Seen,
}

impl<'a> Reader<'a> {
    /// Starts at the beginning of `data`, which has the layout of a version.
    pub fn new(data: &'a [u8], forms: &'a FormNumbers, version: u8) -> Self {
        Self { data: reader::Reader::new(data), forms, version, seen: Seen::default() }
    }

    /// The version of the layout. Older ones have less.
    pub fn version(&self) -> u8 {
        self.version
    }

    /// Reads a number, or an array of them.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    pub fn read<T: Number>(&mut self) -> Result<T> {
        self.data.read()
    }

    /// Reads the next `count` bytes.
    ///
    /// # Errors
    ///
    /// If there are fewer left.
    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        self.data.bytes(count)
    }

    /// Reads which form is meant, or 0 for none.
    ///
    /// The plugins may be in another order than when the game was saved. So whoever makes this reader first changes
    /// the list of the file to the numbers that its forms have now.
    ///
    /// # Errors
    ///
    /// If there is not enough data left, or the file has no such form in its list.
    pub fn form(&mut self) -> Result<FormId> {
        let [high, middle, low] = self.read()?;
        let code = u32::from_be_bytes([0, high, middle, low]);
        self.forms.decode(code).ok_or_else(|| self.data.invalid(format!("no form has place {code}")))
    }

    /// Reads a number of variable size, as [`Writer::count`] writes it.
    ///
    /// # Errors
    ///
    /// If there is not enough data left, or the size is one that the game never writes.
    pub fn count(&mut self) -> Result<u32> {
        let [first] = self.read()?;
        let number = match first & 3 {
            0 => u32::from(first),
            1 => u32::from(u16::from_le_bytes([first, self.read()?])),
            2 => {
                let [second, third, fourth] = self.read()?;
                u32::from_le_bytes([first, second, third, fourth])
            }
            _ => return Err(self.data.invalid("a number of a size that does not exist")),
        };
        Ok(number >> 2)
    }

    /// Reads text with its length in front. Nothing says which encoding it has.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    pub fn text(&mut self) -> Result<&'a [u8]> {
        let length: u16 = self.read()?;
        self.bytes(length.into())
    }

    /// Whether the form that comes next is named at all. [`Self::form`] gives 0 for one whose plugin is gone too.
    pub(crate) fn names_form(&self) -> Result<bool> {
        Ok(self.data.clone().read::<[u8; 3]>()? != [0; 3])
    }

    /// Which shared things were read already.
    pub(crate) fn seen(&mut self) -> &mut Seen {
        &mut self.seen
    }

    /// Reads something that takes exactly `length` bytes.
    pub(crate) fn part<T>(
        &mut self,
        length: usize,
        read: impl FnOnce(&mut Self) -> fields::Result<T>,
    ) -> fields::Result<T> {
        let start = self.data.position();
        let mut part = self.clone();
        part.data = reader::Reader::new(self.bytes(length)?);
        let thing = read(&mut part).map_err(|stop| stop.behind(start))?;
        part.data.finish().map_err(|error| fields::Stop::from(error).behind(start))?;
        self.seen = part.seen;
        Ok(thing)
    }

    /// How many bytes are left.
    pub fn left(&self) -> usize {
        self.data.left()
    }

    /// Reads all that is left.
    pub fn rest(&mut self) -> &'a [u8] {
        // There are always as many bytes left as that.
        self.data.bytes(self.data.left()).unwrap_or_default()
    }

    /// An error at the current place.
    pub(crate) fn invalid(&self, problem: impl Into<String>) -> Error {
        self.data.invalid(problem)
    }

    /// Checks that everything was read.
    ///
    /// # Errors
    ///
    /// If something is left.
    pub fn finish(self) -> Result<()> {
        self.data.finish()
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::{FormNumbers, Reader, Writer};

    /// Writes forms and reads them again, and gives their bytes and the list.
    fn write(forms: &[u32]) -> (Vec<[u8; 3]>, Vec<FormId>) {
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        forms.iter().for_each(|&form| writer.form(FormId(form)));
        let data = writer.finish();

        let list = numbers.numbers().to_vec();
        let numbers = FormNumbers::new(list.clone());
        let mut reader = Reader::new(&data, &numbers, 68);
        for &form in forms {
            assert_eq!(reader.form().unwrap(), FormId(form));
        }
        reader.finish().unwrap();
        (data.as_chunks().0.to_vec(), list)
    }

    #[test]
    fn parts_have_their_length_in_front() {
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        writer.form(FormId(0x0100_0800));
        writer.sized(|part| {
            part.form(FormId(0x0200_0800));
            part.sized(|part| part.bytes([7; 64]));
        });
        // 64 bytes need a count of two bytes, and so do all 69 of them together.
        let data = [&[0, 0, 1, 0x15, 0x01, 0, 0, 2, 0x01, 0x01][..], &[7; 64]].concat();
        assert_eq!(writer.finish(), data);
    }

    #[test]
    fn three_bytes_stand_for_a_form() {
        let (data, list) = write(&[0x14, 0xff00_0801, 0x0100_0800, 0, 0x0200_0800, 0x0100_0800]);
        assert_eq!(data, [[0x40, 0, 0x14], [0x80, 0x08, 0x01], [0, 0, 1], [0, 0, 0], [0, 0, 2], [0, 0, 1]]);
        assert_eq!(list, [0x0100_0800, 0x0200_0800].map(FormId));
    }

    #[test]
    fn what_does_not_fit_into_22_bits_is_in_the_list() {
        let (data, list) = write(&[0x003f_ffff, 0xff3f_ffff, 0x0040_0000, 0xff40_0000]);
        assert_eq!(data, [[0x7f, 0xff, 0xff], [0xbf, 0xff, 0xff], [0, 0, 1], [0, 0, 2]]);
        assert_eq!(list, [0x0040_0000, 0xff40_0000].map(FormId));
    }

    #[test]
    fn a_form_that_is_gone_keeps_its_place() {
        let of_file = [0, 0x0100_0800, 0, 0, 0x0200_0800].map(FormId);
        let mut numbers = FormNumbers::new(of_file.to_vec());
        let mut reader = Reader::new(&[0, 0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 4, 0, 0, 5], &numbers, 68);
        assert_eq!([(); 5].map(|()| reader.form().unwrap()), [0, 0, 0x0100_0800, 0, 0x0200_0800].map(FormId));
        reader.finish().unwrap();

        let mut writer = Writer::new(&mut numbers);
        [0, 0x0200_0800, 0x0100_0800, 0x0100_0801].into_iter().for_each(|form| writer.form(FormId(form)));
        assert_eq!(writer.finish(), [0, 0, 0, 0, 0, 5, 0, 0, 2, 0, 0, 6]);
        assert_eq!(numbers.numbers(), [0, 0x0100_0800, 0, 0, 0x0200_0800, 0x0100_0801].map(FormId));
    }

    #[test]
    fn of_two_bits_the_one_for_the_first_plugin_counts() {
        let numbers = FormNumbers::default();
        assert_eq!(Reader::new(&[0xc0, 8, 1], &numbers, 68).form().unwrap(), FormId(0x801));
    }

    #[test]
    fn a_number_takes_as_many_bytes_as_it_needs() {
        let numbers = [
            (0, &[0][..]),
            (0x3f, &[0xfc]),
            (0x40, &[0x01, 0x01]),
            (0x3fff, &[0xfd, 0xff]),
            (0x4000, &[0x02, 0x00, 0x01, 0x00]),
            (0x3fff_ffff, &[0xfe, 0xff, 0xff, 0xff]),
        ];
        let mut forms = FormNumbers::default();
        for (number, bytes) in numbers {
            let mut writer = Writer::new(&mut forms);
            writer.count(number);
            assert_eq!(writer.finish(), bytes, "{number:#x}");

            let mut reader = Reader::new(bytes, &forms, 68);
            assert_eq!(reader.count().unwrap(), number);
            reader.finish().unwrap();
        }

        let mut writer = Writer::new(&mut forms);
        writer.count(0x4000_0000);
        assert_eq!(writer.finish(), [0xfe, 0xff, 0xff, 0xff]);
    }

    #[test]
    fn a_number_that_is_cut_off_is_an_error() {
        let forms = FormNumbers::default();
        for data in [&[][..], &[0x01], &[0x02, 0, 0], &[0x03, 0, 0, 0]] {
            assert!(Reader::new(data, &forms, 68).count().is_err(), "{data:?}");
        }
    }

    #[test]
    fn text_has_its_length_in_front() {
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        writer.text(b"Codsworth");
        writer.text(&[b'a'; 0x1_0000]);
        let data = writer.finish();
        assert_eq!(data[..11], *b"\x09\0Codsworth");
        assert_eq!(data[11..14], *b"\xff\xffa");
        assert_eq!(data.len(), 13 + 0xffff);
        assert_eq!(Reader::new(&data, &forms, 68).text().unwrap(), b"Codsworth");
    }

    #[test]
    fn a_place_outside_of_the_list_is_an_error() {
        assert!(Reader::new(&[0, 0, 2], &FormNumbers::new(vec![FormId(0x0100_0800)]), 68).form().is_err());
    }
}
