//! String tables (`.strings`, `.dlstrings`, `.ilstrings`): the text of a plugin in one language.
//!
//! A plugin with [`Header::localized`](crate::plugin::Header::localized) has numbers in place of its text.
//! Names are in `.strings`, descriptions in `.dlstrings` and dialogue in `.ilstrings`.

use std::collections::HashMap;

use crate::{
    Result,
    reader::{Reader, text},
};

/// The texts of one file by their numbers.
#[derive(Clone, Debug, Default)]
pub struct StringTable {
    texts: HashMap<u32, Box<str>>,
    unused: usize,
}

/// How a string table stores the ends of its texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEnds {
    /// With a zero byte, in `.strings`.
    Zero,
    /// With a size in front, in `.dlstrings` and `.ilstrings`.
    Size,
}

impl StringTable {
    /// Reads a whole file.
    ///
    /// # Errors
    ///
    /// If the data is no such file.
    pub fn read(data: &[u8], ends: TextEnds) -> Result<Self> {
        let mut reader = Reader::new(data);
        let [count, size]: [u32; 2] = reader.read()?;
        let list: Vec<[u32; 2]> = reader.list(count as usize)?;
        let block = reader.bytes(size as usize)?;
        reader.finish()?;

        // Several numbers can share a text.
        let mut used: HashMap<u32, usize> = HashMap::with_capacity(list.len());
        let mut texts = HashMap::with_capacity(list.len());
        for [id, offset] in list {
            let mut reader = Reader::new(block);
            reader.bytes(offset as usize)?;
            let bytes = match ends {
                TextEnds::Zero => reader.until_zero()?,
                TextEnds::Size => {
                    let size: u32 = reader.read()?;
                    reader.bytes(size as usize)?
                }
            };
            used.insert(offset, reader.position() - offset as usize);
            texts.insert(id, text(bytes).into());
        }
        Ok(Self { texts, unused: block.len().saturating_sub(used.values().sum()) })
    }

    /// The text with this number.
    pub fn get(&self, id: u32) -> Option<&str> {
        self.texts.get(&id).map(AsRef::as_ref)
    }

    /// How many texts there are.
    pub fn len(&self) -> usize {
        self.texts.len()
    }

    /// Whether there is no text.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// How many bytes of the file belong to no text. The game's own tables have none.
    pub fn unused(&self) -> usize {
        self.unused
    }
}

#[cfg(test)]
mod tests {
    use super::{StringTable, TextEnds};

    fn table(list: &[[u32; 2]], block: &[u8]) -> Vec<u8> {
        let numbers = [&[[list.len() as u32, block.len() as u32]], list].concat();
        [&numbers.as_flattened().iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>()[..], block].concat()
    }

    #[test]
    fn reads_both_kinds() {
        let strings = StringTable::read(&table(&[[7, 0], [9, 3], [8, 0]], b"hi\0caf\xe9\0"), TextEnds::Zero).unwrap();
        assert_eq!([7, 8, 9, 1].map(|id| strings.get(id)), [Some("hi"), Some("hi"), Some("café"), None]);
        assert_eq!((strings.len(), strings.unused()), (3, 0));
        let strings = StringTable::read(&table(&[[7, 1]], "x\x06\0\0\0café\0".as_bytes()), TextEnds::Size).unwrap();
        assert_eq!((strings.get(7), strings.unused()), (Some("café"), 1));
    }

    #[test]
    fn a_text_outside_the_file_is_an_error() {
        assert!(StringTable::read(&table(&[[7, 9]], b"hi\0"), TextEnds::Zero).is_err());
        assert!(StringTable::read(&table(&[[7, 0]], b"hi"), TextEnds::Zero).is_err());
    }
}
