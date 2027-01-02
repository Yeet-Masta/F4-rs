//! Races and body parts of the owner's plugins, as we read them and as the game does.

use std::{fs, sync::LazyLock};

use f4_core::name::Name;
use f4_formats::plugin::{self, GroupKind, Header, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    body::BodyParts,
    load_order::{Plugin, Slot},
    race::Race,
    store::{Stored, Table},
};
use f4_oracle::{data, game::Game, records::GameForm};

/// A record, with a number that no other has.
struct Record {
    tag: Tag,
    id: FormId,
    version: u16,
    data: Vec<u8>,
}

static RECORDS: LazyLock<Vec<Record>> = LazyLock::new(|| {
    let mut records = Vec::new();
    for path in data::files("esm") {
        let contents = fs::read(path).unwrap();
        collect(plugin::read(&contents).unwrap().1, &mut records);
    }
    records
});

fn collect(items: Items<'_>, records: &mut Vec<Record>) {
    /// The flag of a record that only changes a part of a form.
    const PARTIAL: u32 = 0x4000;
    const WANTED: [Tag; 2] = [Race::TAG, BodyParts::TAG];
    for item in items {
        match item.unwrap() {
            Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if WANTED.contains(&tag)) => {
                collect(group.items, records);
            }
            Item::Record(record) if WANTED.contains(&record.tag) && record.flags & PARTIAL == 0 => {
                let id = FormId(0x800 + records.len() as u32);
                let data = record.data().unwrap().into_owned();
                records.push(Record { tag: record.tag, id, version: record.version, data });
            }
            _ => {}
        }
    }
}

/// All forms of ours. Links keep their numbers, as they do in the game while it reads single records.
static FORMS: LazyLock<Forms> = LazyLock::new(|| {
    let mut contents = [&b"TES4"[..], &[0; 20]].concat();
    for Record { tag, id, version, data } in &*RECORDS {
        contents.extend(tag.0);
        let head = [data.len() as u32, 0, id.0, 0, (*version).into()];
        contents.extend(head.iter().flat_map(|number| number.to_le_bytes()));
        contents.extend(data);
    }
    let plugin = Plugin {
        name: String::new(),
        header: Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let mut forms = Forms::default();
    forms.load(&plugin, &contents, None).unwrap();
    forms
});

/// All forms of a type, as ours and as the game's.
pub fn forms<T: Stored + 'static>(game: &Game) -> Vec<(&'static T, GameForm)> {
    let table: &Table<T> = T::table(&FORMS);
    let records = RECORDS.iter().filter(|record| record.tag == T::TAG);
    let pairs = records.map(|record| {
        let ours = table.get(record.id).unwrap_or_else(|| panic!("{} is missing", record.id));
        (&ours.data, game.load_form(record.tag, record.version, &record.data))
    });
    pairs.collect()
}

/// The address of a part of a body in the game, by its kind.
pub fn part_in_game(body: &GameForm, kind: u8) -> usize {
    const PARTS: usize = 0x58;
    // SAFETY: a `BGSBodyPartData` has the addresses of its parts here, one for each of 26 kinds.
    unsafe { body.get(PARTS + usize::from(kind) * 8) }
}

/// The name of a body's first bone, to tell which one it is.
pub fn title(body: &BodyParts) -> Name {
    Name::new(body.skeleton.path.as_deref().unwrap_or("no skeleton"))
}
