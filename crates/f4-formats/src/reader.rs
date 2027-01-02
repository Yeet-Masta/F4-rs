//! Reads numbers, text and blocks from bytes, one after another.

use std::borrow::Cow;

use encoding_rs::WINDOWS_1252;

use crate::{Error, Result};

/// A place in some bytes. All numbers in the game's files have their lowest byte first.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

/// A number that a [`Reader`] can read.
pub trait Number: Copy {
    /// Reads one.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    fn read(reader: &mut Reader) -> Result<Self>;
}

macro_rules! numbers {
    ($($type:ty)*) => {$(
        impl Number for $type {
            fn read(reader: &mut Reader) -> Result<Self> {
                reader.array().map(Self::from_le_bytes)
            }
        }
    )*};
}
numbers!(u8 u16 u32 u64 i8 i16 i32 i64 f32);

impl<T: Number + Default, const N: usize> Number for [T; N] {
    fn read(reader: &mut Reader) -> Result<Self> {
        let mut numbers = [T::default(); N];
        for number in &mut numbers {
            *number = reader.read()?;
        }
        Ok(numbers)
    }
}

impl<'a> Reader<'a> {
    /// Starts at the beginning of `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// How many bytes were read so far.
    pub fn position(&self) -> usize {
        self.position
    }

    /// How many bytes are left.
    pub fn left(&self) -> usize {
        self.data.len() - self.position
    }

    /// Reads a number, or an array of them.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    pub fn read<T: Number>(&mut self) -> Result<T> {
        T::read(self)
    }

    /// Reads `count` numbers.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    pub fn list<T: Number>(&mut self, count: usize) -> Result<Vec<T>> {
        // A broken count must not reserve more memory than the data can fill.
        let mut list = Vec::with_capacity(count.min(self.left()));
        for _ in 0..count {
            list.push(self.read()?);
        }
        Ok(list)
    }

    /// Reads the next `count` bytes.
    ///
    /// # Errors
    ///
    /// If there are fewer left.
    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self.position.checked_add(count).filter(|&end| end <= self.data.len());
        let end = end.ok_or(Error::EndOfData { position: self.position, wanted: count, left: self.left() })?;
        let bytes = &self.data[self.position..end];
        self.position = end;
        Ok(bytes)
    }

    /// Reads the bytes up to the next zero byte, and that byte, which is not part of the result.
    ///
    /// # Errors
    ///
    /// If no zero byte follows.
    pub fn until_zero(&mut self) -> Result<&'a [u8]> {
        let length = self.data[self.position..].iter().position(|&byte| byte == 0);
        let bytes = self.bytes(length.ok_or_else(|| self.invalid("text without an end"))?)?;
        self.position += 1;
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut array = [0; N];
        array.copy_from_slice(self.bytes(N)?);
        Ok(array)
    }

    /// Checks that everything was read.
    ///
    /// # Errors
    ///
    /// If something is left.
    pub fn finish(self) -> Result<()> {
        match self.left() {
            0 => Ok(()),
            left => Err(Error::Unread { position: self.position, left }),
        }
    }

    /// An error at the current place.
    pub fn invalid(&self, problem: impl Into<String>) -> Error {
        Error::Invalid { position: self.position, problem: problem.into() }
    }
}

/// The text in `bytes`, up to the first zero byte.
///
/// The game's English text and file names are in the encoding of western Windows, all other languages in
/// UTF-8. Nothing in a file says which, but no text of the first kind is valid in the second.
pub fn text(bytes: &[u8]) -> Cow<'_, str> {
    let bytes = bytes.split(|&byte| byte == 0).next().unwrap_or_default();
    str::from_utf8(bytes).map_or_else(|_| WINDOWS_1252.decode_without_bom_handling(bytes).0, Cow::Borrowed)
}

/// The bytes of a text, from which [`text`] makes the same text again if there is no zero in it.
///
/// They are in the encoding of western Windows if that has all of its letters.
pub fn text_bytes(text: &str) -> Cow<'_, [u8]> {
    match WINDOWS_1252.encode(text) {
        (bytes, _, false) if str::from_utf8(&bytes).is_err() => bytes,
        _ => Cow::Borrowed(text.as_bytes()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Reader, text, text_bytes};
    use crate::Error;

    #[test]
    fn reads_in_order() {
        let mut reader = Reader::new(&[1, 2, 0, 0, 0, 0x80, 0x3f, 9]);
        assert_eq!(reader.read::<u8>().unwrap(), 1);
        assert_eq!(reader.read::<[u8; 2]>().unwrap(), [2, 0]);
        assert_eq!(reader.position(), 3);
        assert_eq!(reader.read::<f32>().unwrap(), 1.0);
        assert!(matches!(reader.clone().finish(), Err(Error::Unread { position: 7, left: 1 })));
        assert!(matches!(reader.read::<u16>(), Err(Error::EndOfData { position: 7, wanted: 2, left: 1 })));
        assert_eq!(reader.bytes(1).unwrap(), [9]);
        reader.finish().unwrap();
    }

    #[test]
    fn a_broken_count_is_an_error() {
        assert!(Reader::new(&[0; 8]).list::<u32>(usize::MAX).is_err());
        assert!(Reader::new(&[0; 8]).bytes(usize::MAX).is_err());
    }

    #[test]
    fn text_is_western_or_utf_8() {
        assert_eq!(text(b"Mar\xeda\0rest"), "María");
        assert_eq!(text("Шлем".as_bytes()), "Шлем");
        assert_eq!(text(b""), "");
    }

    #[test]
    fn bytes_of_text_give_it_back() {
        assert_eq!(*text_bytes("María"), *b"Mar\xeda");
        assert_eq!(*text_bytes("Шлем"), *"Шлем".as_bytes());
        // In western Windows, these letters are the bytes of "é" in UTF-8.
        for name in ["María", "Шлем", "Ã©", "plain", ""] {
            assert_eq!(text(&text_bytes(name)), name);
        }
    }

    #[test]
    fn reads_until_zero() {
        let mut reader = Reader::new(b"ab\0c");
        assert_eq!(reader.until_zero().unwrap(), b"ab");
        assert_eq!(reader.position(), 3);
        assert!(reader.until_zero().is_err());
    }
}
