//! What plugins of F4SE may call, although nothing in the game does: forms, scripts and menus, against the game's own
//! functions.

mod combat_styles;
mod filters;
mod forms;
mod logs;
mod menus;
mod models;
mod scripts;
mod trees;

use std::{collections::BTreeMap, fs, iter, sync::LazyLock};

use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormType, Forms,
    load_order::{Plugin, Slot},
    record::Origin,
};
use f4_oracle::{data, records::GameForm};

/// A record: the number of its form, its version and its fields, without scripts, which need a machine to run them.
type Contents = (u32, u16, Vec<u8>);

/// The records of one type in the owner's plugins.
fn records(tag: Tag) -> &'static [Contents] {
    fn visit(items: Items<'_>, all: &mut BTreeMap<[u8; 4], Vec<Contents>>) {
        /// The groups with other groups in them, which are large, and with nothing that is needed here.
        const PLACES: [Tag; 2] = [Tag(*b"CELL"), Tag(*b"WRLD")];
        for item in items {
            match item.unwrap() {
                Item::Record(record) => {
                    let data = record.data().unwrap();
                    let fields = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
                    let fields = fields.flat_map(|part| field(&part.tag.0, part.data)).collect();
                    all.entry(record.tag.0).or_default().push((record.id, record.version, fields));
                }
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if PLACES.contains(&tag)) => {}
                Item::Group(group) => visit(group.items, all),
            }
        }
    }
    static RECORDS: LazyLock<BTreeMap<[u8; 4], Vec<Contents>>> = LazyLock::new(|| {
        let mut all = BTreeMap::new();
        for path in data::files("esm") {
            visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut all);
        }
        all
    });
    &RECORDS[&tag.0]
}

fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(value.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(value.len() as u32).to_le_bytes()[..], tag, &[0; 2], value].concat();
    };
    [tag, &size.to_le_bytes()[..], value].concat()
}

/// The items of a `BSSimpleList`.
fn list(address: usize) -> Vec<usize> {
    let nodes = iter::successors(Some(GameForm { address }), |node| {
        // SAFETY: a node has an item and the address of the next one.
        Some(GameForm { address: unsafe { node.get(8) } }).filter(|node| node.address != 0)
    });
    // SAFETY: as above.
    nodes.map(|node| unsafe { node.get(0) }).filter(|&item| item != 0).collect()
}

/// The bytes of numbers, as fields have them.
fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// A made-up record.
fn record(tag: Tag, id: u32, fields: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let data: Vec<u8> = fields.iter().flat_map(|(tag, value)| field(tag, value)).collect();
    with_head(tag, id, &data)
}

/// Fields with the head of a record.
fn with_head(tag: Tag, id: u32, fields: &[u8]) -> Vec<u8> {
    [&tag.0[..], &numbers(&[fields.len() as u32, 0, id, 0, 131]), fields].concat()
}

/// The forms of a plugin with these records, whose numbers are as they say.
fn load(records: &[Vec<u8>]) -> Forms {
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(Tag(*b"TES4"), 0, &[]), records.concat()].concat(), None).unwrap();
    forms
}

/// Reads a record and leaves links as they are in it, as the game does at first.
fn read<T: FormType>(version: u16, data: &[u8]) -> Form<T> {
    let plugin = Plugin {
        name: String::new(),
        header: Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    Form::read(&Record::new(T::TAG, 0x800, version, data), Origin { plugin: &plugin, texts: None }, None).unwrap().0
}
