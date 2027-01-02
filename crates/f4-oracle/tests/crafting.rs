//! What can be made at workbenches, what is used up for it and what is left over: the game's own functions say the same
//! for the recipes, parts and junk of the owner.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::c_void,
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
};

use f4_core::{formulas::items::Scrapping, random::Random};
use f4_formats::plugin::{self, Fields, Header, Item, Items, Tag};
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    component::Component,
    condition::Condition,
    draw::Conditions,
    draw::Taken,
    equipment::{Ammo, Armor, Weapon},
    global::Global,
    instance::{Assembly, Attached},
    item::MiscItem,
    keyword::{Keyword, KeywordKind},
    list::{DefaultObject, DefaultObjects, FormList},
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin, Slot},
    magic::Ingestible,
    part::{Part, Recipe},
    perk::Perk,
    quest::Quest,
};
use f4_gameplay::{
    crafting::{
        BenchForms, Catalog, Needs,
        bench::{Bench, left_over, take_from},
        parts::{PlayerParts, Subject},
        recipes::{Menu, needed_perks},
        scrap::scrap,
        stock::{Order, Stock, Supply},
        tags::Tags,
        worth,
    },
    inventory::{
        Inventory, Particulars, Stack,
        moving::{Exchange, Holder, HolderKind, Supply as Chance},
        stack::QuestAlias,
    },
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

/// An object of the game.
type Object = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own or
        // have what the function reads.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// The types of records that the game reads for these tests.
const READ: [Tag; 12] = [
    Keyword::TAG,
    Global::TAG,
    Component::TAG,
    MiscItem::TAG,
    Ammo::TAG,
    Ingestible::TAG,
    Perk::TAG,
    FormList::TAG,
    Part::TAG,
    Weapon::TAG,
    Armor::TAG,
    Recipe::TAG,
];

/// Something that a quest needs, as the made-up quest here says.
const QUEST: FormId = FormId(0xfd00_0800);
/// Its name for what it needs.
const ALIAS: u32 = 1;
/// How many shots are in a weapon that a quest needs, by which the game knows it here.
const ROUNDS: u32 = 77;

/// The forms of the owner, as the port and the game have them.
struct Loaded {
    forms: Forms,
    /// The addresses of the forms in the game, by number.
    addresses: HashMap<u32, Object>,
    /// The numbers of the forms at these addresses.
    ids: HashMap<Object, FormId>,
    /// The keywords of each kind, whose places the game keeps instead of pointers.
    labels: BTreeMap<u32, Vec<Object>>,
    /// The game's object with all forms, of which it has the recipes and parts.
    all: Object,
}

/// A record with the numbers that it has in its plugin.
struct Raw {
    tag: Tag,
    id: u32,
    flags: u32,
    version: u16,
    data: Vec<u8>,
}

static LOADED: OnceLock<Loaded> = OnceLock::new();
/// What the stand-ins for functions of the game know while it loads.
static KNOWN: Mutex<Known> =
    Mutex::new(Known { addresses: BTreeMap::new(), forms: BTreeSet::new(), labels: BTreeMap::new(), plugin: None });

struct Known {
    addresses: BTreeMap<u32, Object>,
    /// The addresses alone.
    forms: BTreeSet<Object>,
    labels: BTreeMap<u32, Vec<Object>>,
    plugin: Option<&'static Plugin>,
}

/// What the game did, by the numbers of the things.
static DEEDS: Mutex<Vec<(FormId, u32)>> = Mutex::new(Vec::new());

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes into an object of the game.
fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// An object full of zeros, which is never freed.
fn zeros(size: usize) -> Object {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

fn id_of(form: Object) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, 0x14) })
}

mod stand_ins {
    //! What the game calls instead of its own functions.

    use super::*;

    pub extern "win64" fn form_of_number(number: u32) -> Object {
        locked(&KNOWN).addresses.get(&number).copied().unwrap_or(0)
    }

    pub extern "win64" fn to_running_number(number: &mut u32, _file: usize) {
        /// The numbers of built-in forms.
        const BUILT_IN: u32 = 0x7ff;
        if let Some(plugin) = locked(&KNOWN).plugin.filter(|_| *number > BUILT_IN) {
            *number = plugin.form_id(*number).0;
        }
    }

    /// The same where the original has that function inside of others.
    pub extern "win64" fn to_number_of_file(file: usize, number: &mut u32) {
        to_running_number(number, file);
    }

    pub extern "win64" fn place_of_label(label: Object, kind: u32) -> u16 {
        let known = locked(&KNOWN);
        let place = known.labels.get(&kind).and_then(|labels| labels.iter().position(|other| *other == label));
        place.map_or(u16::MAX, |place| place.try_into().unwrap())
    }

    pub extern "win64" fn label_at(kind: u32, place: u16) -> Object {
        locked(&KNOWN).labels.get(&kind).and_then(|labels| labels.get(usize::from(place)).copied()).unwrap_or(0)
    }

    /// Whether a quest needs what has this extra data.
    pub extern "win64" fn is_needed_by_quest(extra: Object) -> bool {
        const ROUNDS_IN_WEAPON: u8 = 0x6a;
        let mut next: Object = if extra == 0 { 0 } else { read(extra, 8) };
        while next != 0 {
            if read::<u8>(next, 0x12) == ROUNDS_IN_WEAPON {
                return read::<u32>(next, 0x18) == ROUNDS;
            }
            next = read(next, 8);
        }
        false
    }

    /// Whether a condition is true.
    pub extern "win64" fn is_true(condition: Object, _asked: Object) -> bool {
        answer(read(condition, 0x18), id_of_parameter(read(condition, 0x20)))
    }

    /// The parameter of a condition: a form, or a number that is no address.
    fn id_of_parameter(parameter: Object) -> FormId {
        let is_form = locked(&KNOWN).forms.contains(&parameter);
        if is_form { id_of(parameter) } else { FormId(0) }
    }

    /// What the magic of something costs.
    pub extern "win64" fn cost(magic: Object, _caster: Object) -> f32 {
        magic_cost(id_of(magic))
    }

    /// `TESObjectREFR::AddInventoryItem`.
    pub extern "win64" fn add(_to: Object, object: Object, _extra: Object, count: u32) {
        locked(&DEEDS).push((id_of(object), count));
    }

    /// `TESObjectREFR::RemoveItem`.
    pub extern "win64" fn remove(from: Object, handle: &mut u32, removal: Object) -> Object {
        locked(&DEEDS).push((FormId(read(from, 0x14)), read(removal, 0x28)));
        *handle = 0;
        std::ptr::from_mut(handle).expose_provenance()
    }

    /// Whether a workbench has a label.
    pub extern "win64" fn has_label(labels: Object, label: Object, _: Object) -> bool {
        label != 0 && (1..=read::<usize>(labels, 8)).any(|place| read::<Object>(labels, 8 + place * 8) == label)
    }

    /// Stands for functions that say no or nothing.
    pub extern "win64" fn nothing() -> usize {
        0
    }

    /// What `BGSInventoryInterface` and a menu give: an item, and its extra data for parts.
    pub static ITEM: Mutex<[Object; 2]> = Mutex::new([0; 2]);

    pub extern "win64" fn item() -> Object {
        locked(&ITEM)[0]
    }

    pub extern "win64" fn parts() -> Object {
        locked(&ITEM)[1]
    }
}

/// How conditions are answered here. It differs for the seed.
static SEED: Mutex<u32> = Mutex::new(0);

fn answer(function: u16, parameter: FormId) -> bool {
    let number = (u32::from(function) << 16 ^ parameter.0 ^ *locked(&SEED)).wrapping_mul(0x9e37_79b1);
    number >> 29 != 0
}

fn judge(condition: &Condition) -> bool {
    let parameter = condition.parameters[0].form;
    let is_form = locked(&KNOWN).addresses.contains_key(&parameter.0);
    answer(condition.function, if is_form { parameter } else { FormId(0) })
}

/// What magic costs in these tests, as how strong it is is not part of them.
fn magic_cost(id: FormId) -> f32 {
    (id.0 % 97) as f32 * 0.75
}

/// The game with all forms, and without what does not matter for workbenches.
fn with_forms(action: impl FnOnce(&Loaded, &Game)) {
    let functions: [(usize, *const c_void); 15] = [
        // `TESForm::GetFormByNumericID` and `AddCompileIndex`.
        (0x1_4015_2c90, stand_ins::form_of_number as *const c_void),
        (0x1_4015_49f0, stand_ins::to_running_number as *const c_void),
        // `TESFile::GetIndexFile` and `AdjustFormIDFileIndex`.
        (0x1_4012_f980, stand_ins::nothing as *const c_void),
        (0x1_4013_1fa0, stand_ins::to_number_of_file as *const c_void),
        // `BGSKeyword::GetIndexForTypedKeyword` and `GetTypedKeywordByIndex`.
        (0x1_4056_8ff0, stand_ins::place_of_label as *const c_void),
        (0x1_4056_9070, stand_ins::label_at as *const c_void),
        // `ExtraDataList::HasQuestObjectAlias`.
        (0x1_4009_89a0, stand_ins::is_needed_by_quest as *const c_void),
        // `TESConditionItem::IsTrue`.
        (0x1_4072_c530, stand_ins::is_true as *const c_void),
        // `MagicItem::GetCost`.
        (0x1_4007_8da0, stand_ins::cost as *const c_void),
        // `TESObjectREFR::AddInventoryItem`.
        (0x1_403f_bb00, stand_ins::add as *const c_void),
        // `Value::ObjectInterface::GetMember` of Scaleform, and `ExamineMenu::GetSelectedIndex`.
        (0x1_420a_8060, stand_ins::nothing as *const c_void),
        (0x1_40b1_b280, stand_ins::nothing as *const c_void),
        // `BGSInventoryInterface::RequestInventoryItem`.
        (0x1_401a_3650, stand_ins::item as *const c_void),
        // What tells menus that inventories changed: `BGSInventoryInterface::RemoveAllAgents` and `HandleItemRemoval`.
        (0x1_401a_3f70, stand_ins::nothing as *const c_void),
        (0x1_401a_4050, stand_ins::nothing as *const c_void),
    ];
    let mut game = game();
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    // New forms have no number. The game would look for a free one in a list that is not there.
    const HAS_NO_NUMBER: usize = 0x6fa;
    let has_no_number = game.thread_local::<bool>(HAS_NO_NUMBER);
    // SAFETY: a byte that is the thread's own.
    unsafe { *has_no_number = true };
    let loaded = LOADED.get_or_init(|| Loaded::new(&game));
    /// Where the game has the object with all forms.
    const ALL_FORMS: usize = 0x1_458c_f080;
    // SAFETY: the game has a pointer there, and the object has what the functions here read of it.
    unsafe { *game.global::<Object>(ALL_FORMS) = loaded.all };
    action(loaded, &game);
    // SAFETY: as above. Nobody else has such an object.
    unsafe {
        *game.global::<Object>(ALL_FORMS) = 0;
        *has_no_number = false;
    }
}

impl Loaded {
    fn new(game: &Game) -> Self {
        /// The function that links a form, and the places of the arrays of recipes and parts among all forms.
        const LINK_FORM: usize = 0x1_4015_2bc0;
        const RECIPES: usize = 0xdd0;
        const PARTS: usize = 0xde8;
        const ALL_FORMS_SIZE: usize = 0x1020;

        let (plugins, records) = records();
        let plugins: &'static [Plugin] = Vec::leak(plugins);
        let mut forms = Forms::default();
        // The last record of each form counts, in the place of the first.
        let mut order = Vec::new();
        let mut last: HashMap<FormId, (&'static Plugin, &Raw)> = HashMap::new();
        for (plugin, records) in plugins.iter().zip(&records) {
            forms.load(plugin, &contents(records), None).unwrap();
            for record in records {
                let id = plugin.form_id(record.id);
                if last.insert(id, (plugin, record)).is_none() {
                    order.push(id);
                }
            }
        }
        let quest = forms.quests.get(QUEST).expect("the made-up quest");
        assert_eq!(quest.data.aliases.len(), 1);
        // The game looks for keywords while it reads others.
        order.sort_by_key(|id| last[id].1.tag != Keyword::TAG);
        order.retain(|id| READ.contains(&last[id].1.tag));
        let mut ids = HashMap::new();
        for id in &order {
            let (plugin, record) = last[id];
            locked(&KNOWN).plugin = Some(plugin);
            let form = game.load_form_with(record.tag, record.flags, record.version, &record.data).address;
            const IS_TEMPORARY: u32 = 0x4000;
            write(form, 0x14, id.0);
            write(form, 0x10, read::<u32>(form, 0x10) & !IS_TEMPORARY);
            ids.insert(form, *id);
            let mut known = locked(&KNOWN);
            known.addresses.insert(id.0, form);
            known.forms.insert(form);
            if let Some(keyword) = forms.keywords.get(*id) {
                known.labels.entry(keyword.data.kind as u32).or_default().push(form);
            }
        }
        for id in &order {
            let (plugin, _) = last[id];
            let form = {
                let mut known = locked(&KNOWN);
                known.plugin = Some(plugin);
                known.addresses[&id.0]
            };
            // SAFETY: the signature is that of the original.
            let link = unsafe { game.function::<unsafe extern "win64" fn(Object)>(LINK_FORM) };
            // SAFETY: the form was made by the game.
            game.with_actor_values(|| unsafe { link(form) });
        }
        let mut known = locked(&KNOWN);
        known.plugin = None;
        let all = zeros(ALL_FORMS_SIZE);
        let of = |ids: Vec<FormId>| ids.into_iter().map(|id| known.addresses[&id.0]).collect::<Vec<_>>();
        for (place, forms) in [
            (RECIPES, of(forms.recipes.iter().map(|form| form.id).collect())),
            (PARTS, of(forms.parts.iter().map(|form| form.id).collect())),
        ] {
            write_array(all + place, forms);
        }
        let addresses = known.addresses.iter().map(|(&id, &form)| (id, form)).collect();
        Self { forms, addresses, ids, labels: known.labels.clone(), all }
    }

    #[track_caller]
    fn address(&self, id: FormId) -> Object {
        *self.addresses.get(&id.0).unwrap_or_else(|| panic!("the game has no form {id}"))
    }

    fn catalog(&self) -> Catalog<'_> {
        Catalog::new(&self.forms, BenchForms::find(&self.forms))
    }

    /// The forms at the places of a `BSTArray` of pointers and numbers.
    fn pairs(&self, items: Object, count: u32) -> Vec<(FormId, u32)> {
        let pair = |place| (self.ids[&read::<Object>(items, place * 16)], read(items, place * 16 + 8));
        (0..count as usize).map(pair).collect()
    }
}

/// Lets a `BSTArray` of the game have these items.
fn write_array<T>(array: Object, items: Vec<T>) {
    write(array, 8, items.len() as u32);
    write(array, 0x10, items.len() as u32);
    write(array, 0, items.leak().as_ptr().expose_provenance());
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

fn field(tag: Tag, data: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(data.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(data.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], data].concat();
    };
    [&tag.0[..], &size.to_le_bytes(), data].concat()
}

/// A text in place of the number of one: two in three have a name.
fn made_up_text(number: &[u8]) -> Vec<u8> {
    const WORDS: [&str; 6] = ["Grip", "grip", "Steel", "Oil", "", "Long Barrel"];
    let number = number.iter().fold(7_u32, |sum, byte| sum.wrapping_mul(31) + u32::from(*byte));
    let word = WORDS[number as usize % WORDS.len()];
    if word.is_empty() { vec![0] } else { format!("{word} {}\0", number / 6 % 40).into_bytes() }
}

/// The official plugins of the owner in their order, with the records of each that are read here, and a made-up one.
fn records() -> (Vec<Plugin>, Vec<Vec<Raw>>) {
    /// The types of which only the port needs to know.
    const OURS: [Tag; 2] = [DefaultObject::TAG, DefaultObjects::TAG];

    fn read(items: Items<'_>, records: &mut Vec<Raw>) {
        /// The flags of a record that only changes a part of a form, and of a packed one, which ours are not.
        const PARTIAL: u32 = 0x4000;
        const IS_PACKED: u32 = 0x4_0000;
        for item in items {
            match item.unwrap() {
                Item::Group(group) => read(group.items, records),
                Item::Record(record)
                    if record.flags & PARTIAL != 0 || ![&READ[..], &OURS].concat().contains(&record.tag) => {}
                Item::Record(record) => {
                    // Scripts need a machine, and the texts are in files that this test does without.
                    let data = record.data().unwrap();
                    let parts = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
                    let data = parts.flat_map(|part| match &part.tag.0 {
                        b"FULL" => field(part.tag, &made_up_text(part.data)),
                        _ => field(part.tag, part.data),
                    });
                    let (tag, id, flags) = (record.tag, record.id, record.flags & !IS_PACKED);
                    records.push(Raw { tag, id, flags, version: record.version, data: data.collect() });
                }
            }
        }
    }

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
    let records = plugins.iter().map(|plugin| {
        let mut records = Vec::new();
        read(plugin::read(&contents[&plugin.name]).unwrap().1, &mut records);
        records
    });
    let mut records: Vec<_> = records.collect();
    /// The flag of a name in a quest for something that the quest needs.
    const IS_NEEDED: u32 = 1 << 2;
    let name = [(b"ALST", &ALIAS.to_le_bytes()[..]), (b"FNAM", &IS_NEEDED.to_le_bytes()), (b"ALED", &[])];
    let data = name.iter().flat_map(|(tag, data)| field(Tag(**tag), data)).collect();
    plugins.push(Plugin {
        name: "Made up".to_owned(),
        header: Header::default(),
        slot: Slot::Normal((QUEST.0 >> 24) as u8),
        masters: Vec::new(),
    });
    records.push(vec![Raw { tag: Quest::TAG, id: QUEST.0 & 0xff_ffff, flags: 0, version: 131, data }]);
    (plugins, records)
}

/// An empty list of things of the game.
fn make_list(game: &Game) -> Object {
    const NO_OWNER: u32 = 0;
    call!(game, 0x1_401a_b0e0, fn(Object, Object, &u32) -> Object, zeros(0x80), 0, &NO_OWNER)
}

/// A new list of extra data of the game that says the same.
fn make_particulars(game: &Game, particulars: &Particulars) -> Object {
    let list = call!(game, 0x1_4008_0750, fn(Object) -> Object, zeros(0x28));
    if let Some(rank) = particulars.part_rank {
        call!(game, 0x1_4008_9630, fn(Object, u32), list, rank);
    }
    if let Some(rounds) = particulars.item.rounds {
        call!(game, 0x1_4009_74c0, fn(Object, u32), list, rounds);
    }
    if let Some(assembly) = &particulars.assembly {
        call!(game, 0x1_4004_2fa0, fn(Object, Object) -> Object, list, make_parts(game, assembly));
    }
    list
}

/// The extra data of the game for parts.
fn make_parts(game: &Game, assembly: &Assembly) -> Object {
    let extra = call!(game, 0x1_4004_2480, fn(Object) -> Object, zeros(0x28));
    for &Attached { part, index, rank, is_disabled } in &assembly.parts {
        let part = stand_ins::form_of_number(part.id.0);
        call!(game, 0x1_4003_bf70, fn(Object, Object, u8, u8, bool), extra, part, index, rank, false);
        assert!(!is_disabled, "nobody makes such parts here");
    }
    extra
}

/// An inventory, as the port and the game have it.
struct Both {
    ours: Inventory,
    theirs: Object,
}

impl Both {
    fn new(game: &Game) -> Self {
        Self { ours: Inventory::default(), theirs: make_list(game) }
    }

    fn add(&mut self, object: FormId, count: u32, particulars: Particulars, loaded: &Loaded, game: &Game) {
        let (form, extra) = (loaded.address(object), make_particulars(game, &particulars));
        call!(game, 0x1_401a_b460, fn(Object, Object, u32, Object, u16), self.theirs, form, count, extra, 0);
        self.ours.add(object, Stack::new(count, particulars), &loaded.forms);
    }

    /// Adds things that are often of use for these ingredients, and others.
    fn fill(&mut self, ingredients: &[(Link<Any>, u32)], random: &mut Random, loaded: &Loaded, game: &Game) {
        static JUNK: OnceLock<HashMap<FormId, Vec<FormId>>> = OnceLock::new();
        let junk = JUNK.get_or_init(|| {
            let mut junk: HashMap<FormId, Vec<FormId>> = HashMap::new();
            for item in &loaded.forms.misc_items {
                for (component, _) in &item.data.components {
                    junk.entry(component.id).or_default().push(item.id);
                }
            }
            junk
        });
        let all = &loaded.forms.misc_items;
        for _ in 0..random.below(4) * 4 {
            let some = ingredients.get(random.below(ingredients.len() as u32 + 2) as usize);
            let object = match some {
                Some((ingredient, _)) => match junk.get(&ingredient.id) {
                    Some(junk) => junk[random.below(junk.len() as u32) as usize],
                    None => ingredient.id,
                },
                None => all.iter().nth(random.below(all.len() as u32) as usize).unwrap().id,
            };
            let mut particulars = Particulars::default();
            if random.below(6) == 0 {
                particulars.item.rounds = Some(ROUNDS);
                particulars.aliases = vec![QuestAlias { quest: Link::new(QUEST), alias: ALIAS }];
            }
            particulars.part_rank = (random.below(4) == 0).then(|| random.below(4));
            self.add(object, 1 + random.below(12), particulars, loaded, game);
        }
    }

    /// A reference of the game that has these things.
    fn reference(&self, number: u32) -> Object {
        let reference = zeros(0x110);
        write(reference, 0x14, number);
        write(reference, 0x28, 1_u32);
        write(reference, 0xf8, self.theirs);
        reference
    }
}

/// `BSScrapArray`.
#[repr(C)]
#[derive(Default)]
struct ScrapArray {
    heap: usize,
    items: usize,
    capacity: u64,
    size: u32,
}

/// Where the game has whether it takes the dearest junk first.
const IS_DEAREST_FIRST: usize = 0x1_45a6_90d0;

fn kinds_there(list: Object, loaded: &Loaded) -> Vec<FormId> {
    let items: Object = read(list, 0x58);
    (0..read::<u32>(list, 0x68) as usize).map(|place| loaded.ids[&read(items, place * 16)]).collect()
}

fn kinds(stock: &Stock) -> Vec<FormId> {
    stock.supplies().iter().map(|supply| supply.object).collect()
}

/// Ingredients of a recipe of the owner, or others.
fn some_ingredients(random: &mut Random, loaded: &Loaded) -> Vec<(Link<Any>, u32)> {
    let forms = &loaded.forms;
    let any = |random: &mut Random, count: usize| random.below(count as u32) as usize;
    if random.below(3) > 0 {
        return forms.recipes.iter().nth(any(random, forms.recipes.len())).unwrap().data.ingredients.clone();
    }
    let mut all: Vec<(Link<Any>, u32)> = Vec::new();
    for _ in 0..1 + random.below(4) {
        let component = forms.components.iter().nth(any(random, forms.components.len())).unwrap();
        all.push((Link::new(component.id), random.below(9)));
        if random.below(2) == 0 {
            // Junk that has the same component in it.
            let has =
                |item: &&f4_forms::Form<MiscItem>| item.data.components.iter().any(|(it, _)| it.id == component.id);
            let junk: Vec<_> = forms.misc_items.iter().filter(has).collect();
            if !junk.is_empty() {
                all.push((Link::new(junk[any(random, junk.len())].id), random.below(5)));
            }
        }
    }
    let mut seen = HashSet::new();
    all.retain(|(ingredient, _)| seen.insert(ingredient.id));
    if random.below(2) == 0 {
        all.reverse();
    }
    all
}

/// The ingredients as the game has them.
fn make_ingredients(ingredients: &[(Link<Any>, u32)], loaded: &Loaded) -> Object {
    let array = zeros(0x18);
    write_array(array, ingredients.iter().map(|(id, count)| (loaded.address(id.id), u64::from(*count))).collect());
    array
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_things_are_used_up() {
    with_forms(|loaded, game| {
        let catalog = loaded.catalog();
        let random = &mut Random::new(1);
        let (mut enough, mut given_back) = (0, 0);
        for round in 0..3000 {
            let ingredients = some_ingredients(random, loaded);
            let mut containers: Vec<_> = (0..1 + random.below(3)).map(|_| Both::new(game)).collect();
            for container in &mut containers {
                container.fill(&ingredients, random, loaded, game);
            }

            // What all workbenches do first: one list of everything, and another one that is sorted by price.
            let shared = make_list(game);
            for container in &containers {
                let reference = container.reference(1);
                call!(game, 0x1_403f_ca00, fn(Object, Object, bool), reference, shared, true);
            }
            call!(game, 0x1_40be_d7a0, fn(Object, &u8), shared + 0x58, &0);
            let mut bench = Bench::new(containers.iter().map(|container| &container.ours), &catalog);
            assert_eq!(kinds(bench.stock()), kinds_there(shared, loaded), "round {round}");
            let sorted = make_list(game);
            let reference = zeros(0x110);
            write(reference, 0xf8, shared);
            call!(game, 0x1_403f_ca00, fn(Object, Object, bool), reference, sorted, true);
            for (is_dearest_first, order) in [(true, Order::DearestFirst), (false, Order::CheapestFirst)] {
                let list = make_list(game);
                call!(game, 0x1_403f_ca00, fn(Object, Object, bool), reference, list, true);
                write(IS_DEAREST_FIRST, 0, is_dearest_first);
                call!(game, 0x1_40be_d720, fn(Object, Object), list + 0x58, IS_DEAREST_FIRST + 2);
                let ours = bench.stock().sorted(order, &catalog);
                assert_eq!(kinds(&ours), kinds_there(list, loaded), "round {round}");
            }
            call!(game, 0x1_40be_d720, fn(Object, Object), sorted + 0x58, IS_DEAREST_FIRST + 2);

            let there = make_ingredients(&ingredients, loaded);
            for repair_factor in [None, Some(0.1)] {
                let needs = Needs { repair_factor, ..Needs::new(&ingredients) };
                let mut chosen = ScrapArray::default();
                let is_enough = call!(
                    game,
                    0x1_402e_81e0,
                    fn(Object, Object, &mut ScrapArray, bool) -> bool,
                    there,
                    sorted,
                    &mut chosen,
                    repair_factor.is_some()
                );
                let ours = bench.stock().sorted(Order::CheapestFirst, &catalog).choose(&needs, &catalog);
                assert_eq!(ours.is_enough, is_enough, "round {round}: {ingredients:?}");
                assert_eq!(ours.things, loaded.pairs(chosen.items, chosen.size), "round {round}: {ingredients:?}");
                for (place, &(ingredient, count)) in ingredients.iter().enumerate() {
                    let mut missing = 0;
                    let has = call!(
                        game,
                        0x1_402e_8280,
                        fn(Object, u32, &ScrapArray, &mut u32) -> bool,
                        there,
                        place as u32,
                        &chosen,
                        &mut missing
                    );
                    assert_eq!(ours.missing(ingredient, count, &catalog), missing, "round {round}");
                    assert_eq!(has, missing == 0);
                }
                let left = left_over(&needs, &ours.things, &catalog);
                assert_eq!(left, left_over_there(game, there, &chosen, repair_factor.is_some()), "round {round}");
                given_back += left.len();
            }

            // Menus first ask whether there is enough, and then choose.
            let needs = Needs::new(&ingredients);
            let menu = zeros(0x810);
            write(menu, 0x300, make_particulars(game, &Particulars::default()));
            let mut chosen = ScrapArray::default();
            let is_enough = call!(
                game,
                0x1_40be_b170,
                fn(Object, Object, Object, &mut ScrapArray) -> bool,
                menu,
                there,
                sorted,
                &mut chosen
            );
            let ours = bench.choose(&needs, &catalog);
            assert_eq!(ours.things, loaded.pairs(chosen.items, chosen.size), "round {round}: {ingredients:?}");
            assert_eq!(ours.is_enough, is_enough, "round {round}: {ingredients:?}");
            enough += usize::from(is_enough);
        }
        println!("enough {enough} times, {given_back} things given back");
        assert!(enough > 300 && given_back > 1000);
    });
}

/// What the game gives back.
fn left_over_there(game: &Game, ingredients: Object, used: &ScrapArray, is_repair: bool) -> Vec<(FormId, u32)> {
    locked(&DEEDS).clear();
    call!(game, 0x1_40b2_5af0, fn(Object, &ScrapArray, Object, bool), ingredients, used, 0x1000, is_repair);
    let mut left = locked(&DEEDS).clone();
    left.retain(|(_, count)| *count != 0);
    left
}

