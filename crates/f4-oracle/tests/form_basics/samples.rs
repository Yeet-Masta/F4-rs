//! Forms of the owner, some of each type, here and in the game.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    sync::{LazyLock, Mutex},
};

use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Items, Record, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    activator::Activator,
    keyword::Keyword,
    list::DefaultObjects,
    load_order::{MAIN, Plugin, Slot},
};
use f4_oracle::{data, game::Game};

use super::{ID, Object, call, locked, write};

/// A record without scripts, which would need a machine in the game.
pub struct Raw {
    pub id: FormId,
    pub tag: Tag,
    flags: u32,
    version: u16,
    data: Vec<u8>,
}

/// Some forms of the game's main plugin.
pub struct Samples {
    pub records: Vec<Raw>,
    pub forms: Forms,
}

/// The same forms for all tests.
pub static SAMPLES: LazyLock<Samples> = LazyLock::new(Samples::new);

/// A plugin in which all numbers of forms stay as they are.
fn plugin() -> Plugin {
    Plugin {
        name: MAIN.to_owned(),
        header: Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    }
}

impl Samples {
    fn new() -> Self {
        /// How many forms of each type are enough, unless `F4_ALL_FORMS` is set.
        const ENOUGH: usize = 60;

        let path = data::files("esm").into_iter().find(|path| path.ends_with(MAIN)).expect("the main plugin");
        let contents = fs::read(path).unwrap();
        let mut by_type = BTreeMap::new();
        collect(plugin::read(&contents).unwrap().1, &mut by_type);

        // What the game's own code needs, such as the keywords of items.
        let needed: BTreeSet<FormId> = by_type[&DefaultObjects::TAG.0]
            .iter()
            .flat_map(|record| {
                let data = record.data().unwrap();
                let field = Fields::new(&data).map(Result::unwrap).find(|field| field.tag == Tag(*b"DNAM")).unwrap();
                let entries = field.data.as_chunks::<8>().0.iter();
                entries.map(|entry| FormId(u32::from_le_bytes(entry[4..].try_into().unwrap()))).collect::<Vec<_>>()
            })
            .collect();

        let mut records = Vec::new();
        for all in by_type.values() {
            let step = if env::var_os("F4_ALL_FORMS").is_some() { 1 } else { all.len().div_ceil(ENOUGH) };
            let chosen = all.iter().enumerate().filter(|(place, record)| {
                place % step == 0 || needed.contains(&FormId(record.id)) || FormId(record.id).is_built_in()
            });
            records.extend(chosen.map(|(_, record)| Raw::new(record)));
        }
        // The model of markers, in letters that the owner's plugin does not use.
        let model = b"MODL\x11\0editorMARKER.nif\0".to_vec();
        records.push(Raw { id: FormId(0xFF_FFF0), tag: Activator::TAG, flags: 0, version: 131, data: model });
        name_usual_keywords(&mut records);
        let mut file = [&b"TES4"[..], &[0; 20]].concat();
        records.iter().for_each(|record| file.extend(record.bytes()));
        let mut forms = Forms::default();
        forms.load(&plugin(), &file, None).unwrap();
        Self { records, forms }
    }

    /// The samples of some types.
    pub fn of(&self, is_wanted: impl Fn(Tag) -> bool) -> impl Iterator<Item = &Raw> {
        self.records.iter().filter(move |record| is_wanted(record.tag))
    }
}

/// Whether the game can read a form without others. Some types have lists of all their forms, or need more of the game.
/// Topics without a name take one of a list of settings, which belongs to dialogue.
pub fn can_be_alone(tag: Tag) -> bool {
    !matches!(&tag.0, b"DOBJ" | b"NAVI" | b"CPTH" | b"IDLE" | b"IMAD" | b"IMGS" | b"RACE" | b"REGN" | b"DIAL" | b"INFO")
}

/// Gives items of each type a keyword that they all have. The game itself has places for these, but names none.
fn name_usual_keywords(records: &mut [Raw]) {
    let mut keywords = records.iter().filter(|raw| raw.tag == Keyword::TAG).map(|raw| raw.id).collect::<Vec<_>>();
    let objects = records.iter_mut().find(|raw| raw.tag == DefaultObjects::TAG).unwrap();
    // Only its name is before the list.
    let start = objects.data.windows(4).position(|letters| letters == b"DNAM").unwrap() + 6;
    for entry in objects.data[start..].as_chunks_mut::<8>().0.iter_mut().filter(|entry| entry.starts_with(b"TK")) {
        entry[4..].copy_from_slice(&keywords.pop().unwrap().0.to_le_bytes());
    }
}

/// Collects the records of types that we know. What is in cells is left out.
fn collect<'a>(items: Items<'a>, by_type: &mut BTreeMap<[u8; 4], Vec<Record<'a>>>) {
    /// The flags of a deleted record, and of one that only changes a part of a form.
    const ODD: u32 = 0x20 | 0x4000;
    /// Settings are no forms.
    const SETTING: Tag = Tag(*b"GMST");

    for item in items {
        match item.unwrap() {
            Item::Group(group) if matches!(group.kind, GroupKind::CellPersistent(_) | GroupKind::CellTemporary(_)) => {}
            Item::Group(group) => collect(group.items, by_type),
            Item::Record(record) => {
                let is_known = Forms::has_type(record.tag) && record.tag != SETTING;
                if is_known && record.flags & (ODD | Record::IGNORED) == 0 {
                    by_type.entry(record.tag.0).or_default().push(record);
                }
            }
        }
    }
}

/// The game's keyword with this number, which its other forms find. Nothing but the number of it is known.
pub fn keyword(game: &Game, id: FormId) -> Object {
    const SET_ID: usize = 0x1_4015_4800;
    static KEYWORDS: Mutex<BTreeMap<FormId, Object>> = Mutex::new(BTreeMap::new());

    *locked(&KEYWORDS).entry(id).or_insert_with(|| {
        let form = game.create_form(Keyword::TAG).unwrap().address;
        call!(game, SET_ID, fn(Object, u32, bool), form, id.0, false);
        form
    })
}

impl Raw {
    fn new(record: &Record<'_>) -> Self {
        const IS_PACKED: u32 = 0x4_0000;
        let mut data = Vec::new();
        for field in Fields::new(&record.data().unwrap()).map(Result::unwrap) {
            if field.tag != Tag(*b"VMAD") {
                data.extend(bytes_of(field.tag, field.data));
            }
        }
        Self { id: FormId(record.id), tag: record.tag, flags: record.flags & !IS_PACKED, version: record.version, data }
    }

    fn bytes(&self) -> Vec<u8> {
        let numbers = [self.data.len() as u32, self.flags, self.id.0, 0, self.version.into()].map(u32::to_le_bytes);
        [&self.tag.0, numbers.as_flattened(), &self.data].concat()
    }

    /// Lets the game read it. The form gets its number, but does not get among all forms of the game.
    ///
    /// The game looks for its keywords at once, and only later for other forms.
    pub fn load(&self, game: &Game) -> Object {
        let keywords = SAMPLES.forms.parts(self.id).and_then(|parts| parts.keywords);
        for id in keywords.into_iter().flatten().map(|keyword| keyword.id) {
            keyword(game, id);
        }
        let form = game.load_form_with(self.tag, self.flags, self.version, &self.data).address;
        write(form, ID, self.id.0);
        form
    }
}

/// The bytes of a field, also if it is a large one.
fn bytes_of(tag: Tag, data: &[u8]) -> Vec<u8> {
    match u16::try_from(data.len()) {
        Ok(size) => [&tag.0, &size.to_le_bytes()[..], data].concat(),
        // Another field in front has the size.
        Err(_) => [b"XXXX\x04\0", &(data.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], data].concat(),
    }
}
