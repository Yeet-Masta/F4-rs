//! A made-up plugin with a few forms.

use std::time::SystemTime;

use f4_formats::plugin;
use f4_forms::{
    Forms,
    load_order::{Found, LoadOrder},
};

/// A field of a record.
pub fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

/// A field with text.
pub fn words(tag: &[u8; 4], text: &str) -> Vec<u8> {
    field(tag, format!("{text}\0").as_bytes())
}

/// A record with these fields.
pub fn record(tag: &[u8; 4], id: u32, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let numbers = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
    [&tag[..], numbers.as_flattened(), &data].concat()
}

/// The forms of a plugin with these records, which is a master and the first one.
pub fn forms(records: &[Vec<u8>]) -> Forms {
    const MASTER: u32 = 1;
    const NAME: &str = "Made up.esm";
    let start = [1.0_f32.to_le_bytes(), 0_u32.to_le_bytes(), 0x1000_u32.to_le_bytes()];
    let data = [record(b"TES4", 0, MASTER, &[field(b"HEDR", start.as_flattened())]), records.concat()].concat();
    let header = plugin::read(&data).unwrap().0;
    let found = Found { name: NAME.to_owned(), written: SystemTime::UNIX_EPOCH, header };
    let order = LoadOrder::new(vec![found], &[], &format!("*{NAME}\n")).unwrap();
    let mut forms = Forms::default();
    forms.load(&order.plugins()[0], &data, None).unwrap();
    forms
}
