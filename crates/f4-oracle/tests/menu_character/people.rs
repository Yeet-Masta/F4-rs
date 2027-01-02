//! People of the owner's races for the menu for looks, in the game and in the port.
//!
//! The game reads races, parts of heads, colors and lists itself, and the files about regions of faces as well.

use std::{
    collections::HashMap,
    ffi::{CStr, c_char, c_void},
    fs,
    sync::{Mutex, OnceLock},
};

use f4_formats::{
    plugin::{self, GroupKind, Item, Record, Tag},
    reader::text,
};
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    color::ColorForm,
    condition::Conditions,
    head::HeadPart,
    list::FormList,
    load_order::{Found, LoadOrder},
    person::{BoneShape, Looks, Person, Tint, TintLook},
    race::Race,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use f4_ui::menus::looks::{Mapping, Region, read_regions};

use super::{
    loaded::{Loaded, loaded},
    world::{Address, call, get, lock, memory, set},
};

/// Races whose people have faces that the player can change.
pub const RACES: [FormId; 2] = [FormId(0x1_3746), FormId(0xe_afb6)];
/// How many people there are to use, once each.
const PEOPLE: usize = 4000;

/// Everything that both sides know before a menu opens.
pub struct Known {
    pub forms: Forms,
    pub loaded: &'static Loaded,
    /// The regions of men and women, and the file that says how the menu shows them.
    regions: HashMap<(FormId, usize), (Vec<Region>, String)>,
    /// People of the game without anything special.
    people: Mutex<Vec<usize>>,
}

/// Files that the game wants, by their paths in small letters.
static FILES: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);

fn file(path: &str) -> Option<Vec<u8>> {
    lock(&FILES).as_ref()?.get(&path.to_lowercase()).cloned()
}

/// What tells colors, parts and tints apart. The names of the owner's are in other files, so they get some of their own.
fn with_names(record: &Record<'_>) -> Vec<u8> {
    const NAMES: [&[u8; 4]; 4] = [b"FULL", b"TTGP", b"MPPN", b"FMRN"];

    let (data, mut all) = (record.data().unwrap(), Vec::new());
    let (mut rest, mut long) = (&data[..], None);
    while let Some((head, behind)) = rest.split_at_checked(6) {
        let length = long.take().unwrap_or(usize::from(u16::from_le_bytes([head[4], head[5]])));
        let (contents, behind) = behind.split_at(length);
        if &head[..4] == b"XXXX" {
            long = Some(u32::from_le_bytes(contents.try_into().unwrap()) as usize);
        }
        if let (Ok(id), true) = (<[u8; 4]>::try_from(contents), NAMES.iter().any(|name| *name == &head[..4])) {
            let name = format!("Name {}\0", u32::from_le_bytes(id));
            all.extend([&head[..4], &(name.len() as u16).to_le_bytes(), name.as_bytes()].concat());
        } else {
            all.extend([head, contents].concat());
        }
        rest = behind;
    }
    all
}

const READ: [Tag; 4] = [Race::TAG, HeadPart::TAG, ColorForm::TAG, FormList::TAG];

/// Reads the records once more with both, this time with names.
///
/// Gives the forms, and which ones were read by the game, with whether each is a race.
fn read_forms(game: &Game, loaded: &Loaded) -> (Forms, Vec<(FormId, bool)>) {
    let mut contents = HashMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let (mut forms, mut last) = (Forms::default(), HashMap::new());
    for plugin in order.plugins() {
        let mut kept = [&b"TES4"[..], &[0; 20]].concat();
        for item in plugin::read(&contents[&plugin.name]).unwrap().1 {
            let Item::Group(group) = item.unwrap() else { continue };
            if !matches!(group.kind, GroupKind::Type(tag) if READ.contains(&tag)) {
                continue;
            }
            for item in group.items {
                let Item::Record(record) = item.unwrap() else { continue };
                let data = with_names(&record);
                let head = [data.len() as u32, record.flags & !0x4_0000, record.id, 0, record.version.into()];
                kept.extend([&record.tag.0[..], head.map(u32::to_le_bytes).as_flattened(), &data].concat());
                last.insert(plugin.form_id(record.id), (record.tag, record.version, data));
            }
        }
        // The names are in the records themselves now.
        let mut plugin = plugin.clone();
        plugin.header.localized = false;
        forms.load(&plugin, &kept, None).unwrap();
    }

    let is_wanted = |id: &FormId, tag: Tag| tag != Race::TAG || RACES.contains(id);
    last.retain(|id, (tag, ..)| is_wanted(id, *tag));
    for (id, (tag, version, data)) in &last {
        game.load_form_again(&loaded.theirs(*id), *tag, *version, data);
    }
    (forms, last.into_iter().map(|(id, (tag, ..))| (id, tag == Race::TAG)).collect())
}

/// Lets the game look for the forms that others link to.
fn link(game: &Game, loaded: &Loaded, read: &[(FormId, bool)]) {
    // The races come last, as they look into the others.
    for is_race in [false, true] {
        for (id, _) in read.iter().filter(|(_, other)| *other == is_race) {
            /// The place of `InitItemImpl` in the tables of virtual functions.
            const FINISH: usize = 22;
            let form = loaded.theirs(*id);
            // SAFETY: the signature is that of the original, and all forms have such a table.
            unsafe {
                let function: usize = GameForm { address: form.get(0) }.get(FINISH * 8);
                game.function::<unsafe extern "win64" fn(usize)>(function)(form.address);
            }
        }
    }
}

/// `ReadJSONFile`, for the files of these tests.
unsafe extern "win64" fn read_json(path: *const c_char, value: *mut c_void) -> bool {
    // SAFETY: the game gives a path that ends with a zero.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
    let Some(mut text) = file(path) else { return false };
    text.push(0);
    let (reader, end) = (memory(0x200), text.len() - 1);
    // The constructor and `parse` of `Json::Reader`
    call!(0x1_4148_9630, (Address) -> Address, reader);
    call!(
        0x1_4149_9e40,
        (Address, *const u8, *const u8, *mut c_void, bool) -> bool,
        reader,
        text.as_ptr(),
        text[end..].as_ptr(),
        value,
        false,
    )
}

/// Finds the files about regions. The game reads them when it links races.
fn read_files(forms: &Forms) -> HashMap<(FormId, usize), (Vec<Region>, String)> {
    let archives = data::archives();
    let entries = archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let files = entries.filter(|(_, entry)| data::path_of(entry).to_lowercase().contains("facialboneregion"));
    let path = |entry| data::path_of(entry).replace('/', "\\").to_lowercase();
    let files = files.map(|(archive, entry)| (path(entry), archive.read(entry).unwrap())).collect::<HashMap<_, _>>();
    assert!(!files.is_empty(), "the archive with meshes is needed");
    *lock(&FILES) = Some(files);

    let mut regions = HashMap::new();
    for (id, sex) in RACES.into_iter().flat_map(|id| [(id, 0), (id, 1)]) {
        let race = forms.races.get(id).unwrap();
        let name = race.name.as_deref().unwrap();
        let path =
            format!(r"meshes\actors\character\characterassets\{name}facialboneregions{}.txt", ["male", "female"][sex]);
        let ours = read_regions(&text(&file(&path).unwrap())).unwrap();
        let mapping = file(&Mapping::file(name, sex)).map(|data| text(&data).into_owned());
        regions.insert((id, sex), (ours, mapping.unwrap_or_default()));
    }
    regions
}

pub fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        /// `TESRace::ReadFacialBoneRegions`, then `TESForm::GetFile`, `AddCompileIndex` and `GetFormByNumericID`.
        const REPLACED: [usize; 4] = [0x1_4060_5ad0, 0x1_4015_3690, 0x1_4015_49f0, 0x1_4015_2c90];

        // `loaded` lets the game read no regions, as it does not have the files, and then find links in its own way,
        // which is not for reading records.
        // SAFETY: functions begin there, which have more bytes than that.
        let starts = |game: &Game| REPLACED.map(|address| unsafe { game.global::<[u8; 12]>(address).read() });
        let originals = starts(&game());
        let loaded = loaded();
        let mut game = game();
        let mut replaced = starts(&game);
        replaced[0] = originals[0];
        let put = |game: &Game, starts: [[u8; 12]; 4]| {
            for (address, start) in REPLACED.into_iter().zip(starts) {
                // SAFETY: as above, and nobody else runs code of the game.
                unsafe { game.global::<[u8; 12]>(address).write(start) };
            }
        };
        put(&game, originals);
        let (forms, read) = read_forms(&game, loaded);
        put(&game, replaced);
        let regions = read_files(&forms);
        // SAFETY: the signature is that of `ReadJSONFile`.
        unsafe { game.with_replaced(0x1_401c_f850, read_json as *const c_void, |game| link(game, loaded, &read)) };
        let people = (0..PEOPLE).map(|_| game.create_form(Person::TAG).unwrap().address).collect();
        Known { forms, loaded, regions, people: Mutex::new(people) }
    })
}

impl Known {
    /// The regions of men and women of a race.
    pub fn regions(&self, race: FormId) -> [&[Region]; 2] {
        [0, 1].map(|sex| &*self.regions[&(race, sex)].0)
    }

    pub fn mapping(&self, race: FormId, sex: usize) -> &str {
        &self.regions[&(race, sex)].1
    }

    /// A person of the game who has nothing but a race and a sex.
    pub fn new_person(&self, race: FormId, sex: usize) -> Address {
        let person = lock(&self.people).pop().expect("there are enough people") as Address;
        self.become_somebody(person, race, sex);
        person
    }

    pub fn become_somebody(&self, person: Address, race: FormId, sex: usize) {
        set(person, 0x1b8, self.loaded.address(race));
        set(person, 0x70, (get::<u32>(person, 0x70) & !1) | sex as u32);
    }

    fn link<T: FormType>(&self, address: usize) -> Option<Link<T>> {
        self.loaded.id(address).map(Link::new)
    }

    /// How a person of the game looks.
    pub fn looks(&self, person: Address) -> Looks {
        let person = GameForm { address: person as usize };
        // SAFETY: the places and types are those of `TESNPC`, as a test in `record_values` has them.
        unsafe {
            let mut looks = Looks::default();
            looks.weight = person.get(0x278);
            looks.height = person.get(0x284);
            let parts = GameForm { address: person.get(0x2d0) };
            looks.head_parts =
                (0..person.get::<u8>(0x2e8).into()).map(|place: usize| self.link(parts.get(place * 8))).collect();
            let head: usize = person.get(0x248);
            if head != 0 {
                let [hair, beard, face] = GameForm { address: head }.get::<[usize; 3]>(0);
                looks.hair_color = self.link(hair);
                looks.beard_color = self.link(beard);
                looks.face = self.link(face);
            }
            looks.body_tint = person.get(0x2ea);
            let shapes = entries(person.get(0x2f8), 8).into_iter().map(|entry| entry.get::<(u32, f32)>(0));
            looks.face_shapes = shapes.collect();
            let bones = entries(person.get(0x2e0), 0x28).into_iter().map(|entry| {
                let [position, rotation, scale] = entry.get::<[[f32; 3]; 3]>(4);
                (entry.get::<u32>(0), BoneShape { position, rotation, scale })
            });
            looks.face_bones = bones.collect();
            looks.face_bones_factor = 1.0;
            let tints: usize = person.get(0x300);
            let tints = if tints == 0 { Vec::new() } else { GameForm { address: tints }.array::<usize>(0) };
            looks.tints = tints.into_iter().map(|tint| tint_of(&GameForm { address: tint })).collect();
            sorted(looks)
        }
    }
}

/// Looks whose lists without an order have one.
pub fn sorted(mut looks: Looks) -> Looks {
    looks.face_shapes.sort_by_key(|(id, _)| *id);
    looks.face_bones.sort_by_key(|(id, _)| *id);
    looks
}

/// # Safety
///
/// There must be a `BGSCharacterTint::Entry`.
unsafe fn tint_of(tint: &GameForm) -> Tint {
    // SAFETY: the caller vouches for it.
    let function: usize = unsafe { GameForm { address: tint.get(0) }.get(0x28) };
    let kind = call!(function, (usize) -> i32, tint.address);
    // SAFETY: as above.
    unsafe {
        let look = match kind {
            0 => TintLook::Mask,
            1 => TintLook::Palette(tint.get(0x18), tint.get(0x1c)),
            2 => TintLook::Textures,
            other => panic!("the kind {other}"),
        };
        Tint { id: tint.get(0x10), strength: tint.get(0x12), look }
    }
}

/// The entries of a hash table of the game, each of which has a link to the next one at a place.
///
/// # Safety
///
/// There must be one at the address, or the address is 0.
pub unsafe fn entries(address: usize, next: usize) -> Vec<GameForm> {
    if address == 0 {
        return Vec::new();
    }
    let map = GameForm { address };
    let size = (next + 8).next_multiple_of(8);
    // SAFETY: the caller vouches for it. Only entries with a link to the next one are used.
    unsafe {
        let first: usize = map.get(0x28);
        let count = if first == 0 { 0 } else { map.get::<u32>(0xc) as usize };
        let all = (0..count).map(|place| GameForm { address: first + place * size });
        all.filter(|entry| entry.get::<usize>(next) != 0).collect()
    }
}

/// Lets the game find these files about what the menu shows, for men and women of a race.
pub fn set_mappings(known: &Known, race: FormId, texts: [&str; 2]) {
    let name = known.forms.races.get(race).unwrap().name.as_deref().unwrap();
    for (sex, text) in texts.into_iter().enumerate() {
        let path = Mapping::file(name, sex).to_lowercase();
        lock(&FILES).as_mut().unwrap().insert(path, text.as_bytes().to_vec());
    }
}

/// Whether only what has no conditions can be chosen.
pub static IS_STRICT: Mutex<bool> = Mutex::new(false);

/// `TESCondition::IsTrue`
pub extern "win64" fn is_met(conditions: Address, _: Address, _: Address) -> bool {
    !*lock(&IS_STRICT) || get::<usize>(conditions, 0) == 0
}

pub fn ours_is_met(conditions: &Conditions) -> bool {
    !*lock(&IS_STRICT) || conditions.0.is_empty()
}

/// The file that the game reads line by line at the moment.
static LINES: Mutex<(Vec<u8>, usize)> = Mutex::new((Vec::new(), 0));

/// The constructor of `BSResourceNiBinaryStream`.
pub unsafe extern "win64" fn open_lines(stream: Address, path: *const c_char) -> Address {
    extern "win64" fn is_there(_: Address) -> bool {
        !lock(&LINES).0.is_empty()
    }
    // SAFETY: the game gives a path that ends with a zero.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
    *lock(&LINES) = (file(path).unwrap_or_default(), 0);
    let table = memory(0x40);
    set(table, 8, is_there as *const c_void);
    set(stream, 0, table);
    stream
}

/// `BSResourceNiBinaryStream::GetLine`
pub unsafe extern "win64" fn read_line(_: Address, line: *mut u8, room: u32, end: i32) -> u32 {
    let (data, position) = &mut *lock(&LINES);
    let rest = &data[*position..];
    let length = rest.iter().position(|byte| i32::from(*byte) == end).unwrap_or(rest.len());
    assert!(length < room as usize);
    // SAFETY: the game gives this much room.
    unsafe {
        line.copy_from_nonoverlapping(rest.as_ptr(), length);
        line.add(length).write(0);
    }
    *position = data.len().min(*position + length + 1);
    length as u32
}

/// The order in which choices are shown, for both.
pub fn order(known: &Known, forms: &[FormId]) -> (FormList, Address) {
    let (list, items) = (memory(0x80), memory(8 * forms.len().max(1)));
    for (place, form) in forms.iter().enumerate() {
        set(items, place * 8, known.loaded.address(*form));
    }
    set(list, 0x20, items);
    set(list, 0x30, forms.len() as u32);
    let forms = forms.iter().map(|id| Some(Link::<Any>::new(*id))).collect();
    (FormList { forms, ..FormList::default() }, list)
}
