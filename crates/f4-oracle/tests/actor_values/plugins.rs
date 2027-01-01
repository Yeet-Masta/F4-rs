//! The plugins of the owner, as both sides know them.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    sync::{LazyLock, Mutex, PoisonError},
};

use f4_formats::plugin::{self, Fields, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    class::Class,
    load_order::{Found, LoadOrder, Plugin},
    perk::Perk,
    person::Person,
    race::Race,
    store::Table,
};
use f4_oracle::{data, game::Game, records::GameForm};

/// The last record of a form.
struct Last {
    /// Whether it is in the first plugin. Others link to forms by the numbers of their own file.
    is_first: bool,
    version: u16,
    data: Vec<u8>,
}

/// All forms, and the records of those that the tests give to the game.
pub struct Plugins {
    pub forms: Forms,
    records: HashMap<FormId, Last>,
}

pub static PLUGINS: LazyLock<Plugins> = LazyLock::new(|| {
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let (mut forms, mut records) = (Forms::default(), HashMap::new());
    for plugin in order.plugins() {
        let data = &contents[&plugin.name];
        forms.load(plugin, data, None).unwrap();
        find(plugin::read(data).unwrap().1, plugin, &mut records);
    }
    Plugins { forms, records }
});

fn find(items: Items<'_>, plugin: &Plugin, records: &mut HashMap<FormId, Last>) {
    const WANTED: [Tag; 5] = [ActorValue::TAG, Class::TAG, Perk::TAG, Person::TAG, Race::TAG];
    for item in items {
        match item.unwrap() {
            Item::Record(record) if WANTED.contains(&record.tag) => {
                let data = without_others(record.tag, &record.data().unwrap());
                let last = Last { is_first: plugin.form_id(0xff_ffff).0 >> 24 == 0, version: record.version, data };
                records.insert(plugin.form_id(record.id), last);
            }
            Item::Record(_) => {}
            Item::Group(group) => find(group.items, plugin, records),
        }
    }
}

/// The fields of a record, without those for which the game would need more than its constructor of forms: scripts, and
/// nearly all of a race.
fn without_others(record: Tag, data: &[u8]) -> Vec<u8> {
    let is_kept = |field: Tag| match record {
        Race::TAG => field == Tag(*b"PRPS"),
        _ => field != Tag(*b"VMAD"),
    };
    let fields = Fields::new(data).map(|field| field.unwrap()).filter(|field| is_kept(field.tag));
    fields.flat_map(|field| [&field.tag.0[..], &(field.data.len() as u16).to_le_bytes(), field.data].concat()).collect()
}

/// The form that the game makes of a record, always the same for the same one. Only for those of the first plugin that no
/// other changes.
pub fn form(game: &Game, tag: Tag, id: FormId) -> Option<usize> {
    static MADE: LazyLock<Mutex<HashMap<FormId, usize>>> = LazyLock::new(Mutex::default);

    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&address) = made.get(&id) {
        return Some(address);
    }
    let Last { version, data, .. } = PLUGINS.records.get(&id).filter(|last| last.is_first)?;
    let GameForm { address } = game.load_form(tag, *version, data);
    // SAFETY: all forms have flags and their number there.
    unsafe {
        /// What a form has after its links were followed.
        const IS_INITIALIZED: u32 = 1 << 3;
        *((address + 0x10) as *mut u32) |= IS_INITIALIZED;
        *((address + 0x14) as *mut u32) = id.0;
    }
    made.insert(id, address);
    Some(address)
}

/// The forms of a type that [`form`] gives.
pub fn links<T>(table: &Table<T>) -> Vec<Link<T>> {
    let is_given = |id| PLUGINS.records.get(&id).is_some_and(|last| last.is_first);
    table.iter().filter(|form| is_given(form.id)).map(|form| Link::new(form.id)).collect()
}
