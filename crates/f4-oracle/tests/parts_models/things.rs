//! The owner's forms that have parts, and their meshes.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    path::PathBuf,
    sync::{LazyLock, Mutex, atomic::Ordering},
};

use f4_core::random::Random;
use f4_formats::{
    archive::Archive,
    nif::{Block, Link as Child, Nif},
    plugin::{self, Fields, Header, Item, Items, Record, Tag},
};
use f4_forms::{
    FormId, Forms, Link,
    added::AddedEntries,
    draw::{Conditions, Draw, DrawSettings, Levels},
    instance::{Assembler, Assembly, Attached, Buildable, PartSettings, Wanted},
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin},
    part::Part,
};
use f4_oracle::data::{archives, files, path_of};
use f4_scene::parts::Files;

use super::{MOVES, is_loaded, locked};

const WANTED: [&[u8; 4]; 11] =
    [b"ARMA", b"KYWD", b"GLOB", b"MSWP", b"OMOD", b"MISC", b"WEAP", b"ARMO", b"FURN", b"NPC_", b"RACE"];

/// A record of a plugin, without what scripts and translators need.
pub struct Raw {
    pub tag: Tag,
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
        records.iter_mut().filter(|record| record.tag == Tag(*b"OMOD")).for_each(paint);
        if plugin.name.eq_ignore_ascii_case(MAIN) {
            records.extend(made_up_materials());
        }
        (Plugin { header: Header::default(), ..plugin.clone() }, records)
    };
    order.plugins().iter().map(read).collect()
});

/// The first one is there, and the other one is not.
const OTHER_MATERIALS: [&str; 2] = [r"Weapons\44\44.BGSM", r"Nowhere\Nothing.BGSM"];
const MADE_UP_SWAP: u32 = 0x00ff_f000;

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

/// For each of the other materials a list that puts it in the place of all.
fn made_up_materials() -> impl Iterator<Item = Raw> {
    (MADE_UP_SWAP..).zip(OTHER_MATERIALS).map(|(id, material)| {
        let data = [field(b"BNAM", b"*\0"), field(b"SNAM", format!("{material}\0").as_bytes())].concat();
        Raw { tag: Tag(*b"MSWP"), id, flags: 0, version: 131, data }
    })
}

/// Gives some parts materials or a color of their own, as hardly any of the owner's has that.
fn paint(part: &mut Raw) {
    let own = match part.id % 8 {
        1 => field(b"MODS", &MADE_UP_SWAP.to_le_bytes()),
        3 => field(b"MODS", &(MADE_UP_SWAP + 1).to_le_bytes()),
        5 => field(b"MODC", &0.375_f32.to_le_bytes()),
        _ => return,
    };
    let fields =
        Fields::new(&part.data).map(Result::unwrap).map(|other| (other.tag.0, field(&other.tag.0, other.data)));
    let mut fields: Vec<_> = fields.filter(|(tag, _)| !matches!(tag, b"MODS" | b"MODC")).collect();
    if let Some(model) = fields.iter().position(|(tag, _)| tag == b"MODL") {
        fields.insert(model + 1, (*b"OWN ", own));
        part.data = fields.into_iter().flat_map(|(_, field)| field).collect();
    }
}

fn keep(items: Items<'_>, wanted: &mut Vec<Raw>) {
    for item in items {
        match item.unwrap() {
            Item::Group(group) => keep(group.items, wanted),
            Item::Record(record) if WANTED.iter().any(|tag| record.tag == Tag(**tag)) => {
                let data = record.data().unwrap();
                let fields = Fields::new(&data).map(Result::unwrap).flat_map(|field| match &field.tag.0 {
                    b"VMAD" => Vec::new(),
                    b"DESC" | b"FULL" => [&field.tag.0[..], b"\x05\0Text\0"].concat(),
                    _ => match u16::try_from(field.data.len()) {
                        Ok(size) => [&field.tag.0[..], &size.to_le_bytes(), field.data].concat(),
                        // Nothing that is this large matters here.
                        Err(_) => Vec::new(),
                    },
                });
                let (tag, id, flags) = (record.tag, record.id, record.flags & !Record::COMPRESSED);
                wanted.push(Raw { tag, id, flags, version: record.version, data: fields.collect() });
            }
            Item::Record(_) => {}
        }
    }
}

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

/// The last record of each form of a type.
pub fn last_records(tag: &[u8; 4]) -> BTreeMap<FormId, (&'static Plugin, &'static Raw)> {
    let all = RECORDS.iter().flat_map(|(plugin, records)| records.iter().map(move |record| (plugin, record)));
    { all }
        .filter(|(_, record)| record.tag == Tag(*tag))
        .map(|(plugin, record)| (plugin.form_id(record.id), (plugin, record)))
        .collect()
}

/// The names of all meshes and materials in small letters, with their folder.
static NAMES: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let mut names = BTreeSet::new();
    for (_, archive) in archives() {
        names.extend(archive.entries().iter().map(|entry| plain(path_of(entry))));
    }
    names
});

fn plain(path: &str) -> String {
    path.to_ascii_lowercase().replace('/', "\\")
}

/// A mesh as the game gets it, and as we do. What the game leaves out of it here is not in ours either.
#[derive(Clone)]
struct Read {
    contents: Vec<u8>,
    mesh: Nif,
}

/// The owner's files.
pub struct Owned;

static MESHES: Mutex<BTreeMap<String, Option<Read>>> = Mutex::new(BTreeMap::new());

static ARCHIVES: LazyLock<Vec<(PathBuf, Archive)>> = LazyLock::new(archives);

static PLACES: LazyLock<HashMap<String, (usize, usize)>> = LazyLock::new(|| {
    let mut places = HashMap::new();
    for (number, (_, archive)) in ARCHIVES.iter().enumerate() {
        for (place, entry) in archive.entries().iter().enumerate() {
            places.entry(plain(path_of(entry))).or_insert((number, place));
        }
    }
    places
});

fn read(path: &str) -> Option<Read> {
    if let Some(made_up) = locked(&MADE_UP).get(&plain(path)) {
        return Some(made_up.clone());
    }
    let path = format!(r"meshes\{}", plain(path));
    // What moves is in another one.
    let known_as = format!("{path} {}", MOVES.load(Ordering::Relaxed));
    if let Some(known) = locked(&MESHES).get(&known_as) {
        return known.clone();
    }
    let read = PLACES.get(&path).map(|&(archive, entry)| {
        let archive = &ARCHIVES[archive].1;
        let contents = archive.read(&archive.entries()[entry]).unwrap();
        let mut mesh = Nif::read(&contents).unwrap();
        leave_out(&mut mesh);
        Read { contents, mesh }
    });
    locked(&MESHES).insert(known_as, read.clone());
    read
}

/// Lets a file have other contents from now on, for who asks by this path.
pub fn make_up(path: &str, contents: Vec<u8>) {
    let mesh = Nif::read(&contents).unwrap();
    locked(&MADE_UP).insert(plain(path), Read { contents, mesh });
}

static MADE_UP: Mutex<BTreeMap<String, Read>> = Mutex::new(BTreeMap::new());

/// Forgets what was made up.
pub fn forget_made_up() {
    locked(&MADE_UP).clear();
}

/// The bytes of a mesh.
pub fn contents(path: &str) -> Option<Vec<u8>> {
    read(path).map(|read| read.contents)
}

/// Takes out what the game does not load here.
pub fn leave_out(mesh: &mut Nif) {
    let kept: Vec<bool> = mesh.blocks.iter().map(|block| is_loaded(block.kind())).collect();
    for block in &mut mesh.blocks {
        for child in block.node_mut().into_iter().flat_map(|node| &mut node.children) {
            child.0 = child.0.filter(|&child| kept[child]);
        }
        if let Some(placed) = block.placed_mut() {
            if !MOVES.load(Ordering::Relaxed) {
                placed.object.controller = Child(None);
            }
        }
    }
}

impl Files for Owned {
    fn mesh(&self, path: &str) -> Option<Nif> {
        read(path).map(|read| read.mesh)
    }

    fn has_mesh(&self, path: &str) -> bool {
        NAMES.contains(&format!(r"meshes\{}", plain(path)))
    }

    fn has_material(&self, path: &str) -> bool {
        NAMES.contains(&format!(r"materials\{}", plain(path)))
    }
}

/// The parts that an object usually has, or nothing if it has no templates.
pub fn usual_parts(object: FormId, random: &mut Random) -> Option<Assembly> {
    let added = AddedEntries::default();
    let draw = Draw {
        forms: &FORMS,
        added: &added,
        globals: &|global| FORMS.get(global).map(|global| global.data.value),
        settings: DrawSettings::default(),
        special_keyword: None,
        player_level: 30,
        is_limited_to_player: false,
        levels: Levels::OfList,
    };
    let assembler = Assembler { draw: &draw, settings: PartSettings::default() };
    let conditions = Conditions { level: random.below(60), ..Conditions::default() };
    assembler.choose(Buildable::find(&FORMS, object)?, &conditions, Wanted::Fitting, random)
}

/// Puts random parts that fit on an object.
pub fn change_parts(object: FormId, assembly: &mut Assembly, random: &mut Random) {
    static PARTS: LazyLock<HashMap<Tag, Vec<Link<Part>>>> = LazyLock::new(|| {
        let mut parts: HashMap<Tag, Vec<Link<Part>>> = HashMap::new();
        for part in FORMS.parts.iter().filter(|part| part.data.model.model.path.is_some()) {
            parts.entry(part.data.target.unwrap_or(Tag(*b"NONE"))).or_default().push(Link::new(part.id));
        }
        parts
    });
    let Some(object) = Buildable::find(&FORMS, object) else { return };
    let Some(parts) = PARTS.get(&object.tag) else { return };
    for _ in 0..200 {
        let part = parts[random.below(parts.len() as u32) as usize];
        assembly.attach(Attached { part, index: random.below(3) as u8, rank: 1, is_disabled: false }, object, &FORMS);
    }
}

/// Every so manieth of a list, so that a test ends soon. All of them if `F4_ALL_PARTS` is set.
pub fn sample<T>(all: Vec<T>, one_of: usize) -> Vec<T> {
    let step = if env::var_os("F4_ALL_PARTS").is_some() { 1 } else { one_of };
    all.into_iter().step_by(step).collect()
}

/// Whether a block of a mesh is one that the tests look at.
pub fn is_seen(block: &Block) -> bool {
    block.placed().is_some() && is_loaded(block.kind())
}
