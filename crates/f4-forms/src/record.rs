//! Reading the fields of records.

use f4_formats::{
    plugin::Tag,
    reader::{Number, Reader, text},
    strings::StringTable,
};

use crate::{FormId, Link, actor_value::ActorValue, load_order::Plugin};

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
    /// Since this version of the editor's format, some records have all in `DNAM`, and `DATA` is empty.
    pub(crate) const NO_OLD_DATA: u16 = 0x3e;

    /// Before this version of the editor's format, numbers that belong to forms have two bytes, and two
    /// without a use after them.
    pub const LARGE_NUMBERS: u16 = 0x5e;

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

    /// Reads numbers into `values`. Those that there are not enough bytes for stay as they are.
    pub fn set_all<T: Number>(&mut self, values: &mut [T]) {
        values.iter_mut().for_each(|value| self.set(value));
    }

    /// Reads a byte that says yes or no into `value`, which stays as it is if there is no byte.
    pub fn set_bool(&mut self, value: &mut bool) {
        if let Some(number) = self.number::<u8>() {
            *value = number != 0;
        }
    }

    /// Reads the number of a form. 0 means that there is none.
    pub fn link<T>(&mut self) -> Option<Link<T>> {
        self.number_and_form().1.link()
    }

    /// Reads which actor value something is about.
    pub fn actor_value(&mut self) -> Option<Link<ActorValue>> {
        if self.version < ActorValue::FORMS {
            ActorValue::from_old_number(self.number().unwrap_or(0))
        } else {
            self.link()
        }
    }

    /// Reads the numbers of forms up to the end.
    pub fn links<T>(&mut self) -> Vec<Option<Link<T>>> {
        std::iter::from_fn(|| (self.left() >= 4).then(|| self.link())).collect()
    }

    /// Reads forms with a number each, up to the end. If a form is there again, the last number counts.
    pub fn links_with_numbers<T>(&mut self) -> Vec<(Link<T>, u32)> {
        let mut pairs: Vec<(Link<T>, u32)> = Vec::new();
        while self.left() >= 8 {
            let link = self.link();
            let mut number = self.number().unwrap_or(0);
            if self.version < Self::LARGE_NUMBERS {
                number &= 0xFFFF;
            }
            let Some(link) = link else { continue };
            match pairs.iter_mut().find(|(other, _)| *other == link) {
                Some((_, old)) => *old = number,
                None => pairs.push((link, number)),
            }
        }
        pairs
    }

    /// Reads a number that may be that of a form. Gives it as it is and as the number of a form.
    pub fn number_and_form(&mut self) -> (u32, FormId) {
        let id = self.number().unwrap_or(0);
        (id, if id == 0 { FormId(0) } else { self.origin.plugin.form_id(id) })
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

    /// Takes the next bytes, or gives nothing if there are not enough.
    pub fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        self.is_used = true;
        self.reader.bytes(count).ok()
    }

    /// Says that the contents are broken.
    pub(crate) fn reject(&mut self) {
        self.is_used = false;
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
