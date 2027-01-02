//! What is drawn of effects, compared with what the game's own code makes of them.
//!
//! The pictures of them are in `effects_draw_seen`, as a program with the game in it may only use so much memory.

mod falling;
mod glows;
mod lights;
mod models;
mod pictures;

use std::fs;

use f4_formats::plugin::{self, GroupKind, Header, Item, Items, Record};
use f4_forms::{
    Form, FormType,
    load_order::{Plugin, Slot},
    record::Origin,
};
use f4_oracle::data;

/// Each record of a type in the owner's plugins, with the version of its format and its data.
fn records<T: FormType>() -> Vec<(u16, Vec<u8>)> {
    fn visit<T: FormType>(items: Items<'_>, found: &mut Vec<(u16, Vec<u8>)>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => found.push((record.version, record.data().unwrap().to_vec())),
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if tag != T::TAG) => {}
                Item::Group(group) => visit::<T>(group.items, found),
            }
        }
    }
    let mut found = Vec::new();
    for path in data::files("esm") {
        visit::<T>(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut found);
    }
    found
}

/// What we read from such a record.
fn read<T: FormType>(version: u16, data: &[u8]) -> T {
    let plugin = Plugin {
        name: String::new(),
        header: Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let record = Record::new(T::TAG, 0x800, version, data);
    Form::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0.data
}
