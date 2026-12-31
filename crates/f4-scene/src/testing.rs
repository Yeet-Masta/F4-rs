//! Small plugins for tests.

use std::time::SystemTime;

use f4_formats::plugin::Header;
use f4_forms::{
    Forms,
    load_order::{Found, LoadOrder},
};

/// A record of a plugin.
pub fn record(tag: &str, id: u32, flags: u32, fields: &[(&str, &[u8])]) -> Vec<u8> {
    let mut data = Vec::new();
    for (tag, contents) in fields {
        data.extend(tag.as_bytes());
        data.extend((contents.len() as u16).to_le_bytes());
        data.extend(*contents);
    }
    let head = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
    [tag.as_bytes(), head.as_flattened(), &data].concat()
}

/// What stands at the start of a plugin.
pub fn header() -> Vec<u8> {
    record("TES4", 0, 0, &[("HEDR", &[0; 12])])
}

/// `first.esm` and `second.esm`, which builds on it.
pub fn order() -> LoadOrder {
    let found = |name: &str, masters: &[&str]| Found {
        name: name.into(),
        written: SystemTime::UNIX_EPOCH,
        header: Header {
            version: 1.0,
            masters: masters.iter().map(|&name| name.to_owned()).collect(),
            ..Header::default()
        },
    };
    let found = vec![found("second.esm", &["first.esm"]), found("first.esm", &[])];
    LoadOrder::new(found, &[], "*second.esm\n*first.esm").unwrap()
}

/// The forms of a plugin with these records.
pub fn forms(records: &[Vec<u8>]) -> Forms {
    let mut forms = Forms::default();
    forms.load(&order().plugins()[0], &[header(), records.concat()].concat(), None).unwrap();
    forms
}
