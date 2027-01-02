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
    added::AddedEntries,
    camera::Zoom,
    component::Component,
    condition::Condition,
    draw::{Conditions, Draw, Levels, Taken},
    equipment::{AimModel, Ammo, Armor, Weapon},
    global::Global,
    instance::{Assembler, Assembly, Attached, Buildable, PartSettings},
    item::MiscItem,
    keyword::{Keyword, KeywordKind},
    leveled::LeveledItem,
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
        parts::{Offer as PartOffer, PlayerParts, Subject},
        recipes::{Menu, NeededPerk},
        scrap::scrap,
        stock::{Order, Stock},
        tags::Tags,
        worth,
    },
    inventory::{
        Inventory, Particulars, Stack,
        moving::{Dice, Event, Exchange, Holder, HolderKind, Supply as Chance},
        stack::QuestAlias,
        worth::Carried,
    },
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
    stand_ins::Perk as Perks,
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
const READ: [Tag; 15] = [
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
    AimModel::TAG,
    Zoom::TAG,
    LeveledItem::TAG,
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

/// See [`KNOWN`].
struct Known {
    /// The forms by number.
    addresses: BTreeMap<u32, Object>,
    /// The addresses alone.
    forms: BTreeSet<Object>,
    /// The keywords of each kind, whose places the game keeps instead of pointers.
    labels: BTreeMap<u32, Vec<Object>>,
    /// The plugin of the record that the game reads or links.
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
fn with_forms(action: impl FnOnce(&Loaded, &mut Game)) {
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
    let loaded = LOADED.get_or_init(|| Loaded::new(&game));
    // New forms have no number. The game would look for a free one in a list that is not there.
    const HAS_NO_NUMBER: usize = 0x6fa;
    let has_no_number = game.thread_local::<bool>(HAS_NO_NUMBER);
    // SAFETY: a byte that is the thread's own.
    unsafe { *has_no_number = true };
    /// Where the game has the object with all forms.
    const ALL_FORMS: usize = 0x1_458c_f080;
    /// Where it has the player, of whom only the flags and the level matter, and the size.
    const PLAYER: usize = 0x1_45aa_4388;
    const PLAYER_SIZE: usize = 0x1000;
    /// Where that has the person, and where the person has the level.
    const PERSON: usize = 0xe0;
    const LEVEL: usize = 0x76;
    let (player, person) = (zeros(PLAYER_SIZE), zeros(PLAYER_SIZE));
    write(player, PERSON, person);
    write(person, LEVEL, PLAYER_LEVEL);
    // SAFETY: the game has pointers there, and the objects have what the functions here read of them.
    unsafe {
        *game.global::<Object>(ALL_FORMS) = loaded.all;
        *game.global::<Object>(PLAYER) = player;
    }
    action(loaded, &mut game);
    // SAFETY: as above. Nobody else has such an object.
    unsafe {
        *game.global::<Object>(ALL_FORMS) = 0;
        *game.global::<Object>(PLAYER) = 0;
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

        // The list of default objects is made when it is first asked for, which does not work later.
        call!(game, 0x1_4006_b2a0, fn() -> Object);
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
        Self { forms, addresses, ids, all }
    }

    #[track_caller]
    fn address(&self, id: FormId) -> Object {
        *self.addresses.get(&id.0).unwrap_or_else(|| panic!("the game has no form {id}"))
    }

    fn catalog(&self) -> Catalog<'_> {
        Catalog::new(&self.forms, self.bench_forms())
    }

    /// The forms of the owner, but with the made-up labels for better parts.
    fn bench_forms(&self) -> BenchForms {
        let found = BenchForms::find(&self.forms);
        assert!(found.skill_labels.is_some() && found.skill_ranks.is_some());
        BenchForms { skill_labels: Some(Link::new(SKILL_LABELS)), skill_ranks: Some(Link::new(SKILL_RANKS)), ..found }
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
    let count = plugins.iter().filter(|plugin| matches!(plugin.slot, Slot::Normal(_))).count() as u8;
    assert_eq!(usize::from(count), plugins.len());
    // The made-up plugin knows all others by the numbers that they have in the game.
    plugins.push(Plugin {
        name: "Made up".to_owned(),
        header: Header::default(),
        slot: Slot::Normal((QUEST.0 >> 24) as u8),
        masters: (0..count).map(Slot::Normal).collect(),
    });
    records.push(made_up(&plugins, &records, u32::from(count) << 24));
    (plugins, records)
}

/// Lists with labels for which the player makes better parts, and with the ranks that they add. With those of the owner,
/// no part in these tests is better than others.
const SKILL_LABELS: FormId = FormId(0xfd00_0801);
const SKILL_RANKS: FormId = FormId(0xfd00_0802);

/// What the owner's plugins do not have: something that a quest needs, recipes for parts that stand for none, recipes
/// that take something from leveled lists, and labels for better parts. `own` is the number of the plugin for itself.
fn made_up(plugins: &[Plugin], records: &[Vec<Raw>], own: u32) -> Vec<Raw> {
    /// The flag of a name in a quest for something that the quest needs.
    const IS_NEEDED: u32 = 1 << 2;

    let raw = |tag: Tag, id: u32, fields: &[(&[u8; 4], Vec<u8>)]| {
        let data = fields.iter().flat_map(|(tag, data)| field(Tag(**tag), data)).collect();
        Raw { tag, id: own | id & 0xff_ffff, flags: 0, version: 131, data }
    };
    let number = |number: u32| number.to_le_bytes().to_vec();
    let mut forms = Forms::default();
    for (plugin, records) in plugins.iter().zip(records) {
        forms.load(plugin, &contents(records), None).unwrap();
    }

    let quest = raw(Quest::TAG, QUEST.0, &[(b"ALST", number(ALIAS)), (b"FNAM", number(IS_NEEDED)), (b"ALED", vec![])]);
    let none = BenchForms::find(&forms).no_part;
    let mut made = vec![quest];
    let parts = forms.parts.iter().filter(|part| part.data.labels.contains(&none));
    made.extend((0x900..).zip(parts).map(|(id, part)| raw(Recipe::TAG, id, &[(b"CNAM", number(part.id.0))])));

    let parts = forms.parts.iter().filter(|part| part.data.attach_point.is_some()).step_by(7);
    let lists = forms.leveled_items.iter().cycle().zip(1..);
    made.extend((0xa00..).zip(parts).zip(lists).map(|((id, part), (list, count))| {
        let steel = forms.components.iter().next().unwrap().id;
        let ingredients = [steel.0, 2, list.id.0, count % 4].map(u32::to_le_bytes).concat();
        raw(Recipe::TAG, id, &[(b"CNAM", number(part.id.0)), (b"FVPA", ingredients)])
    }));

    // The labels that most weapons and armor have.
    let mut counts: BTreeMap<FormId, usize> = BTreeMap::new();
    let weapons = forms.weapons.iter().map(|form| &form.data.equipment);
    for equipment in weapons.chain(forms.armor.iter().map(|form| &form.data.equipment)) {
        for label in &equipment.keywords.0 {
            *counts.entry(label.id).or_default() += 1;
        }
    }
    let mut labels: Vec<_> = counts.into_iter().filter(|(id, _)| forms.keywords.get(*id).is_some()).collect();
    labels.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    let fits = forms.parts.iter().find_map(|part| (*part.data.labels.first()?)?.id.into()).unwrap();
    let ranks = [(labels[0].0, 1.9_f32), (labels[1].0, 2.0), (labels[2].0, 3.0), (fits, 1.0)];
    made.extend((0x810..).zip(ranks).map(|(id, (_, rank))| raw(Global::TAG, id, &[(b"FLTV", number(rank.to_bits()))])));
    let list = |id: FormId, forms: Vec<u32>| {
        let fields: Vec<_> = forms.into_iter().map(|form| (b"LNAM", number(form))).collect();
        raw(FormList::TAG, id.0, &fields)
    };
    made.push(list(SKILL_LABELS, ranks.iter().map(|(label, _)| label.0).collect()));
    made.push(list(SKILL_RANKS, (0x810..).take(ranks.len()).map(|id| own | id).collect()));
    made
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

/// The forms and numbers in an array of the game that is at this place of an object.
fn pairs_at(array: Object, loaded: &Loaded) -> Vec<(FormId, u32)> {
    if array == 0 { Vec::new() } else { loaded.pairs(read(array, 0), read(array, 0x10)) }
}

fn plain<T>(pairs: &[(Link<T>, u32)]) -> Vec<(FormId, u32)> {
    pairs.iter().map(|(form, count)| (form.id, *count)).collect()
}

/// A row in a menu of the game, which is a `ModChoiceData`.
#[derive(Debug, PartialEq)]
struct Row {
    makes: FormId,
    recipe: Option<FormId>,
    ingredients: Vec<(FormId, u32)>,
    perks: Vec<(FormId, u32)>,
    rank: u8,
}

/// The size of a `ModChoiceData`.
const ROW_SIZE: usize = 0x38;

fn rows_there(array: Object, loaded: &Loaded) -> Vec<Row> {
    let (rows, count): (Object, u32) = (read(array, 0), read(array, 0x10));
    let row = |row: Object| {
        let recipe = read(row, 8);
        Row {
            makes: id_of(read(row, 0)),
            recipe: (recipe != 0).then(|| id_of(recipe)),
            ingredients: pairs_at(read(row, 0x10), loaded),
            perks: loaded.pairs(read(row, 0x18), read(row, 0x28)),
            rank: read(row, 0x30),
        }
    };
    (0..count as usize).map(|place| row(rows + place * ROW_SIZE)).collect()
}

fn plain_perks(perks: &[NeededPerk]) -> Vec<(FormId, u32)> {
    perks.iter().map(|perk| (perk.lowest.id, perk.rank)).collect()
}

/// The level of the player, on which special loot in leveled lists depends.
const PLAYER_LEVEL: u16 = 10;

/// No recipe for food or drugs takes anything from a leveled list.
struct NoChance;

impl Chance for NoChance {
    fn assemble(&mut self, _: FormId, _: Option<&Conditions>) -> Option<Assembly> {
        None
    }

    fn draw(&mut self, list: FormId, _: u16, _: u16) -> Vec<Taken<'_>> {
        panic!("a recipe takes something from {list}")
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_can_be_cooked() {
    /// Where the menu has the workbench, its categories and its recipes.
    const WORKBENCH: usize = 0x2f8;
    const CATEGORIES: usize = 0x440;
    const RECIPES: usize = 0x810;

    static LABELS: [extern "win64" fn(Object, Object, Object) -> bool; 2] = [stand_ins::has_label; 2];

    with_forms(|loaded, game| {
        let forms = &loaded.forms;
        let catalog = loaded.catalog();
        let workbenches: BTreeSet<_> =
            forms.recipes.iter().filter_map(|recipe| Some(recipe.data.workbench?.id)).collect();
        let workbenches: Vec<_> =
            workbenches.into_iter().filter(|label| forms.keywords.get(*label).is_some()).collect();
        let mut offered = 0;
        for seed in 0..20 {
            *locked(&SEED) = seed;
            for (place, label) in workbenches.iter().enumerate() {
                // Some workbenches have two labels.
                let labels = [*label, workbenches[(place + seed as usize) % workbenches.len()]];
                let menu = zeros(0x900);
                let workbench = zeros(0x100);
                write(workbench, 0x28, 1_u32);
                write(workbench, 0x50, LABELS.as_ptr().expose_provenance());
                write(workbench, 0x58, labels.len());
                write(workbench, 0x60, labels.map(|label| loaded.address(label)));
                write(menu, WORKBENCH, workbench);
                call!(game, 0x1_40b1_1a30, fn(Object), menu);

                let ours = Menu::of(&labels.map(Link::new), &judge, forms);
                let (recipes, count): (Object, u32) = (read(menu, RECIPES), read(menu, RECIPES + 0x10));
                let theirs: Vec<_> = (0..count as usize).map(|place| id_of(read(recipes, place * 8))).collect();
                assert_eq!(ours.recipes.iter().map(|recipe| recipe.id).collect::<Vec<_>>(), theirs);
                let (categories, count): (Object, u32) = (read(menu, CATEGORIES), read(menu, CATEGORIES + 0x10));
                let theirs: Vec<_> = (0..count as usize).map(|place| id_of(read(categories, place * 16 + 8))).collect();
                assert_eq!(ours.categories.iter().map(|category| category.id).collect::<Vec<_>>(), theirs);

                for category in &ours.categories {
                    let category = Link::new(category.id);
                    let offers = ours.offers(category, &mut NoChance, &catalog);
                    offered += offers.len();
                    let is_in = |recipe: &&&f4_forms::Form<Recipe>| {
                        let product = recipe.data.product.and_then(|product| forms.type_of(product.id));
                        recipe.data.categories.contains(&Some(category)) && product != Some(FormList::TAG)
                    };
                    let theirs: Vec<_> = ours.recipes.iter().filter(is_in).collect();
                    let rows = zeros(theirs.len() * ROW_SIZE);
                    for (place, recipe) in theirs.iter().enumerate() {
                        let product = loaded.address(recipe.data.product.unwrap().id);
                        call!(
                            game,
                            0x1_40be_ba10,
                            fn(Object, Object, Object, u8) -> Object,
                            rows + place * ROW_SIZE,
                            loaded.address(recipe.id),
                            product,
                            0
                        );
                    }
                    let array = zeros(0x18);
                    write(array, 0, rows);
                    write(array, 8, theirs.len() as u32);
                    write(array, 0x10, theirs.len() as u32);
                    call!(game, 0x1_40b1_3a00, fn(Object, &u8), array, &0);
                    let ours = offers.iter().map(|offer| Row {
                        makes: offer.product,
                        recipe: Some(offer.recipe.id),
                        ingredients: plain(&offer.ingredients),
                        perks: plain_perks(&offer.perks),
                        rank: 0,
                    });
                    assert_eq!(ours.collect::<Vec<_>>(), rows_there(array, loaded));
                }
            }
        }
        println!("{} workbenches, {offered} offers", workbenches.len());
        assert!(workbenches.len() > 3 && offered > 3000);
    });
}

/// A weapon or armor with some parts, as both have it.
struct Thing {
    object: FormId,
    particulars: Particulars,
    extra: Object,
}

/// Something with places for parts, and with some parts that fit.
fn some_thing(random: &mut Random, loaded: &Loaded, game: &Game) -> Thing {
    let forms = &loaded.forms;
    let armor = forms.armor.iter().map(|form| (form.id, &form.data.equipment));
    let weapons = forms.weapons.iter().map(|form| (form.id, &form.data.equipment));
    let things: Vec<_> = armor.chain(weapons).filter(|(_, equipment)| !equipment.attach_points.is_empty()).collect();
    let (object, _) = things[random.below(things.len() as u32) as usize];
    let buildable = Buildable::find(forms, object).unwrap();
    let mut assembly = Assembly::default();
    for _ in 0..random.below(6) {
        let carried = Carried::find(forms, object).unwrap();
        let labels = carried.labels(Some(&assembly), forms).into_owned();
        let fitting: Vec<_> =
            forms.parts.iter().filter(|part| assembly.can_have(&part.data, buildable, &labels, forms)).collect();
        if fitting.is_empty() {
            break;
        }
        let part = Link::new(fitting[random.below(fitting.len() as u32) as usize].id);
        let new = Attached { part, index: 0, rank: 1 + random.below(3) as u8, is_disabled: false };
        assembly.attach(new, buildable, forms);
    }
    Thing::new(object, assembly, loaded, game)
}

impl Thing {
    fn new(object: FormId, assembly: Assembly, loaded: &Loaded, game: &Game) -> Self {
        let particulars = Particulars { assembly: Some(assembly), ..Particulars::default() };
        let extra = make_particulars(game, &particulars);
        call!(game, 0x1_4008_a260, fn(Object, Object, bool) -> Object, extra, loaded.address(object), false);
        Self { object, particulars, extra }
    }
}

/// Lets the game have a default object.
fn set_default_object(game: &Game, place: usize, form: Option<FormId>, loaded: &Loaded) {
    // SAFETY: the game has a pointer to a form there.
    unsafe { *game.global::<Object>(place) = form.map_or(0, |form| loaded.address(form)) };
}

/// Lets the game have the forms that the rules are about.
fn set_bench_forms(game: &Game, loaded: &Loaded) {
    let forms = loaded.bench_forms();
    set_default_object(game, 0x1_458e_3018, forms.skill_labels.map(|list| list.id), loaded);
    set_default_object(game, 0x1_458e_3050, forms.skill_ranks.map(|list| list.id), loaded);
    let objects = call!(game, 0x1_4006_b2a0, fn() -> Object);
    /// Where the list has the label of parts that stand for none.
    const NO_PART: usize = 0xb18;
    write(objects, NO_PART, loaded.address(forms.no_part.expect("the label for no part").id));
}

/// A menu of the game for weapons and armor, with something chosen.
fn make_menu(game: &Game, thing: &Thing, loaded: &Loaded) -> Object {
    const ENTRIES: usize = 0x3d0;
    /// The flag of a list of places that is not elsewhere.
    const IS_INSIDE: u32 = 1 << 31;

    let list = make_list(game);
    let form = loaded.address(thing.object);
    call!(game, 0x1_401a_b460, fn(Object, Object, u32, Object, u16), list, form, 1, thing.extra, 0);
    *locked(&stand_ins::ITEM) = [read(list, 0x58), stack_extra(read(list, 0x58), 0x35)];
    let menu = zeros(0x810);
    let entry = zeros(0x20);
    write(entry, 8, IS_INSIDE);
    write(menu, ENTRIES, entry);
    write(menu, ENTRIES + 0x10, 1_u32);
    menu
}

/// The extra data of this kind of the first stack of an item, or 0.
fn stack_extra(item: Object, kind: u8) -> Object {
    let stack: Object = read(item, 8);
    let mut next: Object = read(read(stack, 0x18), 8);
    while next != 0 && read::<u8>(next, 0x12) != kind {
        next = read(next, 8);
    }
    next
}

/// The parts that extra data of the game has, with their places and ranks.
fn parts_there(extra: Object) -> Vec<(FormId, u8, u8)> {
    let values: Object = if extra == 0 { 0 } else { read(extra, 0x18) };
    let count = if values == 0 { 0 } else { read::<u32>(read(values, 0), read::<u32>(values, 8) as usize) };
    let part = |place| {
        let part: Object = read(values, 0);
        (FormId(read(part, place * 8)), read(part, place * 8 + 4), read(part, place * 8 + 5))
    };
    (0..(count & 0xff_ffff) as usize / 8).map(part).collect()
}

fn parts_here(particulars: &Particulars) -> Vec<(FormId, u8, u8)> {
    let parts = particulars.assembly.iter().flat_map(|assembly| &assembly.parts);
    parts.map(|attached| (attached.part.id, attached.index, attached.rank)).collect()
}

/// Puts a part on the thing that the menu of the game has, compares it, and gives how many loose parts came off.
fn put_on(
    thing: &Thing,
    subject: &Subject<'_>,
    offer: &PartOffer<'_>,
    rules: &PlayerParts,
    loaded: &Loaded,
    game: &Game,
) -> usize {
    let item = locked(&stand_ins::ITEM)[0];
    let before = make_parts(game, thing.particulars.assembly.as_ref().unwrap());
    let after = make_parts(game, thing.particulars.assembly.as_ref().unwrap());
    // `ApplyChangesFunctor`, with the part, its rank, and no change of the favorite.
    let change = zeros(0x30);
    write(change, 0x10, after);
    write(change, 0x18, loaded.address(thing.object));
    write(change, 0x20, loaded.address(offer.part.id));
    write(change, 0x28, [offer.rank, 0, 0, 0xfe]);
    call!(game, 0x1_40b3_2230, fn(Object, Object, Object), change, loaded.address(thing.object), read(item, 8));
    locked(&DEEDS).clear();
    // What the original goes through the old parts with.
    let (is_without_collections, pointer) = (false, std::ptr::from_ref(&after).expose_provenance());
    let inner = [
        std::ptr::from_ref(&is_without_collections).expose_provenance(),
        std::ptr::from_ref(&pointer).expose_provenance(),
    ];
    let outer = std::ptr::from_ref(&inner).expose_provenance();
    call!(game, 0x1_40b2_d350, fn(Object, &Object), before, &outer);

    let mut particulars = thing.particulars.clone();
    let off = subject.attach(offer, &mut particulars, rules, &loaded.catalog());
    assert_eq!(parts_here(&particulars), parts_there(stack_extra(item, 0x35)));
    let off: Vec<_> = off.into_iter().map(|(item, _)| (item, 1)).collect();
    assert_eq!(off, *locked(&DEEDS));
    off.len()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_parts_can_be_put_on() {
    /// Where the menu has all things, the places, and what it offers.
    const SHARED: usize = 0xe0;
    const PLACES: usize = 0x440;
    const ROWS: usize = 0x2d0;
    const NO_PART: usize = 0x598;

    with_forms(|loaded, game| {
        set_bench_forms(game, loaded);
        let forms = &loaded.forms;
        let catalog = loaded.catalog();
        let random = &mut Random::new(2);
        let globals = |global: Link<Global>| forms.get(global).map(|global| global.data.value);
        let draw = Draw {
            forms,
            added: &AddedEntries::default(),
            globals: &globals,
            settings: game.settings(0),
            special_keyword: None,
            player_level: PLAYER_LEVEL,
            is_limited_to_player: false,
            levels: Levels::default(),
        };
        let places: Vec<_> =
            forms.keywords.iter().filter(|label| label.data.kind == KeywordKind::AttachPoint).collect();
        let (mut offered, mut makeable, mut loose, mut came_off, mut without) = (0, 0, 0, 0, 0);
        let (mut from_lists, mut better) = (0, 0);
        for round in 0..600 {
            *locked(&SEED) = round;
            let rules: PlayerParts = game.settings(round);
            let thing = some_thing(random, loaded, game);
            let subject = Subject::new(thing.object, &thing.particulars, &catalog).unwrap();
            let fitting = Buildable::find(forms, thing.object).unwrap().attach_points;
            let place = if random.below(5) == 0 {
                Link::new(places[random.below(places.len() as u32) as usize].id)
            } else {
                let Some(place) = fitting[random.below(fitting.len() as u32) as usize] else { continue };
                place
            };
            let mut things = Both::new(game);
            for part in forms.parts.iter().filter(|part| part.data.attach_point == Some(place)) {
                let item = part.data.loose_item.filter(|item| forms.misc_items.get(item.id).is_some());
                if let Some(item) = item.filter(|_| random.below(6) == 0) {
                    let part_rank = (random.below(2) == 0).then(|| random.below(4));
                    things.add(item.id, 1, Particulars { part_rank, ..Particulars::default() }, loaded, game);
                }
            }
            call!(game, 0x1_40be_d7a0, fn(Object, &u8), things.theirs + 0x58, &0);
            let stock = Stock::of([&things.ours], &catalog);

            let menu = make_menu(game, &thing, loaded);
            write(menu, SHARED, things.reference(1));
            write_array(menu + PLACES, vec![[0, loaded.address(place.id)]]);
            let assembler = Assembler { draw: &draw, settings: PartSettings::default() };
            let chance = &mut Dice { assembler, random: &mut game.random(round) };
            call!(game, 0x1_40b1_b950, fn(Object, Object), menu, loaded.address(thing.object));

            let offers = subject.offers(place, &stock, &rules, &judge, chance, &catalog);
            from_lists += offers
                .parts
                .iter()
                .filter(|offer| {
                    let recipe = offer.recipe.map_or(&[][..], |recipe| &recipe.data.ingredients);
                    recipe.len() == 2 && recipe[1].0.id != offer.ingredients.get(1).map_or(FormId(0), |it| it.0.id)
                })
                .count();
            better += offers.parts.iter().filter(|offer| offer.recipe.is_some() && offer.rank > 1).count();
            let theirs = rows_there(menu + ROWS, loaded);
            let ours = offers.parts.iter().map(|offer| Row {
                makes: offer.part.id,
                recipe: offer.recipe.map(|recipe| recipe.id),
                ingredients: plain(&offer.ingredients),
                perks: plain_perks(&offer.perks),
                rank: offer.rank,
            });
            assert_eq!(ours.take(theirs.len()).collect::<Vec<_>>(), theirs, "round {round}");
            // The original adds the others while it makes the texts of the menu.
            assert!(offers.parts[theirs.len()..].iter().all(|offer| offer.recipe.is_none() && offer.loose.is_some()));
            assert_eq!(offers.none.map_or(FormId(0), |part| part.id), id_of(read(menu, NO_PART)));
            offered += theirs.len();
            makeable += count_makeable(random, loaded, game, menu, &offers.parts[..theirs.len()]);
            loose += offers.parts.iter().filter(|offer| offer.loose.is_some()).count();
            without += usize::from(offers.none.is_some());

            let Some(offer) = offers.parts.get(random.below(offers.parts.len().max(1) as u32) as usize) else {
                continue;
            };
            came_off += put_on(&thing, &subject, offer, &rules, loaded, game);
        }
        println!("{better} are better, {from_lists} take something from leveled lists");
        assert!(better > 300 && from_lists > 100);
        println!("{offered} offers, {makeable} can be made, {loose} loose, {without} times none, {came_off} came off");
        assert!(offered > 1000 && makeable > 50 && loose > 100 && without > 20 && came_off > 50);
    });
}

/// Compares which of the parts that a menu of the game offers can be made from some things, and counts them.
fn count_makeable(random: &mut Random, loaded: &Loaded, game: &Game, menu: Object, offers: &[PartOffer<'_>]) -> usize {
    /// Where the menu has its rows and all things by price, and the size of a list.
    const ROWS: usize = 0x2d0;
    const THINGS: usize = 0x250;
    const LIST_SIZE: usize = 0x80;
    /// Of its own functions, only the one is called that tells conditions about the thing in the menu.
    static MENU: [extern "win64" fn() -> usize; 0x50] = [stand_ins::nothing; 0x50];

    let Some(wanted) = offers.get(random.below(offers.len().max(1) as u32) as usize) else { return 0 };
    let catalog = loaded.catalog();
    let mut things = Both::new(game);
    for _ in 0..3 {
        things.fill(&wanted.ingredients, random, loaded, game);
    }
    // As the game does it, in two steps.
    let shared = make_list(game);
    call!(game, 0x1_403f_ca00, fn(Object, Object, bool), things.reference(1), shared, true);
    call!(game, 0x1_40be_d7a0, fn(Object, &u8), shared + 0x58, &0);
    write(IS_DEAREST_FIRST, 0, false);
    call!(game, 0x1_40be_d720, fn(Object, Object), shared + 0x58, IS_DEAREST_FIRST + 2);
    write(menu, 0, MENU.as_ptr().expose_provenance());
    write(menu, THINGS, read::<[u8; LIST_SIZE]>(shared, 0));
    let bench = Bench::new([&things.ours], &catalog);
    let rows: Object = read(menu, ROWS);
    let is_same = |(place, offer): (usize, &PartOffer<'_>)| {
        let can_be_made = offer.can_be_made(&bench, &judge, &catalog);
        let row = rows + place * ROW_SIZE;
        assert_eq!(can_be_made, call!(game, 0x1_40b1_eba0, fn(Object, Object) -> bool, menu, row));
        usize::from(can_be_made)
    };
    offers.iter().enumerate().map(is_same).sum()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scrap_is_the_same() {
    /// Where the menu has the recipes for taking apart, and what one gets.
    const SCRAP_RECIPES: usize = 0x3f8;
    const GAINS: usize = 0x428;

    static MENU: [extern "win64" fn() -> Object; 0x50] = [stand_ins::parts; 0x50];

    with_forms(|loaded, game| {
        set_bench_forms(game, loaded);
        let forms = &loaded.forms;
        let catalog = loaded.catalog();
        let random = &mut Random::new(3);
        let recipes = zeros(0x810);
        // An empty `BSTHashMap` only has the address that stands for the end of its chains.
        write(recipes, SCRAP_RECIPES + 0x18, 0x1_436c_dad4_usize);
        let label = loaded.address(catalog.bench_forms.scrap_recipe.unwrap().id);
        let closure = [std::ptr::from_ref(&label).expose_provenance(), recipes];
        call!(game, 0x1_40b2_bd60, fn(Object, u32, &[usize; 2]), loaded.all, 143, &closure);
        let equipment = forms.armor.iter().map(|form| form.id).chain(forms.weapons.iter().map(|form| form.id));
        let with_recipe: Vec<_> = equipment.filter(|id| catalog.scrap_recipe_for(*id).is_some()).collect();
        let (mut gained, mut from_parts) = (0, 0);
        for round in 0..with_recipe.len() + 600 {
            let scrapping: Scrapping = game.settings(0);
            let factor = [1.0, 1.25, 1.5, 2.0][random.below(4) as usize];
            let perk = Perks { entry_point: 49, before_value: 0, factor, bonus: 0.0 };
            game.set_perk(perk);
            // First all things that have a recipe for it, and then any with parts.
            let thing = match with_recipe.get(round) {
                Some(&object) => Thing::new(object, Assembly::default(), loaded, game),
                None => some_thing(random, loaded, game),
            };
            let menu = make_menu(game, &thing, loaded);
            write(menu, 0, MENU.as_ptr().expose_provenance());
            write(menu, SCRAP_RECIPES, read::<[u64; 6]>(recipes, SCRAP_RECIPES));
            call!(game, 0x1_40b2_0c30, fn(Object), menu);
            let assembly = thing.particulars.assembly.as_ref();
            let ours = scrap(thing.object, assembly, &scrapping, &|part| perk.change(part), &catalog);
            let theirs = loaded.pairs(read(menu, GAINS), read(menu, GAINS + 0x10));
            assert_eq!(ours, theirs, "{} with {assembly:?}", thing.object);
            gained += usize::from(!ours.is_empty());
            from_parts += usize::from(round >= with_recipe.len() && !ours.is_empty());
        }
        println!("{gained} things gave something, {from_parts} of them with parts");
        assert!(gained > 400 && from_parts > 100);
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_are_marked_the_same() {
    with_forms(|loaded, game| {
        let catalog = loaded.catalog();
        let random = &mut Random::new(4);
        // Of `FavoritesManager`, only the map with the tagged components is asked. Empty, it only has the address that
        // stands for the end of its chains.
        let theirs = zeros(0x2d0);
        write(theirs, 0x198, 0x1_4380_6394_usize);
        let mut ours = Tags::default();
        let components: Vec<_> = loaded.forms.components.iter().map(|component| component.id).collect();
        let mut marked = 0;
        for _ in 0..60 {
            let component = components[random.below(components.len() as u32) as usize];
            call!(game, 0x1_4127_04b0, fn(Object, Object), theirs, loaded.address(component));
            let is_tagged = call!(game, 0x1_4127_0710, fn(Object, Object) -> bool, theirs, loaded.address(component));
            assert_eq!(ours.toggle(component), is_tagged);
            let is_marked = call!(game, 0x1_4127_07b0, fn(Object, Object) -> bool, theirs, loaded.address(component));
            assert_eq!(ours.marks(component, &catalog), is_marked);
            for item in loaded.forms.misc_items.iter().step_by(7) {
                let is_marked = call!(game, 0x1_4127_07b0, fn(Object, Object) -> bool, theirs, loaded.address(item.id));
                assert_eq!(ours.marks(item.id, &catalog), is_marked);
                marked += usize::from(is_marked);
            }
        }
        assert!(marked > 100);
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn recipes_and_loose_parts_are_found_the_same() {
    with_forms(|loaded, game| {
        let catalog = loaded.catalog();
        for item in &loaded.forms.misc_items {
            let theirs = call!(game, 0x1_4034_4dd0, fn(Object) -> Object, loaded.address(item.id));
            assert_eq!(catalog.loose_part(item.id).map_or(FormId(0), |part| part.id), id_of(theirs), "{}", item.id);
        }
        for recipe in &loaded.forms.recipes {
            let theirs = call!(game, 0x1_4016_9b10, fn(Object, Object) -> i32, loaded.address(recipe.id), 0);
            assert_eq!(worth(recipe, &magic_cost, &loaded.forms), theirs, "{}", recipe.id);
            let product = recipe.data.product.filter(|product| loaded.addresses.contains_key(&product.id.0));
            if let Some(product) = product {
                let theirs = call!(game, 0x1_402e_8480, fn(Object) -> Object, loaded.address(product.id));
                assert_eq!(catalog.recipe_for(product.id).unwrap().id, id_of(theirs));
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_containers_are_emptied_first() {
    /// Where the menu has the containers, and how many functions references have here.
    const CONTAINERS: usize = 0xf0;
    const FUNCTIONS: usize = 0x100;
    static REFERENCE: [extern "win64" fn(Object, &mut u32, Object) -> Object; FUNCTIONS] =
        [stand_ins::remove; FUNCTIONS];

    with_forms(|loaded, game| {
        let random = &mut Random::new(5);
        let objects: Vec<_> = loaded.forms.misc_items.iter().take(3).map(|item| item.id).collect();
        for round in 0..1000 {
            let mut containers: Vec<_> = (0..1 + random.below(4)).map(|_| Both::new(game)).collect();
            for container in &mut containers {
                for _ in 0..random.below(5) {
                    let object = objects[random.below(3) as usize];
                    let part_rank = Some(random.below(3));
                    let particulars = Particulars { part_rank, ..Particulars::default() };
                    container.add(object, 1 + random.below(5), particulars, loaded, game);
                }
            }
            let references = containers.iter().zip(1..).map(|(container, number)| {
                let reference = container.reference(number);
                write(reference, 0, REFERENCE.as_ptr().expose_provenance());
                reference
            });
            let menu = zeros(0x340);
            write_array(menu + CONTAINERS, references.collect());
            let (object, count) = (objects[random.below(3) as usize], random.below(25));
            locked(&DEEDS).clear();
            call!(game, 0x1_40be_c360, fn(Object, Object, u32), menu, loaded.address(object), count);
            let mut theirs = locked(&DEEDS).clone();
            theirs.retain(|(_, count)| *count != 0);

            let holders: Vec<_> = (1..).zip(&containers).map(|(number, _)| holder(FormId(number))).collect();
            let mut events = Vec::new();
            let mut exchange = Exchange { forms: &loaded.forms, supply: &mut NoChance, events: &mut events };
            let inventories = holders.iter().zip(containers.iter_mut().map(|container| &mut container.ours));
            take_from(inventories, object, count, &mut exchange);
            // Each stack is told apart here, and each container in the game.
            let mut ours: Vec<(FormId, u32)> = Vec::new();
            for event in &events {
                let Event::Moved(moved) = event else { panic!("{event:?}") };
                let from = moved.from.unwrap();
                match ours.last_mut().filter(|(last, _)| *last == from) {
                    Some((_, sum)) => *sum += moved.count,
                    None => ours.push((from, moved.count)),
                }
            }
            assert_eq!(ours, theirs, "round {round}");
        }
    });
}

fn holder(id: FormId) -> Holder {
    Holder { id, base: id, kind: HolderKind::Container, owner: None, level: 1 }
}
