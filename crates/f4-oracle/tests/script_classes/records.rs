//! The forms of `Fallout4.esm`, for the port and as records for the game, with a few that are made here.

use std::{collections::HashMap, fs, sync::LazyLock};

use f4_formats::plugin::{self, Fields, Header, Item, Items, Tag};
use f4_forms::{
    FormId, Forms,
    load_order::{Plugin, Slot},
};
use f4_oracle::data;

/// A record as the game reads it.
#[derive(Debug)]
pub struct Raw {
    pub tag: Tag,
    pub flags: u32,
    pub version: u16,
    pub data: Vec<u8>,
}

static PLUGIN: LazyLock<Plugin> = LazyLock::new(|| {
    let name = "Fallout4.esm".into();
    Plugin { name, header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() }
});

/// The form that a record of the plugin means by a number.
pub fn form_id(number: u32) -> FormId {
    PLUGIN.form_id(number)
}

impl Raw {
    /// The keywords that it names, without those that do not exist.
    pub fn keywords(&self) -> impl Iterator<Item = FormId> {
        self.named(*b"KWDA")
    }

    /// The forms that it names in fields with a tag, without those that do not exist.
    pub fn named(&self, tag: [u8; 4]) -> impl Iterator<Item = FormId> {
        let fields = Fields::new(&self.data).map(Result::unwrap).filter(move |field| field.tag.0 == tag);
        let named = fields.flat_map(|field| field.data.as_chunks::<4>().0);
        named.map(|id| form_id(u32::from_le_bytes(*id))).filter(|&id| RECORDS.forms.type_of(id).is_some())
    }
}

/// Lists of spells, of which the game has none, and a spell for them.
pub const SPELL_LISTS: [FormId; 2] = [FormId(0x00ff_f100), FormId(0x00ff_f101)];
pub const SPELL: FormId = FormId(0x00ff_f102);
/// A variable that never changes.
pub const CONSTANT: FormId = FormId(0x00ff_f103);
/// Junk that has a component twice.
pub const JUNK: FormId = FormId(0x00ff_f104);
/// A radio.
pub const RADIO: FormId = FormId(0x00ff_f105);

/// The same as a piece of furniture.
pub const RADIO_BENCH: FormId = FormId(0x00ff_f106);
/// Packages that are based on another one, each of another kind. Only those of the first two can be.
pub const PACKAGES: [FormId; 3] = [FormId(0x00ff_f107), FormId(0x00ff_f108), FormId(0x00ff_f109)];

/// Everything that was read.
pub struct Records {
    pub forms: Forms,
    pub raw: HashMap<FormId, Raw>,
    /// The forms of each type, in the order of their numbers.
    pub kinds: HashMap<Tag, Vec<FormId>>,
}

const HEADER: usize = 24;

/// The records of the game without its add-ons, as far as functions for scripts look at them.
pub static RECORDS: LazyLock<Records> = LazyLock::new(read);

/// Types whose records these tests do not need. The first ones are most of the file, and the texts of the settings are in
/// other files.
const LEFT_OUT: [&[u8; 4]; 5] = [b"CELL", b"WRLD", b"NAVI", b"SCEN", b"GMST"];

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

fn record(tag: &[u8; 4], id: FormId, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let numbers = [data.len() as u32, flags, id.0, 0, 131].map(u32::to_le_bytes);
    [tag, numbers.as_flattened(), &data].concat()
}

fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let contents = records.concat();
    let size = (contents.len() as u32 + HEADER as u32).to_le_bytes();
    [&b"GRUP"[..], &size, tag, &[0; 12], &contents].concat()
}

fn made_up(component: FormId) -> Vec<u8> {
    let entry = |level: u16, form: FormId| {
        let form = form.0.to_le_bytes();
        field(b"LVLO", &[&level.to_le_bytes()[..], &[0; 2], &form, &1_u16.to_le_bytes(), &[0; 2]].concat())
    };
    let count = |count: u8| field(b"LLCT", &[count]);
    let spells = [count(3), entry(1, SPELL), entry(4, SPELL), entry(9, SPELL)];
    let components = [(component, 3_u32), (component, 5)].map(|(form, count)| [form.0, count].map(u32::to_le_bytes));
    let radio = field(b"FNAM", &(1_u16 << 4).to_le_bytes());
    let package = |(id, kind): (FormId, u8)| {
        let about = [&[0; 4][..], &[kind], &[0; 7]].concat();
        let based_on = [0, PACKAGES[0].0, 0].map(u32::to_le_bytes);
        record(b"PACK", id, 0, &[field(b"PKDT", &about), field(b"PKCU", based_on.as_flattened())])
    };
    [
        group(b"SPEL", &[record(b"SPEL", SPELL, 0, &[])]),
        group(b"LVSP", &[record(b"LVSP", SPELL_LISTS[0], 0, &spells), record(b"LVSP", SPELL_LISTS[1], 0, &[])]),
        group(b"GLOB", &[record(b"GLOB", CONSTANT, 1 << 6, &[field(b"FLTV", &4.5_f32.to_le_bytes())])]),
        group(b"MISC", &[record(b"MISC", JUNK, 0, &[field(b"CVPA", components.as_flattened().as_flattened())])]),
        group(b"ACTI", &[record(b"ACTI", RADIO, 0, std::slice::from_ref(&radio))]),
        group(b"FURN", &[record(b"FURN", RADIO_BENCH, 0, &[radio])]),
        group(b"PACK", &PACKAGES.into_iter().zip([18, 19, 5]).map(package).collect::<Vec<_>>()),
    ]
    .concat()
}

fn read() -> Records {
    /// The flag of a plugin whose texts are in files of their own. Without it, both read the numbers of the texts as if
    /// they were texts.
    const IS_LOCALIZED: u8 = 1 << 7;
    /// One of those that junk consists of.
    const COMPONENT: FormId = FormId(0x0001_fa8c);

    let data = fs::read(data::folder().join("Fallout4.esm")).unwrap();
    let size_of = |at: usize| u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
    let mut at = HEADER + size_of(0);
    let mut kept = data[..at].to_vec();
    kept[8] &= !IS_LOCALIZED;
    while at < data.len() {
        let end = at + size_of(at);
        if !LEFT_OUT.iter().any(|tag| **tag == data[at + 8..at + 12]) {
            kept.extend(&data[at..end]);
        }
        at = end;
    }
    kept.extend(made_up(COMPONENT));

    let mut records = Records { forms: Forms::default(), raw: HashMap::new(), kinds: HashMap::new() };
    records.forms.load(&PLUGIN, &kept, None).unwrap();
    records.take(plugin::read(&kept).unwrap().1);
    for kind in records.kinds.values_mut() {
        kind.sort_unstable();
    }
    assert!(records.forms.components.get(COMPONENT).is_some());
    records
}

impl Records {
    fn take(&mut self, items: Items<'_>) {
        const IS_COMPRESSED: u32 = 1 << 18;
        for item in items {
            match item.unwrap() {
                Item::Group(group) => self.take(group.items),
                Item::Record(record) => {
                    let data = record.data().unwrap();
                    let fields = Fields::new(&data).map(Result::unwrap);
                    let fields = fields.filter(|field| is_simple(record.tag, field.tag));
                    let data = fields.flat_map(|part| whole_field(part.tag, part.data)).collect();
                    let flags = record.flags & !IS_COMPRESSED;
                    let raw = Raw { tag: record.tag, flags, version: record.version, data };
                    self.raw.insert(form_id(record.id), raw);
                    self.kinds.entry(record.tag).or_default().push(form_id(record.id));
                }
            }
        }
    }

    pub fn of(&self, tag: &[u8; 4]) -> &[FormId] {
        &self.kinds[&Tag(*tag)]
    }
}

/// Whether the game can read a field without more of it than there is here. Scripts need a machine, and navigation meshes
/// and the animations of races need managers of their own.
fn is_simple(record: Tag, field: Tag) -> bool {
    match &record.0 {
        b"RACE" => [Tag(*b"KSIZ"), Tag(*b"KWDA")].contains(&field),
        _ => ![Tag(*b"VMAD"), Tag(*b"NVNM")].contains(&field),
    }
}

/// A field of any length.
fn whole_field(tag: Tag, value: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(value.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(value.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], value].concat();
    };
    [&tag.0, &size.to_le_bytes()[..], value].concat()
}
