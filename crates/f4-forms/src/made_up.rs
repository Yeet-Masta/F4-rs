//! Made-up forms for tests that need some that know each other.

use f4_formats::plugin::{Header, Tag};

use crate::{
    Forms,
    load_order::{Plugin, Slot},
};

/// The bytes of numbers, as fields of records have them.
pub fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// A record of a plugin, with its type, the number of the form and its fields.
pub fn record(tag: Tag, id: u32, fields: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    for (tag, contents) in fields {
        data.extend(*tag);
        data.extend(u16::try_from(contents.len()).unwrap().to_le_bytes());
        data.extend(contents);
    }
    [&tag.0[..], &numbers(&[data.len() as u32, 0, id, 0, 131]), &data].concat()
}

/// The forms of a plugin with these records.
pub fn forms(records: &[Vec<u8>]) -> Forms {
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(Tag(*b"TES4"), 0, &[]), records.concat()].concat(), None).unwrap();
    forms
}
