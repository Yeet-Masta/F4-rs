//! The list of texts that everything else names by their places.

use std::{borrow::Cow, collections::HashMap};

use f4_formats::reader;

use super::value::TextId;
use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, Text},
};

/// All names and texts of the machine.
///
/// The original has no two of them that differ only in case. Here they can, so that no script gets another spelling than
/// it had.
#[derive(Clone, Debug)]
pub struct Texts {
    list: LongList<Text>,
    /// Where each is. Only whoever adds some needs this, so those of a file come in with the first new one.
    places: HashMap<Box<[u8]>, TextId>,
}

impl Default for Texts {
    /// Begins with an empty text, as the original does.
    fn default() -> Self {
        Self { list: LongList(vec![Text::default()]), places: HashMap::new() }
    }
}

impl PartialEq for Texts {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
    }
}

impl Texts {
    /// A text as the file has it. A place that the list does not have is an empty text, as in the original.
    pub fn bytes(&self, id: TextId) -> &[u8] {
        self.list.0.get(id.0 as usize).map_or(&[], |text| &text.0)
    }

    /// A text. Nothing in a save says how it is encoded, see [`reader::text`].
    pub fn get(&self, id: TextId) -> Cow<'_, str> {
        reader::text(self.bytes(id))
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.list.0.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.list.0.is_empty()
    }

    /// The place of a text, which is added if it is not there. It is written in UTF-8.
    pub fn add(&mut self, text: &str) -> TextId {
        if self.places.is_empty() {
            let places = (0..).map(TextId);
            self.places = self.list.0.iter().zip(places).map(|(text, place)| (text.0.clone(), place)).collect();
        }
        if let Some(&place) = self.places.get(text.as_bytes()) {
            return place;
        }
        // A save has no room for more than this type can count.
        let place = TextId(self.list.0.len() as u32);
        let text: Box<[u8]> = text.as_bytes().into();
        self.list.0.push(Text(text.clone()));
        self.places.insert(text, place);
        place
    }
}

impl Field for Texts {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { list: Field::read(reader)?, places: HashMap::new() })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.list.write(writer);
    }
}

#[cfg(test)]
mod tests {
    use super::{TextId, Texts};

    #[test]
    fn each_text_is_there_once() {
        let mut texts = Texts::default();
        let places = ["", "Door", "door", "Mar\u{ed}a", "Door"].map(|text| texts.add(text));
        assert_eq!(places, [0, 1, 2, 3, 1].map(TextId));
        assert_eq!((texts.len(), &*texts.get(TextId(3))), (4, "Mar\u{ed}a"));
        assert_eq!(texts.bytes(TextId(4)), b"");
    }
}
