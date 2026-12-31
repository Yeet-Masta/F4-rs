//! Reading the fields of records.

use f4_formats::{
    plugin::Tag,
    reader::{Number, Reader, text},
    strings::StringTable,
};

use crate::{FormId, Link, load_order::Plugin};

/// The translated texts of a plugin.
#[derive(Debug)]
pub struct Texts {
    /// The file that ends in `.strings`: names and other short texts.
    pub names: StringTable,
    /// The file that ends in `.dlstrings`: descriptions.
    pub descriptions: StringTable,
    /// The file that ends in `.ilstrings`: what people say.
    pub speech: StringTable,
}

/// Where a record is from.
#[derive(Clone, Copy, Debug)]
pub struct Origin<'a> {
    /// The plugin.
    pub plugin: &'a Plugin,
    /// Its texts, if they are in files of their own.
    pub texts: Option<&'a Texts>,
}

/// A field of a record, which is read from its start to its end.
#[derive(Debug)]
pub struct Field<'a> {
    /// What it is, for this type of record.
    pub tag: Tag,
    /// The version of the editor's format for the record.
    pub version: u16,
    origin: Origin<'a>,
    reader: Reader<'a>,
    is_used: bool,
}

impl<'a> Field<'a> {
    pub(crate) fn new(tag: Tag, data: &'a [u8], version: u16, origin: Origin<'a>) -> Self {
        Self { tag, version, origin, reader: Reader::new(data), is_used: false }
    }

    /// How many bytes are left.
    pub fn left(&self) -> usize {
        self.reader.left()
    }

    /// Whether anything asked for the contents.
    pub(crate) fn is_used(&self) -> bool {
        self.is_used
    }

    /// Reads a number, or gives nothing if there are not enough bytes.
    pub fn number<T: Number>(&mut self) -> Option<T> {
        self.is_used = true;
        self.reader.read().ok()
    }

    /// Reads a number into `value`, which stays as it is if there are not enough bytes.
    pub fn set<T: Number>(&mut self, value: &mut T) {
        if let Some(number) = self.number() {
            *value = number;
        }
    }

    /// Reads the number of a form. 0 means that there is none.
    pub fn link<T>(&mut self) -> Option<Link<T>> {
        self.link_or_zero().filter(|link| link.id != FormId(0))
    }

    /// Reads the numbers of forms up to the end.
    pub fn links<T>(&mut self) -> Vec<Option<Link<T>>> {
        std::iter::from_fn(|| self.link_or_zero()).map(|link| Some(link).filter(|link| link.id != FormId(0))).collect()
    }

    fn link_or_zero<T>(&mut self) -> Option<Link<T>> {
        let id = self.number()?;
        Some(Link::new(if id == 0 { FormId(0) } else { self.origin.plugin.form_id(id) }))
    }

    /// Reads text up to the end or the first zero.
    pub fn text(&mut self) -> String {
        let bytes = self.rest();
        text(bytes.split(|&byte| byte == 0).next().unwrap_or_default()).into_owned()
    }

    /// Reads a name or another short text, which may be translated.
    pub fn translated(&mut self) -> String {
        self.text_of(|texts| &texts.names)
    }

    /// Reads a description, which may be translated.
    pub fn description(&mut self) -> String {
        self.text_of(|texts| &texts.descriptions)
    }

    /// Reads what somebody says, which may be translated.
    pub fn speech(&mut self) -> String {
        self.text_of(|texts| &texts.speech)
    }

    fn text_of(&mut self, table: impl Fn(&Texts) -> &StringTable) -> String {
        if !self.origin.plugin.header.localized {
            return self.text();
        }
        let id = self.number().unwrap_or(0);
        self.origin.texts.and_then(|texts| table(texts).get(id)).unwrap_or_default().to_owned()
    }

    /// Takes the bytes that are left.
    pub fn rest(&mut self) -> &'a [u8] {
        self.is_used = true;
        self.reader.bytes(self.reader.left()).unwrap_or_default()
    }

    /// Ignores the contents, because the game does.
    pub fn skip(&mut self) {
        self.rest();
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::plugin::Header;

    use super::*;
    use crate::{Any, load_order::Slot};

    #[test]
    fn links_become_numbers_of_the_running_game() {
        let plugin =
            Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(5), masters: Vec::new() };
        let data = [[0, 0, 0, 0], [1, 8, 0, 0], [7, 0, 0, 0], [1, 8, 0, 3]];
        let mut field = Field::new(Tag(*b"LNAM"), data.as_flattened(), 131, Origin { plugin: &plugin, texts: None });
        assert_eq!(field.link::<Any>(), None);
        let links: Vec<_> = field.links::<Any>().into_iter().map(|link| link.map(|link| link.id.0)).collect();
        assert_eq!(links, [Some(0x0500_0801), Some(7), Some(0x0500_0801)]);
        assert_eq!((field.left(), field.link::<Any>()), (0, None));
    }
}
