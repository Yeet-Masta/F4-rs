//! What weapons, armor and people are with their parts: which parts they get, what these change, and their names.

use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    env,
    ffi::{CStr, c_char, c_void},
    fs,
    mem::offset_of,
    path::PathBuf,
    sync::OnceLock,
    thread,
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    activator::Furniture,
    actor_value::ActorValue,
    added::AddedEntries,
    camera::Zoom,
    cell::Cell as Room,
    combat::{DamageType, EquipSlot},
    dialogue::Topic,
    draw::{Conditions, Draw, DrawSettings, Levels},
    equipment::{AimModel, Ammo, Armor, Shooting, Weapon, WeaponSounds, WeaponStats},
    global::Global,
    image::ImageModifier,
    impact::ImpactSet,
    instance::{
        Additions, Assembler, Assembly, Attached, Block, Buildable, MadeArmor, MadePerson, MadeWeapon, PartSettings,
        Tuned, Wanted,
    },
    keyword::{Keyword, KeywordKind},
    leveled::LeveledItem,
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin, Slot},
    magic::Spell,
    part::{NamingRules, Part},
    person::Person,
    projectile::Projectile,
    quest::Quest,
    race::Race,
    sound::Sound,
    store::Stored,
    world::World,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

mod made_up;
mod single_changes;

use self::made_up::MadeUp;
use crate::{
    draws::{LEVELS, next_of_game, seed_game, with_player},
    field,
};

/// The types of records that the game reads for these tests. Of others, it makes empty forms.
const READ: [Tag; 12] = [
    Keyword::TAG,
    Global::TAG,
    LeveledItem::TAG,
    Race::TAG,
    AimModel::TAG,
    Zoom::TAG,
    NamingRules::TAG,
    Part::TAG,
    Weapon::TAG,
    Armor::TAG,
    Person::TAG,
    Furniture::TAG,
];

/// A record whose links have the numbers that they have in its plugin.
struct Raw {
    tag: Tag,
    id: u32,
    flags: u32,
    version: u16,
    data: Vec<u8>,
}

/// The forms of the owner and some made-up ones, as the port and the game have them.
struct Loaded {
    forms: Forms,
    game_forms: &'static GameForms,
    /// The numbers of the forms at the addresses in the game.
    ids: HashMap<usize, FormId>,
}

/// What the game needs to find its forms.
#[derive(Clone, Default)]
struct GameForms {
    /// The addresses of the forms, by their numbers.
    addresses: HashMap<u32, usize>,
    /// The keywords of each kind, whose places the game keeps instead of pointers.
    labels: BTreeMap<i32, Vec<usize>>,
}

static LOADED: OnceLock<Loaded> = OnceLock::new();

thread_local! {
    /// The plugin of the record that the game reads or links.
    static PLUGIN: Cell<Option<&'static Plugin>> = const { Cell::new(None) };
    /// What the game finds in this thread.
    static GAME_FORMS: Cell<Option<&'static GameForms>> = const { Cell::new(None) };
}

/// The numbers of built-in forms.
const BUILT_IN: u32 = 0x7ff;

/// Puts the start of functions of the game back.
struct Replaced(Vec<(usize, [u8; 12])>);

impl Replaced {
    /// Lets the game find the forms of [`Loaded`] until this is dropped. Other tests in the process have their own.
    fn new(game: &mut Game) -> Self {
        extern "win64" fn form_of_number(number: u32) -> usize {
            GAME_FORMS.get().and_then(|forms| forms.addresses.get(&number).copied()).unwrap_or(0)
        }
        extern "win64" fn to_running_number(number: &mut u32, _file: usize) {
            if let Some(plugin) = PLUGIN.get().filter(|_| *number > BUILT_IN) {
                *number = plugin.form_id(*number).0;
            }
        }
        extern "win64" fn place_of_label(label: usize, kind: i32) -> u16 {
            let labels = GAME_FORMS.get().and_then(|forms| forms.labels.get(&kind));
            let place = labels.and_then(|labels| labels.iter().position(|other| *other == label));
            place.map_or(u16::MAX, |place| place.try_into().unwrap())
        }
        extern "win64" fn label_at(kind: i32, place: u16) -> usize {
            let labels = GAME_FORMS.get().and_then(|forms| forms.labels.get(&kind));
            labels.and_then(|labels| labels.get(usize::from(place)).copied()).unwrap_or(0)
        }

        let functions: [(usize, *const c_void); 4] = [
            // `TESForm::GetFormByNumericID` and `AddCompileIndex`.
            (0x1_4015_2c90, form_of_number as *const c_void),
            (0x1_4015_49f0, to_running_number as *const c_void),
            // `BGSKeyword::GetIndexForTypedKeyword` and `GetTypedKeywordByIndex`.
            (0x1_4056_8ff0, place_of_label as *const c_void),
            (0x1_4056_9070, label_at as *const c_void),
        ];
        // SAFETY: the code of the game can be read, and the signatures are those of the originals.
        Self(
            functions
                .map(|(address, function)| unsafe {
                    let start = game.global::<[u8; 12]>(address).read();
                    game.replace(address, function);
                    (address, start)
                })
                .to_vec(),
        )
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for (address, start) in &self.0 {
            // SAFETY: what was there before. The test still has the game, so that nothing runs in it.
            unsafe { (*address as *mut [u8; 12]).write(*start) };
        }
    }
}

/// Lets new forms have no number until this is dropped. The game would look for a free one in a list that is not there.
struct WithoutNumbers(*mut bool);

impl WithoutNumbers {
    fn new(game: &Game) -> Self {
        const HAS_NO_NUMBER: usize = 0x6fa;
        let has_no_number = game.thread_local(HAS_NO_NUMBER);
        // SAFETY: a byte that is the thread's own.
        unsafe { *has_no_number = true };
        Self(has_no_number)
    }
}

impl Drop for WithoutNumbers {
    fn drop(&mut self) {
        // SAFETY: as above. The test still has the game.
        unsafe { *self.0 = false };
    }
}

/// Does something with the forms in the game, while that has a player.
fn with_forms(action: impl FnOnce(&Loaded, &mut Game, &dyn Fn(u16))) {
    let mut game = game();
    let _replaced = Replaced::new(&mut game);
    let loaded = LOADED.get_or_init(|| Loaded::new(&game));
    GAME_FORMS.set(Some(loaded.game_forms));
    // What the game makes for a single weapon, such as how well one aims with it, is a form too.
    let _without_numbers = WithoutNumbers::new(&game);
    with_player(&mut game, |game, set_level| action(loaded, game, set_level));
}

impl Loaded {
    fn new(game: &Game) -> Self {
        let (plugins, records) = records();
        let plugins: &'static [Plugin] = Box::leak(plugins.into_boxed_slice());
        let mut new = Self { forms: Forms::default(), game_forms: Box::leak(Box::default()), ids: HashMap::new() };
        // The last record of each form counts.
        let mut last: BTreeMap<FormId, (&'static Plugin, &Raw)> = BTreeMap::new();
        for (plugin, records) in plugins.iter().zip(&records) {
            new.forms.load(plugin, &contents(records), None).unwrap();
            last.extend(records.iter().map(|record| (plugin.form_id(record.id), (plugin, record))));
        }
        // The game looks for keywords while it reads others.
        let (keywords, others): (Vec<_>, Vec<_>) =
            last.into_iter().partition(|(_, (_, record))| record.tag == Keyword::TAG);
        new.read(game, &keywords);
        new.read(game, &others);
        keywords.iter().chain(&others).for_each(|&(id, (plugin, record))| new.link(game, id, plugin, record));
        PLUGIN.set(None);
        new
    }

    /// Lets the game read records.
    fn read(&mut self, game: &Game, records: &[(FormId, (&'static Plugin, &Raw))]) {
        /// Where a form has its number and its flags.
        const NUMBER: usize = 0x14;
        const FLAGS: usize = 0x10;
        /// The flag of a form of no plugin, which the game copies with the object that has it.
        const IS_TEMPORARY: u32 = 0x4000;

        GAME_FORMS.set(Some(self.game_forms));
        let mut game_forms = self.game_forms.clone();
        for (id, (plugin, record)) in records {
            PLUGIN.set(Some(plugin));
            let form = if READ.contains(&record.tag) {
                Some(game.load_form_with(record.tag, record.flags, record.version, &record.data))
            } else {
                game.create_form(record.tag)
            };
            let Some(form) = form else { continue };
            // SAFETY: all forms have their number and their flags there.
            unsafe {
                ((form.address + NUMBER) as *mut u32).write(id.0);
                *((form.address + FLAGS) as *mut u32) &= !IS_TEMPORARY;
            }
            game_forms.addresses.insert(id.0, form.address);
            self.ids.insert(form.address, *id);
            if let Some(keyword) = self.forms.keywords.get(*id) {
                game_forms.labels.entry(keyword.data.kind as i32).or_default().push(form.address);
            }
        }
        self.game_forms = Box::leak(Box::new(game_forms));
        GAME_FORMS.set(Some(self.game_forms));
    }

    /// Lets the game look for what a form links to, as it does when it has read all plugins.
    fn link(&self, game: &Game, id: FormId, plugin: &'static Plugin, record: &Raw) {
        /// Where people have their race.
        const RACE: usize = 0x1b8;
        /// Where objects have their templates, and the functions that link those and whole forms.
        const TEMPLATES: usize = 0x30;
        const LINK_TEMPLATES: usize = 0x1_4005_1370;
        const LINK_FORM: usize = 0x1_4015_2bc0;

        let has_links = READ.contains(&record.tag) && record.tag != Race::TAG;
        let Some(&address) = self.game_forms.addresses.get(&id.0).filter(|_| has_links) else { return };
        PLUGIN.set(Some(plugin));
        // SAFETY: the signatures and places are those of the original.
        unsafe {
            if let Some(person) = self.forms.people.get(id) {
                // The rest of people needs more of the game than there is.
                game.function::<unsafe extern "win64" fn(usize, usize)>(LINK_TEMPLATES)(address + TEMPLATES, address);
                let race = self.known(person.data.race);
                let race = if race == FormId(0) { 0 } else { self.address(race) };
                ((address + RACE) as *mut usize).write(race);
            } else {
                let link = game.function::<unsafe extern "win64" fn(usize)>(LINK_FORM);
                game.with_actor_values(|| link(address));
            }
        }
    }

    fn address(&self, id: FormId) -> usize {
        let address = self.game_forms.addresses.get(&id.0);
        *address.unwrap_or_else(|| panic!("the game has no form {id}"))
    }

    /// The number of the form at an address, or 0.
    #[track_caller]
    fn id(&self, address: u64) -> FormId {
        if address == 0 {
            return FormId(0);
        }
        let id = self.ids.get(&(address as usize)).copied();
        id.expect("the address of a form")
    }

    /// The number of a linked form, or 0 if there is none of this type.
    fn known<T: Stored>(&self, link: Option<Link<T>>) -> FormId {
        link.and_then(|link| self.forms.get(link)).map_or(FormId(0), |form| form.id)
    }

    /// The labels without those that do not exist.
    fn known_labels(&self, labels: &[Link<Keyword>]) -> Vec<FormId> {
        labels.iter().filter(|label| self.forms.get(**label).is_some()).map(|label| label.id).collect()
    }
}

/// A plugin with these records, which is not packed.
fn contents(records: &[Raw]) -> Vec<u8> {
    let mut contents = [&b"TES4"[..], &[0; 20]].concat();
    for Raw { tag, id, flags, version, data } in records {
        contents.extend(tag.0);
        let head = [data.len() as u32, *flags, *id, 0, (*version).into()];
        contents.extend(head.iter().flat_map(|number| number.to_le_bytes()));
        contents.extend(data);
    }
    contents
}

/// The plugins of the owner in their order and one that is made up, with the records of each.
fn records() -> (Vec<Plugin>, Vec<Vec<Raw>>) {
    fn read(items: Items<'_>, records: &mut Vec<Raw>) {
        /// The flags of a record that only changes a part of a form, and of a packed one, which ours are not.
        const PARTIAL: u32 = 0x4000;
        const IS_PACKED: u32 = 0x4_0000;

        for item in items {
            match item.unwrap() {
                // No part has anything to do with these.
                Item::Group(group)
                    if matches!(group.kind, GroupKind::Type(Room::TAG | World::TAG | Quest::TAG | Topic::TAG)) => {}
                Item::Group(group) => read(group.items, records),
                Item::Record(record) if record.flags & PARTIAL != 0 || !Forms::has_type(record.tag) => {}
                Item::Record(record) => {
                    // Scripts need a machine, and the texts are in files that this test does without.
                    let data = record.data().unwrap();
                    let parts = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
                    // Of races, only the labels matter, and the way through furniture does not.
                    let parts = parts.filter(|part| match &part.tag.0 {
                        b"KSIZ" | b"KWDA" => true,
                        b"NVNM" => false,
                        _ => record.tag != Race::TAG,
                    });
                    let data = parts.flat_map(|part| match (&record.tag.0, &part.tag.0) {
                        (_, b"FULL") | (b"INNR", b"WNAM") => field(part.tag, made_up_text(part.data)),
                        _ => field(part.tag, part.data),
                    });
                    let (tag, id, flags) = (record.tag, record.id, record.flags & !IS_PACKED);
                    records.push(Raw { tag, id, flags, version: record.version, data: data.collect() });
                }
            }
        }
    }

    // Plugins of mods could have small numbers, for which the made-up one has no room.
    let is_official = |path: &PathBuf| {
        let name = path.file_name().unwrap().to_str().unwrap();
        name.eq_ignore_ascii_case(MAIN) || ADD_ONS.iter().any(|add_on| name.eq_ignore_ascii_case(add_on))
    };
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().filter(is_official).map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    // The texts are in the records now, where these say that they are not.
    let without_header = |plugin: &Plugin| Plugin { header: Header::default(), ..plugin.clone() };
    let mut plugins: Vec<_> = order.plugins().iter().map(without_header).collect();
    let mut all: Vec<_> = plugins
        .iter()
        .map(|plugin| {
            let mut records = Vec::new();
            read(plugin::read(&contents[&plugin.name]).unwrap().1, &mut records);
            records
        })
        .collect();
    // The made-up plugin knows all others by the numbers that they have in the game.
    let count = plugins.iter().filter(|plugin| matches!(plugin.slot, Slot::Normal(_))).count() as u8;
    assert_eq!(usize::from(count), plugins.len());
    let mut forms = Forms::default();
    let mut last = BTreeMap::new();
    for (plugin, records) in plugins.iter().zip(&all) {
        forms.load(plugin, &self::contents(records), None).unwrap();
        last.extend(records.iter().map(|record| (plugin.form_id(record.id).0, record)));
    }
    let originals: Vec<_> = last.into_iter().collect();
    let made_up = MadeUp::records(&forms, &originals, u32::from(count) << 24 | 0x800);
    plugins.push(Plugin {
        name: "Made up".to_owned(),
        header: Header::default(),
        slot: Slot::Normal(count),
        masters: (0..count).map(Slot::Normal).collect(),
    });
    all.push(made_up);
    (plugins, all)
}

/// A text for the number of one.
fn made_up_text(number: &[u8]) -> &'static [u8] {
    const TEXTS: [&[u8]; 12] = [
        b"Long\0",
        b"Short\0",
        b"*\0",
        b"-\0",
        b" - \0",
        b"\0",
        b"Gr\xf6\xdfer\0",
        b"- Sharp\0",
        b"Calmed \0",
        b"*Old\0",
        b"Two Words\0",
        b"Heavy\0",
    ];
    TEXTS[usize::from(number[0]) % TEXTS.len()]
}

/// An `INSTANCE_FILTER` of the game.
#[repr(C)]
struct Filter {
    level: u32,
    /// What nobody sets from outside.
    tiers: [u8; 2],
    is_special: u8,
    heap: usize,
    keywords: *const (usize, u32),
    capacity: u64,
    count: u32,
}

const _: () = {
    assert!(offset_of!(Filter, is_special) == 6);
    assert!(offset_of!(Filter, keywords) == 0x10);
    assert!(offset_of!(Filter, count) == 0x20);
};

/// Lets the game have the same conditions.
fn with_filter<R>(conditions: &Conditions, loaded: &Loaded, action: impl FnOnce(usize) -> R) -> R {
    let keywords: Vec<_> =
        conditions.keywords.iter().map(|(keyword, chance)| (loaded.address(keyword.id), *chance)).collect();
    let filter = Filter {
        level: conditions.level,
        tiers: [0; 2],
        is_special: conditions.is_special.into(),
        heap: 0,
        keywords: keywords.as_ptr(),
        capacity: keywords.len() as u64,
        count: keywords.len() as u32,
    };
    action((&raw const filter).expose_provenance())
}

/// Conditions of all kinds.
fn some_conditions(loaded: &Loaded, random: &mut Random) -> Conditions {
    let keywords: Vec<_> =
        loaded.forms.keywords.iter().filter(|it| it.data.kind == KeywordKind::InstantiationFilter).collect();
    let mut conditions = Conditions {
        level: if random.below(5) == 0 { 0 } else { LEVELS[random.below(LEVELS.len() as u32) as usize].into() },
        is_special: random.below(3) == 0,
        keywords: Vec::new(),
    };
    for _ in 0..random.below(5) {
        let keyword = Link::new(keywords[random.below(keywords.len() as u32) as usize].id);
        if conditions.keywords.iter().all(|(other, _)| *other != keyword) {
            conditions.keywords.push((keyword, [0, 20, 50, 99, 100, 100, 250][random.below(7) as usize]));
        }
    }
    conditions
}

/// A `BGSObjectInstanceExtra` of the game, which says which parts an object has.
struct Extra<'a> {
    game: &'a Game,
    /// Never moves.
    memory: Box<[usize; 5]>,
}

impl<'a> Extra<'a> {
    const PARTS: usize = 0x18 / 8;
    const TEMPLATE: usize = 0x20;

    /// One for an object, whose parts the game chooses if there is a template.
    fn new(game: &'a Game, template: usize, object: usize, filter: usize) -> Self {
        const CREATE: usize = 0x1_4003_b5c0;
        let mut memory = Box::new([0; 5]);
        // SAFETY: the signature is that of the constructor, and the class has this size.
        unsafe {
            let create = game.function::<unsafe extern "win64" fn(*mut usize, usize, usize, usize) -> usize>(CREATE);
            create(memory.as_mut_ptr(), template, object, filter);
        }
        Self { game, memory }
    }

    fn address(&self) -> usize {
        self.memory.as_ptr().expose_provenance()
    }

    /// The same as the port has it.
    fn assembly(&self, loaded: &Loaded) -> Assembly {
        // SAFETY: the places are those of the class, and the game has made it.
        unsafe { assembly_at(&GameForm { address: self.address() }, loaded) }
    }

    /// Lets a part change nothing, or something again.
    fn set_disabled(&self, place: usize, is_disabled: bool) {
        let buffer = GameForm { address: self.memory[Self::PARTS] };
        // SAFETY: the caller knows that the part is there.
        unsafe { ((buffer.get::<usize>(0) + place * 8 + 6) as *mut bool).write(is_disabled) };
    }
}

impl Drop for Extra<'_> {
    fn drop(&mut self) {
        const DESTROY: usize = 0x1_4003_b8c0;
        // SAFETY: the signature is that of the destructor, which leaves the memory of the object itself.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize)>(DESTROY)(self.address()) };
    }
}

/// The parts in a `BGSObjectInstanceExtra`.
///
/// # Safety
///
/// There must be one.
unsafe fn assembly_at(extra: &GameForm, loaded: &Loaded) -> Assembly {
    // SAFETY: the caller vouches for it. Each part has a number, its index, its rank, and whether it is disabled.
    unsafe {
        let template: u16 = extra.get(Extra::TEMPLATE);
        let buffer = GameForm { address: extra.get(Extra::PARTS * 8) };
        let mut parts = Vec::new();
        if buffer.address != 0 {
            let items = GameForm { address: buffer.get(0) };
            let count = buffer.get::<u32>(8) as usize / 8;
            parts.extend((0..count).map(|place| {
                let [index, rank, is_disabled]: [u8; 3] = items.get(place * 8 + 4);
                let part = Link::new(FormId(items.get(place * 8)));
                assert!(loaded.forms.get(part).is_some());
                Attached { part, index, rank, is_disabled: is_disabled != 0 }
            }));
        }
        Assembly { template: Some(template).filter(|template| *template != u16::MAX), parts }
    }
}

/// The `TBO_InstanceData` that the game makes of an object and its parts.
struct Instance<'a> {
    game: &'a Game,
    /// It is counted, so that the game frees it when this is the last one.
    address: usize,
}

impl<'a> Instance<'a> {
    fn new(game: &'a Game, object: usize, extra: &Extra<'_>) -> Self {
        /// `TESBoundObject::ApplyMods`.
        const APPLY: usize = 0x1_4032_4450;
        let mut address = 0;
        // SAFETY: the signature is that of the original, which makes the object if there is none.
        unsafe {
            let apply = game.function::<unsafe extern "win64" fn(usize, &mut usize, usize)>(APPLY);
            apply(object, &mut address, extra.address());
        }
        Self { game, address }
    }

    fn form(&self) -> GameForm {
        GameForm { address: self.address }
    }
}

impl Drop for Instance<'_> {
    fn drop(&mut self) {
        if self.address == 0 {
            return;
        }
        // SAFETY: the destructor is the first virtual function, and nothing else has the object.
        unsafe {
            let destroy = GameForm { address: self.form().get(0) }.get::<usize>(0);
            self.game.function::<unsafe extern "win64" fn(usize, u32)>(destroy)(self.address, 1);
        }
    }
}

/// The links in a list that the game has at an address, if there is one.
///
/// # Safety
///
/// There must be a `BSTArray` of forms or nothing.
unsafe fn links_at(address: usize, loaded: &Loaded) -> Vec<FormId> {
    if address == 0 {
        return Vec::new();
    }
    // SAFETY: the caller vouches for it.
    unsafe { GameForm { address }.array::<u64>(0) }.into_iter().map(|form| loaded.id(form)).collect()
}

/// Where an instance has what all types have.
struct Places {
    keywords: usize,
    enchantments: usize,
    material_swaps: usize,
    color: usize,
}

fn same_additions(ours: &Additions<'_>, usual: &[FormId], theirs: &GameForm, places: &Places, loaded: &Loaded) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let keywords = theirs.get::<usize>(places.keywords);
        let keywords = if keywords == 0 {
            usual.to_vec()
        } else {
            let form = GameForm { address: keywords };
            let links = GameForm { address: form.get(0x10) };
            (0..form.get::<u32>(0x18) as usize).map(|place| loaded.id(links.get(place * 8))).collect()
        };
        assert_eq!(loaded.known_labels(ours.keywords.as_slice()), keywords);
        let enchantments: Vec<_> = ours.enchantments.iter().map(|link| link.id).collect();
        assert_eq!(enchantments, links_at(theirs.get(places.enchantments), loaded));
        let swaps: Vec<_> = ours.material_swaps.iter().map(|link| link.id).collect();
        assert_eq!(swaps, links_at(theirs.get(places.material_swaps), loaded));
        assert_eq!(ours.color.unwrap_or(f32::MAX).to_bits(), theirs.get::<u32>(places.color));
    }
}

fn same_block(ours: &Block, address: usize, object: &GameForm, offset: usize, loaded: &Loaded) {
    // The instance has one of its own, or that of the form counts.
    let (form, offset) = if address == 0 { (object.address, offset) } else { (address, 8) };
    // SAFETY: the places and types are those of `BGSBlockBashData`.
    let [impacts, material]: [u64; 2] = unsafe { GameForm { address: form }.get(offset) };
    let of_game = |address: u64| if address == 0 { FormId(0) } else { loaded.id(address) };
    assert_eq!([loaded.known(ours.impacts()), loaded.known(ours.material())], [of_game(impacts), of_game(material)]);
}

/// Compares a list of forms with a whole number for each.
///
/// # Safety
///
/// There must be a list of the original, or nothing.
unsafe fn same_amounts<T: Stored>(ours: &[(Link<T>, u32)], address: usize, loaded: &Loaded) {
    // SAFETY: the caller vouches for it. Each item has a form and then the number.
    let theirs = if address == 0 { Vec::new() } else { unsafe { GameForm { address }.array::<(u64, u32)>(0) } };
    let theirs: Vec<_> = theirs.into_iter().map(|(form, amount)| (loaded.id(form), amount)).collect();
    let ours: Vec<_> = ours
        .iter()
        .filter(|(link, _)| loaded.forms.get(*link).is_some())
        .map(|(link, amount)| (link.id, *amount))
        .collect();
    assert_eq!(ours, theirs);
}

fn same_aim(ours: Option<&Tuned<'_, AimModel>>, address: usize, loaded: &Loaded) {
    let theirs = GameForm { address };
    let ours = match ours {
        None => return assert_eq!(address, 0),
        Some(Tuned::Form(form)) => return assert_eq!(form.id, loaded.id(address as u64)),
        Some(Tuned::Own(own)) => own,
    };
    assert!(!loaded.ids.contains_key(&address), "it is that of a form");
    let angles = [ours.least_angle, ours.greatest_angle, ours.angle_per_shot, ours.recovery].map(f32::to_bits);
    let springs = [ours.sneaking, ours.recoil_spring, ours.recoil_spring_aiming].map(f32::to_bits);
    let recoil = [ours.greatest_recoil, ours.least_recoil, ours.recoil_from_hip].map(f32::to_bits);
    let arcs = [ours.recoil_arc, ours.recoil_arc_turn, ours.aiming, ours.stability].map(f32::to_bits);
    let all = [&angles[..], &[ours.recovery_delay], &springs, &recoil, &[ours.runaway_shots], &arcs].concat();
    // SAFETY: the numbers are in this order in the class.
    assert_eq!(all, unsafe { theirs.get::<[u32; 16]>(0x20) });
}

fn same_zoom(ours: Option<&Tuned<'_, Zoom>>, address: usize, loaded: &Loaded) {
    let theirs = GameForm { address };
    let ours = match ours {
        None => return assert_eq!(address, 0),
        Some(Tuned::Form(form)) => return assert_eq!(form.id, loaded.id(address as u64)),
        Some(Tuned::Own(own)) => own,
    };
    assert!(!loaded.ids.contains_key(&address), "it is that of a form");
    // SAFETY: the places and types are those of the class.
    unsafe {
        assert_eq!((ours.factor.to_bits(), ours.overlay), (theirs.get(0x20), theirs.get(0x24)));
        assert_eq!(ours.offset.map(f32::to_bits), theirs.get::<[u32; 3]>(0x2c));
        assert_eq!(loaded.known::<ImageModifier>(ours.image), loaded.id(theirs.get(0x38)));
    }
}

fn same_weapon(ours: &MadeWeapon<'_>, theirs: &GameForm, object: &GameForm, loaded: &Loaded) {
    const PLACES: Places = Places { keywords: 0x80, enchantments: 0xa0, material_swaps: 0xa8, color: 0x100 };

    let known = |link: Option<Link<Sound>>| loaded.known(link);
    same_additions(
        &ours.additions,
        &loaded.known_labels(&ours.form.data.equipment.keywords.0),
        theirs,
        &PLACES,
        loaded,
    );
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let WeaponSounds { attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip } =
            ours.noises;
        let sounds = [attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip];
        assert_eq!(sounds.map(known), theirs.get::<[u64; 8]>(0x10).map(|sound| loaded.id(sound)));
        same_block(&ours.block, theirs.get(0x50), object, 0x140, loaded);
        let others = ours.ammo_for_others.filter(|list| loaded.forms.type_of(list.id) == Some(LeveledItem::TAG));
        let links = [
            loaded.known::<ImpactSet>(ours.impacts),
            others.map_or(FormId(0), |list| list.id),
            loaded.known::<Ammo>(ours.stats.ammo),
            loaded.known::<EquipSlot>(ours.slot),
            loaded.known::<Spell>(ours.critical_effect),
        ];
        assert_eq!(links, theirs.get::<[u64; 5]>(0x58).map(|form| loaded.id(form)));
        same_aim(ours.aim.as_ref(), theirs.get(0x88), loaded);
        same_zoom(ours.zoom.as_ref(), theirs.get(0x90), loaded);
        same_amounts::<DamageType>(&ours.damage_types, theirs.get(0xb0), loaded);
        same_amounts::<ActorValue>(&ours.actor_values, theirs.get(0xb8), loaded);
        let WeaponStats { speed, reload_speed, reach, range, attack_delay, wear_factor, .. } = ours.stats;
        let WeaponStats { out_of_range_factor, hit_behavior, flags, capacity, kind, .. } = ours.stats;
        let WeaponStats { secondary_damage, weight, price, damage, loudness, accuracy_bonus, .. } = ours.stats;
        let WeaponStats { attack_seconds, rank, action_points, full_power_seconds, least_power, .. } = ours.stats;
        let numbers = [
            [attack_seconds, reload_speed, speed, reach, range[0], range[1], attack_delay, wear_factor],
            [
                out_of_range_factor,
                secondary_damage,
                ours.critical_charge_bonus,
                weight,
                ours.loudness_factor,
                action_points,
                full_power_seconds,
                least_power,
            ],
        ];
        assert_eq!(numbers.map(|row| row.map(f32::to_bits)), theirs.get::<[[u32; 8]; 2]>(0xc0));
        assert_eq!(ours.critical_factor.to_bits(), theirs.get::<u32>(0x104));
        assert_eq!([ours.stats.stagger, price, flags, loudness, hit_behavior], theirs.get::<[u32; 5]>(0x108));
        assert_eq!([capacity, damage, rank], theirs.get::<[u16; 3]>(0x130));
        assert_eq!((accuracy_bonus, kind.map_or(-1, |kind| kind as i8)), (theirs.get(0x136), theirs.get(0x137)));

        let address = theirs.get::<usize>(0x98);
        assert_eq!(ours.shooting.is_some(), address != 0);
        let Some(shooting) = ours.shooting else { return };
        let theirs = GameForm { address };
        let Shooting { shot_seconds, rumble, rumble_seconds, reload_seconds, bolt_seconds, aim_seconds, .. } = shooting;
        assert_eq!(loaded.known::<Projectile>(shooting.projectile), loaded.id(theirs.get(0)));
        let numbers = [shot_seconds, rumble[0], rumble[1], rumble_seconds, reload_seconds, bolt_seconds, aim_seconds];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 7]>(8));
        assert_eq!([shooting.rumble_period, shooting.rumble_pattern], theirs.get::<[u32; 2]>(0x24));
        assert_eq!(shooting.projectiles, theirs.get::<u8>(0x2c));
    }
}

fn same_armor(ours: &MadeArmor<'_>, theirs: &GameForm, object: &GameForm, loaded: &Loaded) {
    const PLACES: Places = Places { keywords: 0x28, enchantments: 0x10, material_swaps: 0x18, color: 0x44 };

    same_additions(
        &ours.additions,
        &loaded.known_labels(&ours.form.data.equipment.keywords.0),
        theirs,
        &PLACES,
        loaded,
    );
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        same_block(&ours.block, theirs.get(0x20), object, 0x1f8, loaded);
        same_amounts::<DamageType>(&ours.damage_types, theirs.get(0x30), loaded);
        same_amounts::<ActorValue>(&ours.actor_values, theirs.get(0x38), loaded);
        assert_eq!(ours.weight.to_bits(), theirs.get::<u32>(0x40));
        assert_eq!([ours.price, ours.health, ours.form.data.stagger], theirs.get::<[u32; 3]>(0x48));
        assert_eq!([ours.rating, ours.index], theirs.get::<[u16; 2]>(0x54));
    }
}

fn same_person(ours: &MadePerson<'_>, theirs: &GameForm, loaded: &Loaded) {
    const PLACES: Places = Places { keywords: 0x28, enchantments: 0x18, material_swaps: 0x20, color: 0x30 };

    // If the instance has none, the game asks the person and then the race.
    let mut usual = loaded.known_labels(&ours.form.data.keywords.0);
    let race = ours.form.data.race.and_then(|race| loaded.forms.get(race));
    for label in race.map(|race| loaded.known_labels(&race.data.keywords.0)).unwrap_or_default() {
        if !usual.contains(&label) {
            usual.push(label);
        }
    }
    same_additions(&ours.additions, &usual, theirs, &PLACES, loaded);
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!(ours.experience, theirs.get::<i16>(0x34));
        assert_eq!(ours.contents, links_at(theirs.get(0x10), loaded));
    }
}

/// The objects that can have parts, with the address of each.
fn objects(loaded: &Loaded) -> Vec<(FormId, Buildable<'_>, usize)> {
    let forms = &loaded.forms;
    let ids = forms.weapons.iter().map(|form| form.id).chain(forms.armor.iter().map(|form| form.id));
    let ids = ids.chain(forms.people.iter().map(|form| form.id)).chain(forms.furniture.iter().map(|form| form.id));
    ids.map(|id| (id, Buildable::find(forms, id).unwrap(), loaded.address(id))).collect()
}

/// Says what was compared if a test fails.
struct Told<F: Fn() -> String>(F);

impl<F: Fn() -> String> Drop for Told<F> {
    fn drop(&mut self) {
        if thread::panicking() {
            println!("This was for {}", (self.0)());
        }
    }
}

/// How often each object is tried: as often as this, or five times that if `F4_ALL_INSTANCES` is set.
fn rounds(usual: u32) -> u32 {
    if env::var_os("F4_ALL_INSTANCES").is_some() { usual * 5 } else { usual }
}

/// What a test needs to compare one object.
struct Comparison<'a> {
    loaded: &'a Loaded,
    game: &'a Game,
    draw: Draw<'a>,
    settings: PartSettings,
}

impl Comparison<'_> {
    /// Compares what the parts of an object change, and its name.
    fn same_object(&self, id: FormId, assembly: &Assembly, extra: &Extra<'_>, random: &mut Random) {
        let Self { loaded, game, draw, .. } = self;
        let object = GameForm { address: loaded.address(id) };
        let instance = Instance::new(game, object.address, extra);
        let theirs = instance.form();
        let forms = &loaded.forms;
        match forms.type_of(id).unwrap() {
            Weapon::TAG => {
                let ours = MadeWeapon::new(forms.weapons.get(id).unwrap(), assembly, forms);
                same_weapon(&ours, &theirs, &object, loaded);
                assert_eq!(ours.name(assembly, forms), self.name(&object, extra, &instance), "{id}");
            }
            Armor::TAG => {
                let ours = MadeArmor::new(forms.armor.get(id).unwrap(), assembly, forms);
                same_armor(&ours, &theirs, &object, loaded);
                assert_eq!(ours.name(assembly, forms), self.name(&object, extra, &instance), "{id}");
            }
            Person::TAG => {
                let ours = MadePerson::new(forms.people.get(id).unwrap(), assembly, draw, random);
                same_person(&ours, &theirs, loaded);
            }
            _ => {}
        }
    }

    /// The name that the game gives an object.
    fn name(&self, object: &GameForm, extra: &Extra<'_>, instance: &Instance<'_>) -> String {
        /// `BGSObjectInstanceExtra::GenerateName`, and where weapons and armor have the name of the form.
        const GENERATE: usize = 0x1_4003_cdc0;
        const TITLE: usize = 0x70;
        type Generate = unsafe extern "win64" fn(usize, usize, usize, *mut BSString) -> bool;

        let mut name = BSString { text: std::ptr::null(), _sizes: [0; 4] };
        // SAFETY: the signature is that of the original. What it allocates is not freed, which are some bytes.
        unsafe {
            let generate = self.game.function::<Generate>(GENERATE);
            if !generate(extra.address(), object.address, instance.address, &raw mut name) {
                return self.game.text(object.address + TITLE);
            }
            if name.text.is_null() {
                return String::new();
            }
            f4_formats::reader::text(CStr::from_ptr(name.text).to_bytes()).into_owned()
        }
    }
}

/// Text of the game that can change.
#[repr(C)]
struct BSString {
    text: *const c_char,
    /// The length, and how much there is room for.
    _sizes: [u16; 4],
}

const _: () = assert!(size_of::<BSString>() == 0x10);

#[test]
#[ignore = "needs the game's executable and files"]
fn objects_get_the_same_parts() {
    /// The default object `EpicLootEpicKeyword`.
    const SPECIAL_KEYWORD: usize = 0x1_458d_41d0;
    /// `BGSMod::Template::Items::CreateInstanceDataForObjectAndExtra`, and the constructor of `ExtraDataList`.
    const CREATE: usize = 0x1_4005_17b0;
    const CREATE_LIST: usize = 0x1_4008_0750;
    const GET_BY_TYPE: usize = 0x1_4004_36a0;
    const PARTS: u8 = 0x35;
    /// Where objects have the addresses of their templates.
    const TEMPLATES: usize = 0x38;

    type Create = unsafe extern "win64" fn(usize, usize, usize, bool) -> bool;

    with_forms(|loaded, game, set_level| {
        let forms = &loaded.forms;
        let special = forms.keywords.iter().find(|it| it.data.kind == KeywordKind::InstantiationFilter).unwrap().id;
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<usize>(SPECIAL_KEYWORD) = loaded.address(special) };
        let objects = objects(loaded);
        let mut seed = 0;
        let mut counts = [0; 4];
        // Each has other settings.
        for group in 0..rounds(8) {
            let draw_settings: DrawSettings = game.settings(group);
            let settings: PartSettings = game.settings(group);
            for &(id, object, address) in objects.iter().filter(|(_, object, _)| !object.templates.is_empty()) {
                // SAFETY: the array of templates is there.
                let templates = unsafe { GameForm { address }.array::<usize>(TEMPLATES) };
                assert_eq!(templates.len(), object.templates.len());
                // At last, the template is chosen as well.
                for place in 0..=templates.len() {
                    seed += 1;
                    let mut random = Random::new(seed ^ 0x5555);
                    let conditions = some_conditions(loaded, &mut random);
                    let player_level = (seed % 70) as u16;
                    set_level(player_level);
                    let draw = Draw {
                        forms,
                        added: &AddedEntries::default(),
                        globals: &first_value_of(loaded),
                        settings: draw_settings,
                        special_keyword: (seed % 4 != 0).then(|| Link::new(special)),
                        player_level,
                        is_limited_to_player: false,
                        levels: Levels::AllBelow,
                    };
                    // SAFETY: as above.
                    unsafe {
                        *game.global::<usize>(SPECIAL_KEYWORD) =
                            draw.special_keyword.map_or(0, |keyword| loaded.address(keyword.id));
                    }
                    let comparison = Comparison { loaded, game, draw, settings };
                    let assembler = Assembler { draw: &comparison.draw, settings: comparison.settings };
                    let mut random = Random::new(seed);
                    seed_game(game, seed);
                    let told = Told(|| format!("{id} template {place} seed {seed} group {group} {conditions:?}"));
                    if let Some(&template) = templates.get(place) {
                        let extra =
                            with_filter(&conditions, loaded, |filter| Extra::new(game, template, address, filter));
                        let ours = assembler.assemble(object, place as u16, conditions.clone(), &mut random);
                        assert_eq!(ours, extra.assembly(loaded));
                        comparison.same_object(id, &ours, &extra, &mut random);
                        counts[0] += ours.parts.len();
                        counts[1] += 1;
                    } else {
                        // Nothing is the same as conditions that say nothing.
                        let none = Conditions::default();
                        let given = (seed % 5 != 0).then_some(&conditions);
                        let wanted = if seed % 7 == 0 { Wanted::Default } else { Wanted::Fitting };
                        // Never freed, as the game keeps what it adds there.
                        let list = Box::leak(Box::new([0_usize; 16])).as_mut_ptr().expose_provenance();
                        // SAFETY: the signatures are those of the original.
                        let theirs = unsafe {
                            game.function::<unsafe extern "win64" fn(usize) -> usize>(CREATE_LIST)(list);
                            let create = game.function::<Create>(CREATE);
                            let is_made = with_filter(&conditions, loaded, |filter| {
                                let filter = if given.is_some() { filter } else { 0 };
                                create(address, list, filter, wanted == Wanted::Default)
                            });
                            assert!(is_made);
                            let get = game.function::<unsafe extern "win64" fn(usize, u8) -> usize>(GET_BY_TYPE);
                            assembly_at(&GameForm { address: get(list, PARTS) }, loaded)
                        };
                        let ours = assembler.choose(object, given.unwrap_or(&none), wanted, &mut random);
                        assert_eq!(ours.as_ref(), Some(&theirs));
                        counts[2] += 1;
                        if let Some(person) = forms.people.get(id) {
                            // The game has applied the changes too, for which it can throw dice.
                            MadePerson::new(person, &theirs, &comparison.draw, &mut random);
                        }
                    }
                    assert_eq!(random.number(), next_of_game(game));
                    drop(told);
                }
            }
        }
        game.settings::<DrawSettings>(0);
        game.settings::<PartSettings>(0);
        // SAFETY: as above.
        unsafe { *game.global::<usize>(SPECIAL_KEYWORD) = 0 };
        counts[3] = objects.len();
        println!("{} objects: {} assemblies with {} parts, {} choices", counts[3], counts[1], counts[0], counts[2]);
        assert!(counts.iter().all(|count| *count > 0));
    });
}

/// The value of a global when a game starts.
fn first_value_of(loaded: &Loaded) -> impl Fn(Link<Global>) -> Option<f32> + '_ {
    |global| loaded.forms.get(global).map(|global| global.data.value)
}

/// A part of the game on or off an object, as at a workbench.
struct Workbench<'a> {
    loaded: &'a Loaded,
    game: &'a Game,
    /// The places of the object itself.
    points: usize,
}

impl Workbench<'_> {
    fn attach(&self, extra: &Extra<'_>, new: Attached) {
        /// `BGSObjectInstanceExtra::AddMod`.
        const ATTACH: usize = 0x1_4003_bf70;
        let part = self.loaded.address(new.part.id);
        // SAFETY: the signature is that of the original.
        unsafe {
            let attach = self.game.function::<unsafe extern "win64" fn(usize, usize, u8, u8, bool)>(ATTACH);
            attach(extra.address(), part, new.index, new.rank, true);
        }
    }

    fn detach(&self, extra: &Extra<'_>, old: Attached) {
        /// `BGSObjectInstanceExtra::RemoveMod`.
        const DETACH: usize = 0x1_4003_c3f0;
        let part = self.loaded.address(old.part.id);
        // SAFETY: as above.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, usize, u8) -> u32>(DETACH)(
                extra.address(),
                part,
                old.index,
            );
        }
    }

    fn remove_loose(&self, extra: &Extra<'_>) -> usize {
        /// `BGSObjectInstanceExtra::RemoveInvalidMods`.
        const REMOVE: usize = 0x1_4003_c640;
        // SAFETY: as above.
        let count = unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(REMOVE)(extra.address(), self.points)
        };
        count as usize
    }

    /// Whether the game says that the object can have a part.
    fn can_have(&self, part: FormId, object: usize, extra: &Extra<'_>) -> bool {
        /// `BGSMod::Attachment::Mod::CanBeUsedOnForm`, and what makes a list with what an object has.
        const CAN_HAVE: usize = 0x1_402f_1b70;
        const CREATE_LIST: usize = 0x1_4008_0750;
        const ADD: usize = 0x1_4008_0410;
        /// Where such a list has its items.
        const ITEMS: usize = 8;
        const CREATE_INSTANCE: usize = 0x1_4008_a260;
        // Never freed, as the game keeps what it adds there. What is said about the parts stays where it is.
        let list = Box::leak(Box::new([0_usize; 16])).as_mut_ptr().expose_provenance();
        // SAFETY: the signatures are those of the original. Nothing uses the list after this.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize) -> usize>(CREATE_LIST)(list);
            self.game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(ADD)(list + ITEMS, extra.address());
            self.game.function::<unsafe extern "win64" fn(usize, usize, bool) -> usize>(CREATE_INSTANCE)(
                list, object, false,
            );
            let can_have = self.game.function::<unsafe extern "win64" fn(usize, usize, usize) -> bool>(CAN_HAVE);
            can_have(self.loaded.address(part), object, list)
        }
    }
}

/// The labels that an object has with its parts, as the port says.
fn labels_of(id: FormId, assembly: &Assembly, draw: &Draw<'_>, random: &mut Random) -> Vec<Link<Keyword>> {
    let forms = draw.forms;
    let additions = match forms.type_of(id).unwrap() {
        Weapon::TAG => MadeWeapon::new(forms.weapons.get(id).unwrap(), assembly, forms).additions,
        Armor::TAG => MadeArmor::new(forms.armor.get(id).unwrap(), assembly, forms).additions,
        Person::TAG => MadePerson::new(forms.people.get(id).unwrap(), assembly, draw, random).additions,
        _ => return forms.furniture.get(id).unwrap().data.activator.keywords.0.clone(),
    };
    additions.keywords.as_slice().to_vec()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn parts_fit_and_change_the_same() {
    /// The function that finds a part of a form by its name, and that of the places for parts.
    const COMPONENT: usize = 0x1_4015_4b60;
    const ATTACH_POINTS: u32 = u32::from_be_bytes(*b"APPA");
    const STEPS: u32 = 7;

    with_forms(|loaded, game, set_level| {
        let forms = &loaded.forms;
        let all_parts: Vec<_> = forms.parts.iter().collect();
        let mut by_point: HashMap<Link<Keyword>, Vec<FormId>> = HashMap::new();
        for part in &all_parts {
            by_point.entry(part.data.attach_point.unwrap_or(Link::new(FormId(0)))).or_default().push(part.id);
        }
        let objects = objects(loaded);
        let mut counts = [0; 4];
        let mut seed = 0;
        let with_places: Vec<_> = objects.iter().filter(|(_, object, _)| !object.attach_points.is_empty()).collect();
        for &&(id, object, address) in with_places.iter().cycle().take(with_places.len() * rounds(3) as usize) {
            seed += 1;
            let mut random = Random::new(seed);
            let player_level = (seed % 70) as u16;
            set_level(player_level);
            let draw = Draw {
                forms,
                added: &AddedEntries::default(),
                globals: &first_value_of(loaded),
                settings: DrawSettings::default(),
                special_keyword: None,
                player_level,
                is_limited_to_player: false,
                levels: Levels::AllBelow,
            };
            let comparison = Comparison { loaded, game, draw, settings: PartSettings::default() };
            // SAFETY: the signature is that of the original, which gives nothing for forms without places.
            let points = unsafe {
                game.function::<unsafe extern "win64" fn(usize, u32) -> usize>(COMPONENT)(address, ATTACH_POINTS)
            };
            let bench = Workbench { loaded, game, points };
            let mut ours = Assembly::default();
            let extra = Extra::new(game, 0, address, 0);
            for step in 0..STEPS {
                let told = Told(|| format!("{id} step {step} seed {seed}"));
                let places: Vec<_> = object.attach_points.iter().flatten().copied().collect();
                let of_parts = ours.parts.iter().filter_map(|attached| forms.get(attached.part));
                let places: Vec<_> = places
                    .into_iter()
                    .chain(of_parts.flat_map(|part| part.data.attach_points.iter().flatten().copied()))
                    .collect();
                let place = places.get(random.below(places.len() as u32) as usize);
                let fitting = place.and_then(|place| by_point.get(place)).filter(|_| random.below(8) != 0);
                let part = match fitting {
                    Some(parts) => parts[random.below(parts.len() as u32) as usize],
                    None => all_parts[random.below(all_parts.len() as u32) as usize].id,
                };
                let new = Attached {
                    part: Link::new(part),
                    index: random.below(2) as u8,
                    rank: random.below(5) as u8,
                    is_disabled: false,
                };
                let labels = labels_of(id, &ours, &draw, &mut random);
                let can_have = ours.can_have(&forms.parts.get(part).unwrap().data, object, &labels, forms);
                assert_eq!(can_have, bench.can_have(part, address, &extra));
                counts[usize::from(can_have)] += 1;

                let old = (!ours.parts.is_empty()).then(|| random.below(ours.parts.len() as u32) as usize);
                match (random.below(6), old) {
                    (0, Some(place)) => {
                        let old = ours.parts[place];
                        ours.detach(old.part, old.index);
                        bench.detach(&extra, old);
                        assert_eq!(ours, extra.assembly(loaded));
                        assert_eq!(ours.remove_loose(object, forms), bench.remove_loose(&extra));
                    }
                    (1, Some(place)) => {
                        let is_disabled = !ours.parts[place].is_disabled;
                        ours.parts[place].is_disabled = is_disabled;
                        extra.set_disabled(place, is_disabled);
                    }
                    _ => {
                        let stays = ours.attach(new, object, forms);
                        bench.attach(&extra, new);
                        bench.remove_loose(&extra);
                        assert_eq!(
                            stays,
                            extra.assembly(loaded).parts.iter().any(|attached| attached.part == new.part)
                        );
                        counts[2] += usize::from(stays);
                    }
                }
                assert_eq!(ours, extra.assembly(loaded));
                drop(told);
            }
            let told = Told(|| format!("{id} at last, seed {seed}"));
            seed_game(game, seed);
            comparison.same_object(id, &ours, &extra, &mut Random::new(seed));
            drop(told);
            counts[3] += ours.parts.len();
        }
        println!(
            "{seed} objects: {} parts do not fit, {} do, {} were attached, {} were on at last",
            counts[0], counts[1], counts[2], counts[3]
        );
        assert!(counts.iter().all(|count| *count > 0));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn rules_for_names_merge_the_same() {
    /// `BGSInstanceNamingRules::MergeWith`, which changes the first one.
    const MERGE: usize = 0x1_402d_3310;
    /// Where the game has what writes saves, its size, and where that has its flags.
    const SAVES: usize = 0x1_45a7_3360;
    const SAVES_SIZE: usize = 0x400;
    const FLAGS: usize = 0x360;
    /// The flag for nothing being noted for saves.
    const NOTES_NOTHING: usize = 1 << 1;

    with_forms(|loaded, game, _| {
        let rules: Vec<_> = loaded.forms.naming_rules.iter().collect();
        // It is never freed, as the game still has it if this test fails.
        let saves = vec![0_usize; SAVES_SIZE / 8].leak();
        saves[FLAGS / 8] = NOTES_NOTHING;
        // SAFETY: the game has a pointer there, of which only the flags are used. The signature is that of the original.
        let (place, merge) = unsafe {
            let place = game.global::<usize>(SAVES);
            (place, game.function::<unsafe extern "win64" fn(usize, usize)>(MERGE))
        };
        // SAFETY: as above.
        let old = unsafe { place.replace(saves.as_ptr().expose_provenance()) };
        let mut random = Random::new(1);
        let mut count = 0;
        for _ in 0..500 {
            let mut ours = NamingRules::default();
            let theirs = game.create_form(NamingRules::TAG).unwrap();
            for _ in 0..3 {
                let other = rules[random.below(rules.len() as u32) as usize];
                ours.merge(&other.data);
                // SAFETY: both are forms with rules.
                unsafe { merge(theirs.address, loaded.address(other.id)) };
                count += same_rules(&ours, &theirs, game, loaded);
            }
        }
        // SAFETY: as above.
        unsafe { place.write(old) };
        println!("{count} rules");
        assert_ne!(count, 0);
    });
}

/// Compares rules for names, and gives their number.
fn same_rules(ours: &NamingRules, theirs: &GameForm, game: &Game, loaded: &Loaded) -> usize {
    const RULE_SIZE: usize = 0x38;

    let mut count = 0;
    for place in 0..10 {
        // SAFETY: the places and types are those of the original's classes.
        unsafe {
            let set = 0x28 + place * 0x18;
            let first: usize = theirs.get(set);
            let rules = ours.sets.get(place).map_or(&[][..], |rules| rules);
            assert_eq!(rules.len(), theirs.get::<u32>(set + 0x10) as usize);
            for (at, ours) in rules.iter().enumerate() {
                let theirs = GameForm { address: first + at * RULE_SIZE };
                assert_eq!(ours.text, game.text(theirs.address));
                let keywords = GameForm { address: theirs.get(8 + 0x10) };
                let keywords = (0..theirs.get::<u32>(8 + 0x18) as usize).map(|at| loaded.id(keywords.get(at * 8)));
                assert_eq!(loaded.known_labels(&ours.keywords.0), keywords.collect::<Vec<_>>());
                assert_eq!(ours.property.map_or(0xff, |rule| rule.property), theirs.get::<u8>(0x2c));
                assert_eq!(ours.order, theirs.get::<u16>(0x2e));
                count += 1;
            }
        }
    }
    count
}
