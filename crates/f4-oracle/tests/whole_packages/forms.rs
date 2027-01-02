//! The forms that the owner's packages are about: of each only what type it is, and for lists also what is in them.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    sync::OnceLock,
};

use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Items, Tag};
use f4_forms::{
    Any, FormId, Forms, Link,
    form::number,
    load_order::{Plugin, Slot},
    package::{InputValue, TargetChoice},
};
use f4_oracle::data;

use crate::memory::{Address, class, put, room};

const LIST: Tag = Tag(*b"FLST");

/// The form that a target means, if it means one.
fn form_of(target: TargetChoice) -> Option<Link<Any>> {
    match target {
        TargetChoice::Object(form) | TargetChoice::Linked(form) | TargetChoice::Keyword(form) => form,
        _ => None,
    }
}

/// The records of these forms: their types, and what is in them if they are lists.
fn records(wanted: &BTreeSet<u32>) -> BTreeMap<u32, (Tag, Vec<u32>)> {
    fn visit(items: Items<'_>, use_record: &mut impl FnMut(&plugin::Record<'_>)) {
        /// Only places and talks are in these, and there are many.
        const OTHERS: [&[u8; 4]; 4] = [b"CELL", b"WRLD", b"DIAL", b"QUST"];
        for item in items {
            match item.unwrap() {
                Item::Record(record) => use_record(&record),
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if OTHERS.contains(&&tag.0)) => {}
                Item::Group(group) => visit(group.items, use_record),
            }
        }
    }
    let mut found = BTreeMap::new();
    for path in data::files("esm") {
        let data = fs::read(path).unwrap();
        visit(plugin::read(&data).unwrap().1, &mut |record| {
            if !wanted.contains(&record.id) {
                return;
            }
            let data = if record.tag == LIST { record.data().unwrap().into_owned() } else { Vec::new() };
            let links = Fields::new(&data).map(|field| field.unwrap()).filter(|field| &field.tag.0 == b"LNAM");
            let links = links.map(|field| u32::from_le_bytes(field.data.try_into().unwrap())).collect();
            found.entry(record.id).or_insert((record.tag, links));
        });
    }
    found
}

/// A plugin with nothing but these forms.
fn plugin(records: &BTreeMap<u32, (Tag, Vec<u32>)>) -> Vec<u8> {
    const VERSION: u16 = 131;
    let field = |tag: &[u8; 4], data: &[u8]| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
    let record = |tag: Tag, id: u32, data: &[u8]| {
        let head = [data.len() as u32, 0, id, 0].map(u32::to_le_bytes).concat();
        [&tag.0[..], &head, &VERSION.to_le_bytes(), &[0; 2], data].concat()
    };
    let mut groups: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
    for (&id, (tag, links)) in records {
        let links: Vec<u8> = links.iter().flat_map(|link| field(b"LNAM", &link.to_le_bytes())).collect();
        groups.entry(tag.0).or_default().extend(record(*tag, id, &links));
    }
    let group = |(tag, records): (&[u8; 4], &Vec<u8>)| {
        [&b"GRUP"[..], &(records.len() as u32 + 24).to_le_bytes(), tag, &[0; 12], records].concat()
    };
    let head = record(Tag(*b"TES4"), 0, &field(b"HEDR", &[0; 12]));
    [head, groups.iter().flat_map(group).collect()].concat()
}

/// All forms that there are.
pub fn forms() -> &'static Forms {
    static FORMS: OnceLock<Forms> = OnceLock::new();
    FORMS.get_or_init(|| {
        let mut wanted = BTreeSet::new();
        crate::each_package(|record| {
            let package = crate::read(record.version, &record.data().unwrap());
            for input in &package.inputs {
                if let InputValue::Reference(target) | InputValue::Target(target) = input.value {
                    wanted.extend(form_of(target.who).map(|form| form.id.0));
                }
            }
        });
        let mut found = records(&wanted);
        let inside: BTreeSet<_> = found.values().flat_map(|(_, links)| links.iter().copied()).collect();
        for (id, record) in records(&inside) {
            found.entry(id).or_insert(record);
        }
        let plugin_of_tests = Plugin {
            name: "Test.esm".to_owned(),
            header: Header::default(),
            slot: Slot::Normal(0xff),
            masters: (0..0xff).map(Slot::Normal).collect(),
        };
        let mut forms = Forms::default();
        forms.load(&plugin_of_tests, &plugin(&found), None).unwrap();
        forms
    })
}

/// The object of the game for a form, or 0 if there is none.
pub fn object_of(id: FormId) -> Address {
    thread_local! {
        static OBJECTS: RefCell<HashMap<FormId, Address>> = RefCell::default();
        static CLASS: Address = class("a form", &[]);
    }
    let Some(tag) = forms().type_of(id) else { return 0 };
    if let Some(object) = OBJECTS.with_borrow(|objects| objects.get(&id).copied()) {
        return object;
    }
    let form = room(0x400);
    OBJECTS.with_borrow_mut(|objects| objects.insert(id, form));
    put(form, 0, CLASS.with(|&it| it));
    put(form, 0x14, id.0);
    put(form, 0x1a, number::number(tag).unwrap());
    if let Some(list) = forms().get(Link::<f4_forms::list::FormList>::new(id)) {
        let inside: Vec<_> = list.data.forms.iter().flatten().map(|link| object_of(link.id)).collect();
        let inside: Vec<_> = inside.into_iter().filter(|&form| form != 0).collect();
        let items = room(inside.len().max(1) * 8);
        for (place, &form) in inside.iter().enumerate() {
            put(items, place * 8, form);
        }
        put(form, 0x20, items);
        put(form, 0x28, inside.len() as u32);
        put(form, 0x30, inside.len() as u32);
    }
    form
}
