//! The owner's forms that menus can show, and their meshes.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    sync::LazyLock,
};

use f4_formats::{
    nif::Nif,
    plugin::{self, Fields, Header, Item, Items, Record, Tag},
};
use f4_forms::{
    FormId, Forms,
    equipment::extra::Sex,
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin},
};
use f4_oracle::data::{archives, files, path_of};
use f4_scene::menus::{Exhibit, exhibit};

/// What a player can carry, what stands for it in menus, and how both are shown.
const WANTED: [&[u8; 4]; 16] = [
    b"TRNS", b"MSWP", b"WEAP", b"ARMO", b"MISC", b"AMMO", b"ALCH", b"BOOK", b"KEYM", b"NOTE", b"LIGH", b"STAT",
    b"SCOL", b"MSTT", b"SPEL", b"MGEF",
];

/// A record of a plugin with its number in the game, without what scripts and translators need.
pub struct Raw {
    pub tag: Tag,
    /// The number that it has in its plugin.
    pub id: u32,
    pub flags: u32,
    pub version: u16,
    pub data: Vec<u8>,
}

/// The records of the official plugins in their order.
static RECORDS: LazyLock<Vec<(Plugin, Vec<Raw>)>> = LazyLock::new(|| {
    let is_official = |name: &str| ADD_ONS.iter().chain([&MAIN]).any(|other| name.eq_ignore_ascii_case(other));
    let mut contents = HashMap::new();
    let mut found = Vec::new();
    for path in files("esm") {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if is_official(&name) {
            let data = fs::read(&path).unwrap();
            let (header, _) = plugin::read(&data).unwrap();
            found.push(Found { name: name.clone(), written: path.metadata().unwrap().modified().unwrap(), header });
            contents.insert(name, data);
        }
    }
    let order = LoadOrder::new(found, &[], "").unwrap();
    let read = |plugin: &Plugin| {
        let mut records = Vec::new();
        keep(plugin::read(&contents[&plugin.name]).unwrap().1, &mut records);
        // The texts are in the records, where these say that they are not.
        (Plugin { header: Header::default(), ..plugin.clone() }, records)
    };
    order.plugins().iter().map(read).collect()
});

/// The forms of the official plugins.
pub static FORMS: LazyLock<Forms> = LazyLock::new(|| {
    let mut forms = Forms::default();
    for (plugin, records) in &*RECORDS {
        let mut contents = [&b"TES4"[..], &[0; 20]].concat();
        for Raw { tag, id, flags, version, data } in records {
            contents.extend(tag.0);
            let head = [data.len() as u32, *flags, *id, 0, (*version).into()];
            contents.extend(head.iter().flat_map(|number| number.to_le_bytes()));
            contents.extend(data);
        }
        forms.load(plugin, &contents, None).unwrap();
    }
    forms
});

/// The last record of each form of these types.
pub fn last_records(tags: &[&[u8; 4]]) -> BTreeMap<FormId, (&'static Plugin, &'static Raw)> {
    let all = RECORDS.iter().flat_map(|(plugin, records)| records.iter().map(move |record| (plugin, record)));
    let wanted = all.filter(|(_, record)| tags.iter().any(|tag| record.tag == Tag(**tag)));
    wanted.map(|(plugin, record)| (plugin.form_id(record.id), (plugin, record))).collect()
}

fn keep(items: Items<'_>, wanted: &mut Vec<Raw>) {
    for item in items {
        match item.unwrap() {
            Item::Group(group) => keep(group.items, wanted),
            Item::Record(record) if WANTED.iter().any(|tag| record.tag == Tag(**tag)) => {
                let data = record.data().unwrap();
                let fields = Fields::new(&data).map(Result::unwrap).flat_map(|field| match &field.tag.0 {
                    b"VMAD" => Vec::new(),
                    // Only whether there is a text matters. A plugin has its number, or 0.
                    b"DESC" if field.data.iter().all(|&byte| byte == 0) => b"DESC\x01\0\0".to_vec(),
                    b"DESC" | b"FULL" => [&field.tag.0[..], b"\x05\0Text\0"].concat(),
                    _ => {
                        let size = u16::try_from(field.data.len()).expect("no large field is needed here");
                        [&field.tag.0[..], &size.to_le_bytes(), field.data].concat()
                    }
                });
                let (tag, id, flags) = (record.tag, record.id, record.flags & !Record::COMPRESSED);
                wanted.push(Raw { tag, id, flags, version: record.version, data: fields.collect() });
            }
            Item::Record(_) => {}
        }
    }
}

/// The names of all meshes of the base game, without `Meshes` and in small letters.
static NAMES: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let all = archives().into_iter();
    all.flat_map(|(_, archive)| {
        archive.entries().iter().filter_map(|entry| in_meshes(path_of(entry))).collect::<Vec<_>>()
    })
    .collect()
});

fn in_meshes(path: &str) -> Option<String> {
    Some(path.to_ascii_lowercase().replace('/', "\\").strip_prefix("meshes\\")?.to_owned())
}

fn plain(path: &str) -> String {
    path.to_ascii_lowercase().replace('/', "\\")
}

/// Whether there is such a mesh.
pub fn exists(path: &str) -> bool {
    NAMES.contains(&plain(path))
}

/// Everything that can be in the list of an inventory and has a model, with what menus show.
pub fn exhibits() -> Vec<(FormId, Exhibit<'static>)> {
    let forms = &*FORMS;
    let mut all: Vec<FormId> = Vec::new();
    macro_rules! add {
        ($($table:ident),*) => { $(all.extend(forms.$table.iter().map(|form| form.id));)* };
    }
    add!(weapons, armor, misc_items, ammo, ingestibles, books, keys, holotapes, lights, spells, magic_effects);
    all.sort();
    all.into_iter().filter_map(|id| Some((id, exhibit(id, Sex::Male, forms, exists)?))).collect()
}

/// Reads those of the meshes that the owner has, each once, and hands them over with their path.
pub fn each_mesh<'a>(paths: impl IntoIterator<Item = &'a str>, mut see: impl FnMut(&str, Vec<u8>, Nif)) {
    let mut wanted: BTreeSet<String> = paths.into_iter().map(plain).collect();
    for (_, archive) in archives() {
        for entry in archive.entries() {
            let Some(path) = in_meshes(path_of(entry)).filter(|path| wanted.remove(path)) else { continue };
            let contents = archive.read(entry).unwrap();
            let mesh = Nif::read(&contents).unwrap();
            see(&path, contents, mesh);
        }
    }
}

/// Every so manieth of a list, so that a test ends soon. All of them if `F4_ALL_ITEMS` is set.
pub fn sample<T>(all: Vec<T>, one_of: usize) -> Vec<T> {
    let step = if std::env::var_os("F4_ALL_ITEMS").is_some() { 1 } else { one_of };
    all.into_iter().step_by(step).collect()
}
