//! Parts of things in the world, in inventories and in saves, and what is done at workbenches: the game's own functions
//! do the same with the owner's things.

use std::{
    collections::{BTreeMap, HashMap},
    env,
    ffi::{CStr, c_char, c_void},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    time::SystemTime,
};

use f4_core::{formulas::items::Scrapping, name::Name, random::Random};
use f4_formats::{
    plugin::{self, Fields, Header, Item as PluginItem, Items, Tag},
    save::{Kind, Save},
    script::Script,
};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    added::AddedEntries,
    camera::Zoom,
    component::Component,
    condition::Condition,
    draw::{Conditions, Draw, Levels, Taken},
    equipment::{AimModel, Ammo, Armor, Weapon},
    global::Global,
    instance::{Assembler, Assembly, Attached, Buildable, PartSettings},
    item::{MiscItem, Ownership},
    keyword::{Keyword, KeywordKind},
    leveled::LeveledItem,
    list::{DefaultObject, DefaultObjects, FormList},
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin, Slot},
    magic::Ingestible,
    part::{NamingRules, Part, Recipe},
    perk::Perk,
};
use f4_gameplay::{
    crafting::{
        BenchForms, Catalog, Needs,
        parts::{Offer, PlayerParts, Subject},
        recipes,
        stock::Stock,
        title_of,
    },
    inventory::{
        Inventory, Marks, Particulars, Stack,
        moving::{Dice, Event as Moving, Exchange, Holder, HolderKind, PLAYER, Supply},
        stack::UniqueNumber,
    },
    progress::{Bench as Place, Deed as Doing, Earnings},
    saved::SavedInventory,
    scripts::reference::{
        Marks as ScriptMarks, ObjectReference, Parts, Things,
        keywords::{KeywordChanges, Labels},
    },
    workbench::{
        Built, Chosen, Rules, Stocked, Workbench,
        places::ShownForms,
        scripts::{self, Tinkering},
    },
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use f4_save::{
    ChangedForm, ChangedReference, Extra, FormNumbers, LongList, Reader, SavedPlugins,
    extra::{ChangedName, NameSource as SavedName},
};
use f4_script::{
    Call, Carried, Class, Handle, Natives, NoScript, Scripted, StackId, Surroundings, Value,
    native::{Complaint, Outcome},
};
use f4_world::{
    Reference, ReferenceKey, References, cells::Cells, events::Event, item::NameSource, places::locations::Locations,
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
const READ: [Tag; 16] = [
    Keyword::TAG,
    Global::TAG,
    Component::TAG,
    MiscItem::TAG,
    Ammo::TAG,
    Ingestible::TAG,
    Perk::TAG,
    FormList::TAG,
    NamingRules::TAG,
    Part::TAG,
    Weapon::TAG,
    Armor::TAG,
    Recipe::TAG,
    AimModel::TAG,
    Zoom::TAG,
    LeveledItem::TAG,
];

/// A record with the numbers that it has in its plugin.
struct Raw {
    tag: Tag,
    id: u32,
    flags: u32,
    version: u16,
    data: Vec<u8>,
}

/// The forms of the owner, as the port and the game have them.
struct Loaded {
    forms: Forms,
    /// The addresses of the forms in the game, by number.
    addresses: HashMap<u32, Object>,
    /// The game's object with all forms, of which it has the recipes and parts.
    all: Object,
    /// Weapons and armor with places for parts.
    with_places: Vec<FormId>,
    /// Weapons, food and the like that a recipe makes, from ingredients that are here.
    made: Vec<FormId>,
}

static LOADED: OnceLock<Loaded> = OnceLock::new();

/// What the stand-ins for functions of the game know.
struct Known {
    /// The forms and the references by number.
    addresses: BTreeMap<u32, Object>,
    /// The keywords of each kind, whose places the game keeps instead of pointers.
    labels: BTreeMap<u32, Vec<Object>>,
    /// The plugin of the record that the game reads or links.
    plugin: Option<&'static Plugin>,
    /// Decides which conditions are true.
    seed: u32,
    /// The level of each place.
    level: u16,
    /// The thing that lies on the workbench, as an item of a list of the game, and what is offered for it.
    item: Object,
    row: Object,
    /// Its extra data for parts, before and with the new part.
    parts: [Object; 2],
    /// Whether there is such a part as a loose one.
    is_loose: bool,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    addresses: BTreeMap::new(),
    labels: BTreeMap::new(),
    plugin: None,
    seed: 0,
    level: 1,
    item: 0,
    row: 0,
    parts: [0; 2],
    is_loose: false,
});

/// What the game does outside of the functions that are compared.
#[derive(Clone, Debug, PartialEq)]
enum Deed {
    /// Somebody gets so many of something, which has this rank as a loose part.
    Added(FormId, FormId, u32, Option<u32>),
    /// Somebody loses so many.
    Removed(FormId, FormId, u32),
    /// The player gets so much experience, as bits.
    Learned(u32),
    /// Something is shown anew.
    Shown(FormId),
    /// Somebody takes something off, or puts the stack at this place on.
    TookOff(FormId),
    PutOn(FormId, u32),
    /// Whether somebody cannot take something off is changed.
    Fixed(FormId, bool),
    /// Scripts are told of a part.
    Told(FormId, FormId),
    /// Something was made from a recipe.
    Crafted(FormId),
    Scrapped,
    /// Something is written into the log of scripts, about this form if it is about one.
    Complained(FormId, String),
}

static DEEDS: Mutex<Vec<Deed>> = Mutex::new(Vec::new());

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn did(deed: Deed) {
    locked(&DEEDS).push(deed);
}

fn take_deeds() -> Vec<Deed> {
    std::mem::take(&mut *locked(&DEEDS))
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

fn find(id: FormId) -> Object {
    locked(&KNOWN).addresses.get(&id.0).copied().unwrap_or(0)
}

fn text_at(text: *const c_char) -> String {
    // SAFETY: the game passes text that ends with a zero.
    unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned()
}

/// Lets a `BSTArray` of the game have these items.
fn write_array<T>(array: Object, items: Vec<T>) {
    write(array, 8, items.len() as u32);
    write(array, 0x10, items.len() as u32);
    write(array, 0, items.leak().as_ptr().expose_provenance());
}

/// Where references have what they are one of, what they have in them, and their extra data.
const BASE: usize = 0xe0;
const INVENTORY: usize = 0xf8;
const EXTRA: usize = 0x100;

mod stand_ins {
    //! What the game calls instead of its own functions.

    use super::*;

    pub extern "win64" fn form_of_number(number: u32) -> Object {
        find(FormId(number))
    }

    pub extern "win64" fn to_running_number(number: &mut u32, _file: usize) {
        /// The numbers of built-in forms.
        const BUILT_IN: u32 = 0x7ff;
        if let Some(plugin) = locked(&KNOWN).plugin.filter(|_| *number > BUILT_IN) {
            *number = plugin.form_id(*number).0;
        }
    }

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

    pub extern "win64" fn is_true(condition: Object, _asked: Object) -> bool {
        let seed = locked(&KNOWN).seed;
        answer(read(condition, 0x18), seed)
    }

    pub extern "win64" fn cost(magic: Object, _caster: Object) -> f32 {
        magic_cost(id_of(magic))
    }

    /// `MemoryManager::Allocate`. The original forgets to write which template a new list of parts is from, so what is in
    /// the memory decides it. Here, that is none.
    pub extern "win64" fn allocate(_: Object, size: usize, _alignment: u32, _is_aligned: bool) -> *mut c_void {
        const LIST_OF_PARTS: usize = 0x28;
        // SAFETY: any size is allowed, and the game gives its memory back to the C library here.
        let new = unsafe { libc::calloc(1, size.max(1)) };
        if size == LIST_OF_PARTS {
            write(new.expose_provenance(), TEMPLATE, u16::MAX);
        }
        new
    }

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn level(_thing: Object) -> u16 {
        locked(&KNOWN).level
    }

    /// `TESObjectREFR::AddInventoryItem`.
    pub extern "win64" fn add(to: Object, object: Object, extra: &Object, count: u32) {
        /// `ExtraDataList::ExtraDataList`, `BGSInventoryList::AddItem`.
        const NEW_EXTRA: usize = 0x1_4008_0750;
        const ADD_TO_LIST: usize = 0x1_401a_b460;
        let rank = if *extra == 0 { 0 } else { extra_of(*extra, PART_RANK) };
        let rank = (rank != 0).then(|| read(rank, 0x18));
        did(Deed::Added(id_of(to), id_of(object), count, rank));
        // Containers have it at once, so it can be taken from there. What the player has is looked at by its address.
        if id_of(to) != PLAYER {
            type NewExtra = unsafe extern "win64" fn(Object) -> Object;
            type Add = unsafe extern "win64" fn(Object, Object, u32, Object, u16);
            // SAFETY: this is called by the game, so it is there. The signatures are those that the tests use too.
            let (new_extra, add) = unsafe {
                (std::mem::transmute::<usize, NewExtra>(NEW_EXTRA), std::mem::transmute::<usize, Add>(ADD_TO_LIST))
            };
            // SAFETY: as above, every container here has a list, and as in the original, each thing has extra data.
            unsafe {
                let extra = if *extra == 0 { new_extra(zeros(0x28)) } else { *extra };
                add(read(to, INVENTORY), object, count, extra, 0);
            }
        }
    }

    /// `TESObjectREFR::RemoveItem`.
    pub extern "win64" fn remove(from: Object, handle: &mut u32, removal: Object) -> Object {
        did(Deed::Removed(id_of(from), id_of(read(removal, 0x20)), read(removal, 0x28)));
        *handle = 0;
        std::ptr::from_mut(handle).expose_provenance()
    }

    /// `Actor::SetEquipStateLocked`, as scripts need it.
    pub extern "win64" fn set_fixed(_who: Object, object: Object, is_fixed: bool) {
        did(Deed::Fixed(id_of(object), is_fixed));
    }

    /// `ActorEquipManager::UnequipObject` and `EquipObject`.
    pub extern "win64" fn take_off(_: Object, who: Object, what: &Object) -> bool {
        did(Deed::TookOff(id_of(*what)));
        for stack in stacks_of(who, *what) {
            write(stack, STACK_FLAGS, read::<u16>(stack, STACK_FLAGS) & !Marks::WORN.bits());
        }
        true
    }

    pub extern "win64" fn put_on(_: Object, who: Object, what: &Object, stack: u32) -> bool {
        did(Deed::PutOn(id_of(*what), stack));
        if let Some(&stack) = stacks_of(who, *what).get(stack as usize) {
            write(stack, STACK_FLAGS, read::<u16>(stack, STACK_FLAGS) | 1);
        }
        true
    }

    pub extern "win64" fn learn(_player: Object, points: f32) {
        did(Deed::Learned(points.to_bits()));
    }

    pub extern "win64" fn show(thing: Object) {
        did(Deed::Shown(id_of(thing)));
    }

    pub extern "win64" fn tell(object: Object, part: Object) {
        did(Deed::Told(id_of(object), id_of(part)));
    }

    pub extern "win64" fn crafted(_bench: Object, recipe: Object) {
        did(Deed::Crafted(id_of(recipe)));
    }

    pub extern "win64" fn scrapped() {
        did(Deed::Scrapped);
    }

    /// `GameScript::LogFormError`.
    pub extern "win64" fn complain_about(form: Object, text: *const c_char) {
        did(Deed::Complained(id_of(form), text_at(text)));
    }

    /// `PostErrorToLogger` of the machine for scripts.
    pub extern "win64" fn complain(_machine: Object, text: *const c_char) {
        did(Deed::Complained(FormId(0), text_at(text)));
    }

    /// `PostError` of the machine, which gets an object with the text.
    pub extern "win64" fn complain_with(_machine: Object, message: Object) {
        did(Deed::Complained(FormId(0), text_at(read(message, 8))));
    }

    pub extern "win64" fn item() -> Object {
        locked(&KNOWN).item
    }

    pub extern "win64" fn object() -> Object {
        read(item(), 0)
    }

    pub extern "win64" fn row() -> Object {
        locked(&KNOWN).row
    }

    pub extern "win64" fn parts_before() -> Object {
        locked(&KNOWN).parts[0]
    }

    pub extern "win64" fn parts_after() -> Object {
        locked(&KNOWN).parts[1]
    }

    /// `Value::ObjectInterface::GetMember` of Scaleform, as the list of parts in the menu would answer.
    pub extern "win64" fn member(_: Object, _: Object, name: *const c_char, value: Object) -> bool {
        const NUMBER: u32 = 3;
        let rank = || u32::from(read::<u8>(row(), ROW_RANK));
        let answer = match &*text_at(name) {
            "entryList" | "autoBuild" => 0,
            "selectedIndex" => 0,
            "rank" => rank(),
            "looseModRank" if locked(&KNOWN).is_loose => rank(),
            "looseModRank" => return false,
            other => panic!("the game asks for {other}"),
        };
        write(value, 8, NUMBER);
        write(value, 0x10, answer);
        true
    }

    /// `GetElement`, and `Invoke`, which is asked whether there is such a part as a loose one.
    pub extern "win64" fn element() -> bool {
        true
    }

    pub extern "win64" fn invoke(_: Object, _: Object, result: Object, name: *const c_char) -> bool {
        match &*text_at(name) {
            "GetCurrentModAttachable" => write(result, 0x10, locked(&KNOWN).is_loose),
            "RefreshList" | "UpdateButtons" => {}
            other => panic!("the game calls {other}"),
        }
        true
    }
}

/// What magic costs in these tests, as how strong it is is not part of them.
fn magic_cost(id: FormId) -> f32 {
    (id.0 % 97) as f32 * 0.75
}

fn answer(function: u16, seed: u32) -> bool {
    seed != NOTHING_IS_TRUE && (u32::from(function) ^ seed).wrapping_mul(0x9e37_79b1) >> 29 != 0
}

/// The seed with which no condition is true.
const NOTHING_IS_TRUE: u32 = u32::MAX;

fn judge(condition: &Condition) -> bool {
    let seed = locked(&KNOWN).seed;
    answer(condition.function, seed)
}

/// Where a row of the menu has the rank of the part, and a stack its marks.
const ROW_RANK: usize = 0x30;
const STACK_FLAGS: usize = 0x24;
/// Where extra data for parts has its template.
const TEMPLATE: usize = 0x20;
/// Kinds of extra data.
const PARTS: u8 = 0x35;
const NAME: u8 = 0x99;
const PART_RANK: u8 = 0xc9;
const HEALTH: u8 = 0x25;
const FAVORITE: u8 = 0x49;
const UNIQUE: u8 = 0x9f;

/// The machine for scripts, of which only the functions for errors are called.
fn machine() -> Object {
    static FUNCTIONS: [extern "win64" fn(Object, Object); 0x50] = [stand_ins::complain_with; 0x50];
    static MACHINE: OnceLock<Object> = OnceLock::new();
    *MACHINE.get_or_init(|| {
        let machine = zeros(0x10);
        write(machine, 0, FUNCTIONS.as_ptr().expose_provenance());
        machine
    })
}

/// A new reference of the game.
fn make_reference(game: &Game, id: FormId, base: FormId, is_actor: bool) -> Object {
    const KIND: usize = 0x1a;
    const SIZE: usize = 0x1000;
    /// Where the functions are that take things away, and that change whether somebody can take something off.
    const REMOVE: usize = 0x368 / 8;
    const SET_FIXED: usize = 0x390 / 8;
    let functions = vec![stand_ins::nothing as *const c_void as usize; 0x200].leak();
    functions[REMOVE] = stand_ins::remove as *const c_void as usize;
    functions[SET_FIXED] = stand_ins::set_fixed as *const c_void as usize;
    let reference = zeros(SIZE);
    write(reference, 0, functions.as_ptr().expose_provenance());
    write(reference, 0x14, id.0);
    write(reference, KIND, if is_actor { 0x41_u8 } else { 0x40 });
    write(reference, 0x28, 1_u32);
    write(reference, BASE, find(base));
    write(reference, EXTRA, make_list(game));
    locked(&KNOWN).addresses.insert(id.0, reference);
    reference
}

/// An empty list of extra data of the game.
fn make_list(game: &Game) -> Object {
    call!(game, 0x1_4008_0750, fn(Object) -> Object, zeros(0x28))
}

/// An empty list of things of the game.
fn make_inventory(game: &Game) -> Object {
    const NO_OWNER: u32 = 0;
    call!(game, 0x1_401a_b0e0, fn(Object, Object, &u32) -> Object, zeros(0x80), 0, &NO_OWNER)
}

/// The game with all forms, and without what does not matter for parts.
fn with_forms(action: impl FnOnce(&Loaded, &Game)) {
    let functions: [(usize, *const c_void); 42] = [
        // `TESForm::GetFormByNumericID` and `AddCompileIndex`.
        (0x1_4015_2c90, stand_ins::form_of_number as *const c_void),
        (0x1_4015_49f0, stand_ins::to_running_number as *const c_void),
        // `TESFile::GetIndexFile` and `AdjustFormIDFileIndex`.
        (0x1_4012_f980, stand_ins::nothing as *const c_void),
        (0x1_4013_1fa0, stand_ins::to_number_of_file as *const c_void),
        // `BGSKeyword::GetIndexForTypedKeyword` and `GetTypedKeywordByIndex`.
        (0x1_4056_8ff0, stand_ins::place_of_label as *const c_void),
        (0x1_4056_9070, stand_ins::label_at as *const c_void),
        // `TESConditionItem::IsTrue`, and `ExtraDataList::HasQuestObjectAlias`.
        (0x1_4072_c530, stand_ins::is_true as *const c_void),
        (0x1_4009_89a0, stand_ins::nothing as *const c_void),
        // `TESObjectREFR::GetCalcLevel` and `AddInventoryItem`.
        (0x1_403f_dc40, stand_ins::level as *const c_void),
        (0x1_403f_bb00, stand_ins::add as *const c_void),
        // `ActorEquipManager::UnequipObject` and `EquipObject`.
        (0x1_40e1_c0b0, stand_ins::take_off as *const c_void),
        (0x1_40e1_bcd0, stand_ins::put_on as *const c_void),
        // `ModelLoader::IsReferenceQueued`, and what scripts call to show something anew.
        (0x1_400e_4680, stand_ins::nothing as *const c_void),
        (0x1_4140_d830, stand_ins::show as *const c_void),
        // `LogFormError` and `PostErrorToLogger`.
        (0x1_4135_9110, stand_ins::complain_about as *const c_void),
        (0x1_4139_4200, stand_ins::complain as *const c_void),
        // `Actor::RewardExperience`, `SendOnPlayerModArmorWeapon`, `NotifyOfItemCrafted` and `SendItemScrappedEvent`.
        (0x1_40db_90f0, stand_ins::learn as *const c_void),
        (0x1_4043_87f0, stand_ins::tell as *const c_void),
        (0x1_40e9_6250, stand_ins::crafted as *const c_void),
        (0x1_401f_9060, stand_ins::scrapped as *const c_void),
        // `BGSInventoryInterface::RequestInventoryItem` and `GetObject`.
        (0x1_401a_3650, stand_ins::item as *const c_void),
        (0x1_401a_3740, stand_ins::object as *const c_void),
        // What tells menus that inventories changed: `BGSInventoryInterface::RemoveAllAgents` and `HandleItemRemoval`.
        (0x1_401a_3f70, stand_ins::nothing as *const c_void),
        (0x1_401a_4050, stand_ins::nothing as *const c_void),
        // What tells menus that favorites changed.
        (0x1_401a_4fd0, stand_ins::nothing as *const c_void),
        // `MagicItem::GetCost`.
        (0x1_4007_8da0, stand_ins::cost as *const c_void),
        (0x1_41b0_efd0, stand_ins::allocate as *const c_void),
        // `GetMember`, `GetElement`, `Invoke` and `ObjectRelease` of Scaleform.
        (0x1_420a_8060, stand_ins::member as *const c_void),
        (0x1_420a_5b50, stand_ins::element as *const c_void),
        (0x1_420b_1d20, stand_ins::invoke as *const c_void),
        (0x1_420b_9c80, stand_ins::nothing as *const c_void),
        // `ExamineMenu::GetSelectedIndex` and `GetCurrentModSelected`.
        (0x1_40b1_b280, stand_ins::nothing as *const c_void),
        (0x1_40b2_0fe0, stand_ins::nothing as *const c_void),
        // What menus show or play: components, sounds, lists, lessons, and messages about inventories.
        (0x1_40be_b060, stand_ins::nothing as *const c_void),
        (0x1_40be_b0d0, stand_ins::nothing as *const c_void),
        (0x1_40be_c230, stand_ins::nothing as *const c_void),
        (0x1_40be_b430, stand_ins::nothing as *const c_void),
        (0x1_40b1_95d0, stand_ins::nothing as *const c_void),
        (0x1_40b1_4510, stand_ins::nothing as *const c_void),
        (0x1_40b2_e100, stand_ins::nothing as *const c_void),
        (0x1_40ec_2130, stand_ins::nothing as *const c_void),
        (0x1_40ec_2180, stand_ins::nothing as *const c_void),
    ];
    let mut game = game();
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: as above, `UIUtils::PlayMenuSound`.
    unsafe { game.replace(0x1_412b_e320, stand_ins::nothing as *const c_void) };
    let loaded = LOADED.get_or_init(|| Loaded::new(&game));
    // New forms have no number. The game would look for a free one in a list that is not there.
    const HAS_NO_NUMBER: usize = 0x6fa;
    let has_no_number = game.thread_local::<bool>(HAS_NO_NUMBER);
    // SAFETY: a byte that is the thread's own.
    unsafe { *has_no_number = true };
    /// Where the game has the object with all forms, and the player.
    const ALL_FORMS: usize = 0x1_458c_f080;
    const THE_PLAYER: usize = 0x1_45aa_4388;
    let player = make_reference(&game, PLAYER, FormId(0), true);
    // SAFETY: the game has pointers there, and the objects have what the functions here read of them.
    unsafe {
        *game.global::<Object>(ALL_FORMS) = loaded.all;
        *game.global::<Object>(THE_PLAYER) = player;
    }
    take_deeds();
    action(loaded, &game);
    // SAFETY: as above. Nobody else has such an object.
    unsafe {
        *game.global::<Object>(ALL_FORMS) = 0;
        *game.global::<Object>(THE_PLAYER) = 0;
        *has_no_number = false;
    }
}

impl Loaded {
    fn new(game: &Game) -> Self {
        /// The function that links a form, and the places of the arrays of recipes and parts among all forms.
        const LINK_FORM: usize = 0x1_4015_2bc0;
        const RECIPES: usize = 0xdd0;
        const ALL_PARTS: usize = 0xde8;
        const ALL_FORMS_SIZE: usize = 0x1020;

        // The list of default objects is made when it is first asked for, which does not work later.
        let objects = call!(game, 0x1_4006_b2a0, fn() -> Object);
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
        // The game looks for keywords while it reads others.
        order.sort_by_key(|id| last[id].1.tag != Keyword::TAG);
        order.retain(|id| READ.contains(&last[id].1.tag));
        for id in &order {
            let (plugin, record) = last[id];
            locked(&KNOWN).plugin = Some(plugin);
            let form = game.load_form_with(record.tag, record.flags, record.version, &record.data).address;
            const IS_TEMPORARY: u32 = 0x4000;
            write(form, 0x14, id.0);
            write(form, 0x10, read::<u32>(form, 0x10) & !IS_TEMPORARY);
            let mut known = locked(&KNOWN);
            known.addresses.insert(id.0, form);
            if let Some(keyword) = forms.keywords.get(*id) {
                known.labels.entry(keyword.data.kind as u32).or_default().push(form);
            }
        }
        for id in &order {
            let (plugin, _) = last[id];
            locked(&KNOWN).plugin = Some(plugin);
            let form = find(*id);
            // SAFETY: the signature is that of the original, and the form was made by the game.
            game.with_actor_values(|| unsafe {
                game.function::<unsafe extern "win64" fn(Object)>(LINK_FORM)(form);
            });
        }
        locked(&KNOWN).plugin = None;
        let all = zeros(ALL_FORMS_SIZE);
        write_array(all + RECIPES, forms.recipes.iter().map(|form| find(form.id)).collect::<Vec<_>>());
        write_array(all + ALL_PARTS, forms.parts.iter().map(|form| find(form.id)).collect::<Vec<_>>());
        let addresses = locked(&KNOWN).addresses.iter().map(|(&id, &form)| (id, form)).collect();

        // The default objects that the rules are about.
        let (bench, shown) = (BenchForms::find(&forms), ShownForms::find(&forms));
        /// Where the list of them has the label of parts that stand for none.
        const NO_PART_PLACE: usize = 0xb18;
        assert_eq!(bench.no_part.unwrap().id.0, NO_PART);
        write(objects, NO_PART_PLACE, find(FormId(NO_PART)));
        for (place, id) in
            [(0x1_458e_3018, bench.skill_labels.unwrap().id), (0x1_458e_3050, bench.skill_ranks.unwrap().id)]
        {
            // SAFETY: the game has a pointer to a form there.
            unsafe { *game.global::<Object>(place) = find(id) };
        }
        let weapons = forms.weapons.iter().map(|form| (form.id, &form.data.equipment));
        let armor = forms.armor.iter().map(|form| (form.id, &form.data.equipment));
        let with_places = weapons.chain(armor).filter(|(_, equipment)| !equipment.attach_points.is_empty());
        let with_places = with_places.map(|(id, _)| id).collect();
        let can_be_made = |recipe: &&Form<Recipe>| {
            let ingredients = recipe.data.ingredients.iter().map(|(ingredient, _)| ingredient.id);
            ingredients.chain(recipe.data.product.map(|product| product.id)).all(|id| last.contains_key(&id))
        };
        let products = forms.recipes.iter().filter(can_be_made).filter_map(|recipe| Some(recipe.data.product?.id));
        let is_carried = |id: &FormId| forms.ingestibles.get(*id).is_some() || forms.weapons.get(*id).is_some();
        let made = products.filter(is_carried).collect();
        let new = Self { forms, addresses, all, with_places, made };
        new.set_shown(game, &shown);
        new
    }

    fn address(&self, id: FormId) -> Object {
        *self.addresses.get(&id.0).unwrap_or_else(|| panic!("the game has no form {id}"))
    }

    fn catalog(&self) -> Catalog<'_> {
        Catalog::new(&self.forms, BenchForms::find(&self.forms))
    }

    /// Tells the game the list with the order of places.
    fn set_shown(&self, game: &Game, shown: &ShownForms) {
        const PLACES: usize = 0x1_459d_de80;
        // SAFETY: the game has a pointer to a form there.
        unsafe { *game.global::<Object>(PLACES) = find(shown.places.unwrap().id) };
    }

    fn with_assembler<R>(&self, game: &Game, action: impl FnOnce(&Assembler<'_>) -> R) -> R {
        let forms = &self.forms;
        let globals = |global: Link<Global>| forms.get(global).map(|global| global.data.value);
        let draw = Draw {
            forms,
            added: &AddedEntries::default(),
            globals: &globals,
            settings: game.settings(0),
            special_keyword: None,
            player_level: 1,
            is_limited_to_player: false,
            levels: Levels::default(),
        };
        action(&Assembler { draw: &draw, settings: PartSettings::default() })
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

fn field(tag: Tag, data: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(data.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(data.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], data].concat();
    };
    [&tag.0[..], &size.to_le_bytes(), data].concat()
}

/// A text in place of the number of one. Some are empty, and in rules for names, some stand for the name of the thing.
fn made_up_text(number: &[u8], is_rule: bool) -> Vec<u8> {
    const WORDS: [&str; 6] = ["Grip", "grip", "Steel", "Oil", "", "Long Barrel"];
    let number = number.iter().fold(7_u32, |sum, byte| sum.wrapping_mul(31) + u32::from(*byte));
    let word = WORDS[number as usize % WORDS.len()];
    match word {
        "" if is_rule => b"*\0".to_vec(),
        "" => vec![0],
        word => format!("{word} {}\0", number / 6 % 40).into_bytes(),
    }
}

/// The label of parts that stand for none.
const NO_PART: u32 = 0x5_e10b;

/// The official plugins of the owner in their order, with the records of each that are read here.
fn records() -> (Vec<Plugin>, Vec<Vec<Raw>>) {
    /// The types of which only the port needs to know.
    const OURS: [Tag; 2] = [DefaultObject::TAG, DefaultObjects::TAG];

    fn read(items: Items<'_>, records: &mut Vec<Raw>) {
        /// The flags of a record that only changes a part of a form, and of a packed one, which ours are not.
        const PARTIAL: u32 = 0x4000;
        const IS_PACKED: u32 = 0x4_0000;
        for item in items {
            match item.unwrap() {
                PluginItem::Group(group) => read(group.items, records),
                PluginItem::Record(record)
                    if record.flags & PARTIAL != 0 || ![&READ[..], &OURS].concat().contains(&record.tag) => {}
                PluginItem::Record(record) => {
                    // Scripts need a machine, and the texts are in files that this test does without.
                    let data = record.data().unwrap();
                    let parts = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
                    let data = parts.flat_map(|part| match &part.tag.0 {
                        b"FULL" => field(part.tag, &made_up_text(part.data, false)),
                        b"WNAM" if record.tag == NamingRules::TAG => field(part.tag, &made_up_text(part.data, true)),
                        _ => field(part.tag, part.data),
                    });
                    let (tag, id, flags) = (record.tag, record.id, record.flags & !IS_PACKED);
                    let mut data: Vec<u8> = data.collect();
                    // Few parts stand for none, and where one does, there are others. So some more do here.
                    if tag == Part::TAG && id % 3 == 0 {
                        data.extend(field(Tag(*b"FNAM"), &NO_PART.to_le_bytes()));
                    }
                    records.push(Raw { tag, id, flags, version: record.version, data });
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
    let plugins: Vec<_> = order.plugins().iter().map(without_header).collect();
    assert!(plugins.iter().all(|plugin| matches!(plugin.slot, Slot::Normal(_))));
    let records = plugins.iter().map(|plugin| {
        let mut records = Vec::new();
        read(plugin::read(&contents[&plugin.name]).unwrap().1, &mut records);
        records
    });
    let records = records.collect();
    (plugins, records)
}

/// The first extra data of a kind in a list of the game, or 0.
fn extra_of(list: Object, kind: u8) -> Object {
    let mut next: Object = read(list, 8);
    while next != 0 && read::<u8>(next, 0x12) != kind {
        next = read(next, 8);
    }
    next
}

/// The stacks of an item in a list of the game.
fn stacks_in(item: Object) -> Vec<Object> {
    let there = |stack: Object| (stack != 0).then_some(stack);
    std::iter::successors(there(read(item, 8)), |&stack| there(read(stack, 0x10))).collect()
}

/// The items in a list of the game.
fn items_in(list: Object) -> Vec<Object> {
    let items: Object = read(list, 0x58);
    (0..read::<u32>(list, 0x68) as usize).map(|place| items + place * 16).collect()
}

/// The stacks of a kind that somebody in the game has.
fn stacks_of(who: Object, object: Object) -> Vec<Object> {
    let items = items_in(read(who, INVENTORY));
    items.into_iter().find(|&item| read::<Object>(item, 0) == object).map_or(Vec::new(), stacks_in)
}

/// What matters here about a thing: how good it is as a loose part, how much of its health is left, its name and whether somebody wrote it, whether it is
/// a favorite, its number for scripts, its template, and its parts.
#[derive(Clone, Debug, Default, PartialEq)]
struct Traits {
    part_rank: Option<u32>,
    health: Option<f32>,
    name: Option<(String, bool)>,
    favorite: Option<i8>,
    unique: Option<u16>,
    parts: Option<(Option<u16>, Vec<Attached>)>,
}

impl Traits {
    /// Those of a list of extra data of the game.
    fn there(game: &Game, list: Object) -> Self {
        let find = |kind| Some(extra_of(list, kind)).filter(|&extra| extra != 0);
        let name = find(NAME).map(|extra| {
            // `BSFixedStringCS::QString`.
            let text = call!(game, 0x1_41b4_2900, fn(Object) -> *const c_char, extra + 0x18);
            (text_at(text), read::<u16>(extra, 0x10) & 1 != 0)
        });
        let parts = find(PARTS).map(|extra| {
            let template = Some(read::<u16>(extra, 0x20)).filter(|&template| template != u16::MAX);
            let values: Object = read(extra, 0x18);
            let size = if values == 0 || read::<Object>(values, 0) == 0 {
                0
            } else {
                read::<u32>(read(values, 0), read::<u32>(values, 8) as usize)
            };
            let part = |place| {
                let part = read::<Object>(values, 0) + place * 8;
                let [index, rank, is_disabled] = read::<[u8; 3]>(part, 4);
                Attached { part: Link::new(FormId(read(part, 0))), index, rank, is_disabled: is_disabled != 0 }
            };
            (template, (0..(size & 0xff_ffff) as usize / 8).map(part).collect())
        });
        Self {
            part_rank: find(PART_RANK).map(|extra| read(extra, 0x18)),
            health: find(HEALTH).map(|extra| read(extra, 0x18)),
            name,
            favorite: find(FAVORITE).map(|extra| read(extra, 0x18)),
            unique: find(UNIQUE).map(|extra| read(extra, 0x18)),
            parts,
        }
    }

    fn of_particulars(particulars: &Particulars) -> Self {
        let name = particulars.item.name.as_ref().map(|name| match &name.source {
            NameSource::Written(name) => (name.clone(), true),
            NameSource::OfParts(name) => (name.clone(), false),
            other => panic!("nobody gave such a name: {other:?}"),
        });
        Self {
            part_rank: particulars.part_rank,
            health: particulars.item.health(),
            name,
            favorite: particulars.item.favorite_key,
            unique: particulars.unique.map(|unique| unique.number),
            parts: particulars.assembly.as_ref().map(|assembly| (assembly.template, assembly.parts.clone())),
        }
    }

    fn here(references: &References, key: ReferenceKey) -> Self {
        let extra = &references.extra;
        let particulars = Particulars {
            item: extra.items.get(key).cloned().unwrap_or_default(),
            assembly: extra.assemblies.get(key).cloned(),
            part_rank: extra.part_ranks.get(key).copied(),
            ..Particulars::default()
        };
        Self::of_particulars(&particulars)
    }
}

/// The extra data of the game for parts.
fn make_parts(game: &Game, assembly: &Assembly) -> Object {
    let extra = call!(game, 0x1_4004_2480, fn(Object) -> Object, zeros(0x28));
    for &Attached { part, index, rank, .. } in &assembly.parts {
        call!(game, 0x1_4003_bf70, fn(Object, Object, u8, u8, bool), extra, find(part.id), index, rank, false);
    }
    write(extra, TEMPLATE, assembly.template.unwrap_or(u16::MAX));
    extra
}

/// A new list of extra data of the game that says the same about a thing.
fn make_extra(game: &Game, object: FormId, particulars: &Particulars) -> Object {
    let list = make_list(game);
    if let Some(rank) = particulars.part_rank {
        call!(game, 0x1_4008_9630, fn(Object, u32), list, rank);
    }
    if let Some(health) = particulars.item.health() {
        // `ExtraDataList::SetHealthPerc`.
        call!(game, 0x1_4008_6ec0, fn(Object, f32), list, health);
    }
    if let Some(NameSource::Written(name)) = particulars.item.name.as_ref().map(|name| &name.source) {
        // `ExtraDataList::SetOverrideName`, which makes it one that somebody wrote.
        let name = [name.as_bytes(), &[0]].concat();
        call!(game, 0x1_4008_9440, fn(Object, *const u8), list, name.as_ptr());
        let name = extra_of(list, NAME);
        write(name, 0x10, read::<u16>(name, 0x10) | 1);
    }
    if let Some(key) = particulars.item.favorite_key {
        call!(game, 0x1_4008_a5e0, fn(Object, i8), list, key);
    }
    if let Some(UniqueNumber { number, container }) = particulars.unique {
        call!(game, 0x1_4009_7c70, fn(Object, u16, u32), list, number, container.0);
    }
    if let Some(assembly) = &particulars.assembly {
        call!(game, 0x1_4004_2fa0, fn(Object, Object) -> Object, list, make_parts(game, assembly));
        // `ExtraDataList::CreateInstanceData`, which names it too.
        call!(game, 0x1_4008_a260, fn(Object, Object, bool) -> Object, list, find(object), true);
    }
    list
}

/// How many rounds a test has that is slow: fewer, unless `F4_ALL_ROUNDS` is set.
fn rounds(few: u32, all: u32) -> u32 {
    if env::var_os("F4_ALL_ROUNDS").is_some() { all } else { few }
}

fn pick<T: Copy>(from: &[T], random: &mut Random) -> T {
    from[random.below(from.len() as u32) as usize]
}

/// Some parts that an object can have, which a template could have brought or not.
fn some_assembly(object: FormId, random: &mut Random, loaded: &Loaded) -> Assembly {
    let forms = &loaded.forms;
    let buildable = Buildable::find(forms, object).unwrap();
    let mut assembly = Assembly::default();
    if !buildable.templates.is_empty() && random.below(3) == 0 {
        assembly.template = Some(random.below(buildable.templates.len() as u32) as u16);
    }
    for _ in 0..random.below(5) {
        if let Some(part) = fitting_part(object, &assembly, random, loaded) {
            let rank = 1 + random.below(3) as u8;
            assembly.attach(Attached { part, index: 0, rank, is_disabled: false }, buildable, forms);
        }
    }
    assembly
}

fn fitting_part(object: FormId, assembly: &Assembly, random: &mut Random, loaded: &Loaded) -> Option<Link<Part>> {
    let forms = &loaded.forms;
    let particulars = Particulars { assembly: Some(assembly.clone()), ..Particulars::default() };
    let labels = f4_gameplay::inventory::worth::Carried::find(forms, object)?;
    let labels = labels.labels(particulars.assembly.as_ref(), forms).into_owned();
    let buildable = Buildable::find(forms, object)?;
    let fits = |part: &&Form<Part>| assembly.can_have(&part.data, buildable, &labels, forms);
    let fitting: Vec<_> = forms.parts.iter().filter(fits).map(|part| Link::new(part.id)).collect();
    (!fitting.is_empty()).then(|| pick(&fitting, random))
}

/// What comes into the world gets the same parts with the same dice, the same name, and is as good.
#[test]
#[ignore = "needs the game's executable and files"]
fn things_come_into_the_world_with_the_same_parts() {
    /// The function that notes a change, among those of a reference, and where the test keeps what was noted.
    const ADD_CHANGE: usize = 0x68 / 8;
    const NOTED: usize = 0xf00;
    extern "win64" fn add_change(thing: Object, changes: u32) {
        write(thing, NOTED, read::<u32>(thing, NOTED) | changes);
    }

    with_forms(|loaded, game| {
        let forms = &loaded.forms;
        let equipment = forms.weapons.iter().map(|form| form.id).chain(forms.armor.iter().map(|form| form.id));
        let loose = forms.parts.iter().filter_map(|part| Some(part.data.loose_item?.id));
        let loose = loose.filter(|&item| forms.misc_items.get(item).is_some());
        let (equipment, loose): (Vec<_>, Vec<_>) = (equipment.collect(), loose.collect());
        let random = &mut Random::new(1);
        let (mut assembled, mut named, mut ranked) = (0, 0, 0);
        for round in 0..6000 {
            let object = if random.below(4) == 0 { pick(&loose, random) } else { pick(&equipment, random) };
            let level = pick(&[0, 1, 4, 12, 30, 80, 40_000], random);
            locked(&KNOWN).level = level;
            let theirs = make_reference(game, FormId(0xff00_0800), object, false);
            write(read::<Object>(theirs, 0), ADD_CHANGE * 8, add_change as *const c_void as usize);
            let mut references = References::default();
            let mut reference = Reference::object(FormId(0xff00_0800));
            reference.base = Some(Link::new(object));
            let key = references.add(reference).unwrap();

            // Without conditions for most, as if a cell was loaded, or as from a leveled list.
            let conditions = Conditions { level: pick(&[0, 0, 5, 40], random), ..Conditions::default() };
            let filter = zeros(0x40);
            write(filter, 0, conditions.level);
            let ours = &mut game.random(round);
            let is_default = conditions.level == 0;
            let filter = if is_default { 0 } else { filter };
            let got = call!(game, 0x1_4005_1700, fn(Object, Object, bool) -> bool, theirs, filter, is_default);
            call!(game, 0x1_4048_04a0, fn(Object), theirs);
            loaded.with_assembler(game, |assembler| {
                assert_eq!(references.assemble(key, &conditions, assembler, ours), got, "{object}");
                references.rank_loose_part(key, level, assembler, ours);
            });
            let traits = Traits::there(game, read(theirs, EXTRA));
            assert_eq!(Traits::here(&references, key), traits, "{object} at {level} with {conditions:?}");
            assert_eq!(references.get(key).unwrap().changes.bits(), read::<u32>(theirs, NOTED));
            assembled += usize::from(traits.parts.is_some());
            named += usize::from(traits.name.is_some());
            ranked += usize::from(traits.part_rank.is_some_and(|rank| rank > 1));
        }
        println!("{assembled} have parts, {named} a name from them, and {ranked} are good loose parts");
        assert!(assembled > 1500 && named > 300 && ranked > 300);
    });
}

/// Dice that take the same from every leveled list.
struct Given<'a> {
    dice: Dice<'a>,
    object: FormId,
    count: i32,
    level: u32,
}

impl Supply for Given<'_> {
    fn assemble(&mut self, object: FormId, conditions: Option<&Conditions>) -> Option<Assembly> {
        self.dice.assemble(object, conditions)
    }

    fn draw(&mut self, _: FormId, _: u16, _: u16) -> Vec<Taken<'_>> {
        vec![Taken {
            form: self.object,
            title: None,
            count: self.count,
            ownership: Ownership { owner: None, condition: 0, health: 1.0 },
            conditions: Conditions { level: self.level, ..Conditions::default() },
        }]
    }

    fn rank(&mut self, part: &Form<Part>, level: u32) -> u8 {
        self.dice.rank(part, level)
    }
}

/// Loose parts that somebody gets from a leveled list are as good, by `AddCalcedObjectToInventoryFunctor`.
#[test]
#[ignore = "needs the game's executable and files"]
fn lists_give_the_same_loose_parts() {
    /// Where what comes from a list has how many, how whole and for which level, and its size.
    const COUNT: usize = 0x10;
    const HEALTH_OF_RESULT: usize = 0x28;
    const LEVEL: usize = 0x30;
    const SIZE: usize = 0x58;
    with_forms(|loaded, game| {
        let forms = &loaded.forms;
        let loose = forms.parts.iter().filter_map(|part| Some(part.data.loose_item?.id));
        let loose: Vec<_> = loose.filter(|&item| forms.misc_items.get(item).is_some()).collect();
        let junk: Vec<_> = forms.misc_items.iter().map(|item| item.id).take(20).collect();
        let random = &mut Random::new(7);
        let mut ranks = [0; 5];
        for round in 0..1000 {
            let things = if random.below(10) == 0 { &junk } else { &loose };
            let (object, count) = (pick(things, random), 1 + random.below(3) as i32);
            let level = pick(&[0, 1, 4, 12, 30, 80], random);
            let who = make_reference(game, OWNER, FormId(0), true);
            write(who, INVENTORY, make_inventory(game));
            let drawn = zeros(SIZE);
            write(drawn, 0, find(object));
            write(drawn, COUNT, count);
            write(drawn, HEALTH_OF_RESULT, 1.0_f32);
            write(drawn, LEVEL, level);
            let ours = &mut game.random(round);
            let adding = [who, 0, 0];
            call!(game, 0x1_4042_79d0, fn(&[Object; 3], Object) -> u32, &adding, drawn);

            let mut inventory = Inventory::default();
            let holder = Holder { id: OWNER, base: OWNER, kind: HolderKind::Living, owner: None, level: 1 };
            loaded.with_assembler(game, |&assembler| {
                let mut supply = Given { dice: Dice { assembler, random: ours }, object, count, level };
                let exchange = &mut Exchange { forms, supply: &mut supply, events: &mut Vec::new() };
                inventory.receive_drawn(&holder, FormId(1), exchange);
            });
            let stack = &inventory.get(object).unwrap().stacks()[0];
            let (rank, count) = (stack.particulars.part_rank, stack.count);
            assert_eq!(take_deeds(), [Deed::Added(OWNER, object, count, rank)], "round {round}");
            ranks[rank.unwrap_or(0) as usize] += 1;
        }
        println!("{ranks:?} of each rank, beginning with none");
        assert!(ranks.iter().all(|&count| count > 15));
    });
}

/// The port's side for scripts.
struct World<'a> {
    forms: &'a Forms,
    references: References,
    cells: Cells,
    locations: Locations,
    marks: ScriptMarks,
    inventory: Inventory,
    deeds: Vec<Deed>,
}

/// Who carries things, and something in the world.
const OWNER: FormId = FormId(0xff00_0900);
const THING: FormId = FormId(0xff00_0901);

impl<'a> World<'a> {
    /// Somebody with these things, and one of `base` beside them.
    fn new(inventory: Inventory, base: FormId, forms: &'a Forms) -> (Self, ReferenceKey) {
        let mut references = References::default();
        let mut reference = Reference::object(THING);
        reference.base = Some(Link::new(base));
        let key = references.add(reference).unwrap();
        let (cells, locations, marks) = (Cells::default(), Locations::default(), ScriptMarks::default());
        (Self { forms, references, cells, locations, marks, inventory, deeds: Vec::new() }, key)
    }
}

impl Surroundings for World<'static> {
    fn script(&mut self, _: Name) -> Result<Script, NoScript> {
        Err(NoScript::Missing)
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        match handle {
            Some(Handle::Form(form)) => form.0.to_string(),
            other => panic!("nobody asks about {other:?}"),
        }
    }

    fn is_kind(&self, _: Handle, _: Name) -> Option<bool> {
        Some(true)
    }
}

impl Things for World<'static> {
    fn forms(&self) -> &Forms {
        self.forms
    }

    fn references(&self) -> &References {
        &self.references
    }

    fn cells(&self) -> &Cells {
        &self.cells
    }

    fn marks(&self) -> &ScriptMarks {
        &self.marks
    }

    fn parts(&mut self) -> Parts<'_> {
        let Self { forms, references, cells, locations, marks, .. } = self;
        Parts { forms, references, cells, locations, marks }
    }
}

impl Labels for World<'static> {
    fn has_own_keyword(&self, _: ReferenceKey, _: Link<Keyword>) -> bool {
        unreachable!("no function here asks this")
    }

    fn item_has_own_keyword(&self, _: Carried, _: Link<Keyword>) -> bool {
        unreachable!("no function here asks this")
    }

    fn chosen_base(&self, _: ReferenceKey) -> Option<FormId> {
        unreachable!("no function here asks this")
    }

    fn inventory(&self, owner: FormId) -> Option<&Inventory> {
        (owner == OWNER).then_some(&self.inventory)
    }

    fn item_keywords(&self, _: Carried) -> Option<&KeywordChanges> {
        unreachable!("no function here asks this")
    }

    fn change_item(&mut self, _: Carried, _: impl FnOnce(&mut Particulars, &mut KeywordChanges)) {
        unreachable!("no function here asks this")
    }

    fn forms_in(&self, _: Link<FormList>) -> Vec<FormId> {
        unreachable!("no function here asks this")
    }

    fn choose_animations_again(&mut self, _: ReferenceKey) {
        unreachable!("no function here asks this")
    }
}

impl Tinkering for World<'static> {
    fn inventory_to_change(&mut self, owner: FormId) -> Option<(&mut Inventory, &Forms)> {
        (owner == OWNER).then_some((&mut self.inventory, self.forms))
    }

    fn wear_anew(&mut self, owner: FormId, object: FormId, is_fixed: bool) {
        assert_eq!(owner, OWNER);
        // What the original does where this is called: it lets them take it off first if they cannot.
        self.deeds.extend(is_fixed.then_some(Deed::Fixed(object, false)));
        self.deeds.extend([Deed::TookOff(object), Deed::PutOn(object, 0)]);
        self.deeds.extend(is_fixed.then_some(Deed::Fixed(object, true)));
    }

    fn show_anew(&mut self, thing: ReferenceKey) {
        self.deeds.push(Deed::Shown(self.references.get(thing).unwrap().id()));
    }
}

/// An inventory as a list of kinds, and of each its stacks with their number, marks and traits.
type Listed = Vec<(FormId, Vec<(u32, u16, Traits)>)>;

fn listed_there(game: &Game, list: Object) -> Listed {
    let stack = |stack: Object| (read(stack, 0x20), read(stack, STACK_FLAGS), Traits::there(game, read(stack, 0x18)));
    let item = |item: Object| (id_of(read(item, 0)), stacks_in(item).into_iter().map(stack).collect());
    items_in(list).into_iter().map(item).collect()
}

fn listed_here(inventory: &Inventory) -> Listed {
    let stack = |stack: &Stack| (stack.count, stack.marks.bits(), Traits::of_particulars(&stack.particulars));
    inventory.held().iter().map(|held| (held.object(), held.stacks().iter().map(stack).collect())).collect()
}

/// An inventory, as the port and the game have it.
struct Both {
    ours: Inventory,
    theirs: Object,
}

impl Both {
    fn new(game: &Game) -> Self {
        Self { ours: Inventory::default(), theirs: make_inventory(game) }
    }

    fn add(&mut self, object: FormId, stack: Stack, loaded: &Loaded, game: &Game) {
        let Stack { count, marks, mut particulars } = stack;
        let extra = make_extra(game, object, &particulars);
        let marks_there = marks.bits();
        call!(
            game,
            0x1_401a_b460,
            fn(Object, Object, u32, Object, u16),
            self.theirs,
            loaded.address(object),
            count,
            extra,
            marks_there
        );
        if let Some(assembly) = &particulars.assembly {
            particulars.item.name_after_parts(object, assembly, &loaded.forms);
        }
        self.ours.add(object, Stack { count, marks, particulars }, &loaded.forms);
    }
}

/// Somebody with up to four stacks of these things. The last one is junk, which has no parts.
fn some_things(objects: [FormId; 3], random: &mut Random, loaded: &Loaded, game: &Game) -> Both {
    let forms = &loaded.forms;
    let [.., junk] = objects;
    let mut things = Both::new(game);
    let mut last = None;
    for number in 1..=4 {
        let mut object = pick(&objects, random);
        let mut particulars = Particulars::default();
        if object != junk && random.below(3) > 0 {
            particulars.assembly = Some(some_assembly(object, random, loaded));
        }
        if random.below(3) == 0 {
            // Somebody can write the name that the parts give it as well.
            let of_parts = particulars.assembly.as_ref().and_then(|parts| parts.name_for(object, forms));
            particulars.item.rename(of_parts.as_deref().filter(|_| random.below(2) == 0).unwrap_or("Lucky"));
        }
        if let Some((last, parts)) = last.filter(|_| random.below(4) == 0) {
            (object, particulars.assembly) = (last, parts);
        }
        last = Some((object, particulars.assembly.clone()));
        particulars.unique = (random.below(2) == 0).then_some(UniqueNumber { number, container: OWNER });
        let mut marks = Marks::from_bits_retain([0, 0, 1, 9][random.below(4) as usize]);
        let mut count = 1 + random.below(2);
        // What has a number is single, and only one thing of a kind is worn.
        let is_worn = things.ours.get(object).is_some_and(|held| held.stacks().iter().any(Stack::is_worn));
        if is_worn {
            marks = Marks::empty();
        }
        if particulars.unique.is_some() || !marks.is_empty() {
            count = 1;
        }
        let stack = Stack { count, marks, particulars };
        things.add(object, stack, loaded, game);
    }
    things
}

/// A complaint as the game has it. It has the number of the form that it is about in front, as `describe` gives it here.
/// Where the original has the editor's name of an item, which is always empty in the game, ours has the title.
fn complained(Complaint { text, .. }: &Complaint, item: FormId, forms: &Forms) -> Deed {
    let text = text.replace(&format!("'{}'", title_of(item, forms)), "''");
    match text.split_once(": ") {
        Some((form, text)) => Deed::Complained(FormId(form.parse().unwrap()), text.trim_end_matches('.').to_owned()),
        None => Deed::Complained(FormId(0), text),
    }
}

/// What a script asks for.
struct Asked {
    /// The `RefrOrInventoryObj` of the game.
    thing: Object,
    /// Who carries things.
    owner: Object,
    item: Option<FormId>,
    part: Option<FormId>,
    index: u32,
}

impl Asked {
    /// Lets the game do one of the functions, and gives its name, its arguments for ours, and what it answers.
    fn ask(&self, game: &Game, random: &mut Random) -> (&'static str, Vec<Value>, Option<bool>) {
        let Self { thing, owner, item, part, index } = *self;
        let (vm, mod_there, item_there) = (machine(), part.map_or(0, find), item.map_or(0, find));
        let value = |class: &str, form: Option<FormId>| match form {
            Some(form) => Value::Object { handle: Handle::Form(form), class: Name::new(class) },
            None => Value::None,
        };
        let mod_here = value("ObjectMod", part);
        let item_here = value("Form", item);
        match random.below(8) {
            0..=2 => {
                let answer = call!(
                    game,
                    0x1_4140_3b10,
                    fn(Object, u32, Object, Object, u32) -> bool,
                    vm,
                    0,
                    thing,
                    mod_there,
                    index
                );
                ("AttachMod", vec![mod_here, Value::Integer(index as i32)], Some(answer))
            }
            3 | 4 => {
                call!(game, 0x1_4140_d9c0, fn(Object, u32, Object, Object), vm, 0, thing, mod_there);
                ("RemoveMod", vec![mod_here], None)
            }
            5 if random.below(2) == 0 => {
                call!(game, 0x1_4140_d900, fn(Object, u32, Object), vm, 0, thing);
                ("RemoveAllMods", vec![], None)
            }
            5 | 6 => {
                let answer = call!(
                    game,
                    0x1_4140_3bf0,
                    fn(Object, u32, Object, Object, Object) -> bool,
                    vm,
                    0,
                    owner,
                    item_there,
                    mod_there
                );
                ("AttachModToInventoryItem", vec![item_here, mod_here], Some(answer))
            }
            _ if random.below(2) == 0 => {
                call!(
                    game,
                    0x1_4140_db60,
                    fn(Object, u32, Object, Object, Object),
                    vm,
                    0,
                    owner,
                    item_there,
                    mod_there
                );
                ("RemoveModFromInventoryItem", vec![item_here, mod_here], None)
            }
            _ => {
                call!(game, 0x1_4140_d990, fn(Object, u32, Object, Object), vm, 0, owner, item_there);
                ("RemoveAllModsFromInventoryItem", vec![item_here], None)
            }
        }
    }
}

/// Scripts put the same parts on things and take the same off, in the world and in inventories.
#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_change_the_same_parts() {
    with_forms(|loaded, game| {
        // The functions for scripts need something that lives as long as the program, as the forms here do.
        let loaded: &'static Loaded = LOADED.get().filter(|known| std::ptr::eq(*known, loaded)).unwrap();
        let forms = &loaded.forms;
        let mut natives = Natives::<World<'static>>::default();
        scripts::add_to(&mut natives);
        let random = &mut Random::new(2);
        let junk = forms.misc_items.iter().next().unwrap().id;
        let (mut done, mut changed, mut complaints, mut worn) = (0, 0, 0, 0);
        for round in 0..700 {
            let objects = [pick(&loaded.with_places, random), pick(&loaded.with_places, random), junk];
            let things = some_things(objects, random, loaded, game);
            let owner = make_reference(game, OWNER, FormId(0), true);
            write(owner, INVENTORY, things.theirs);
            let thing = make_reference(game, THING, objects[0], false);
            let (mut world, key) = World::new(things.ours, objects[0], forms);

            for step in 0..8 {
                let context = format!("round {round}, step {step}");
                let object = pick(&objects, random);
                let now = world.references.assembly(key).cloned().unwrap_or_default();
                let on_it: Vec<_> = now.parts.iter().map(|attached| attached.part.id).collect();
                let part = match random.below(8) {
                    0 => None,
                    1..=3 if !on_it.is_empty() => Some(pick(&on_it, random)),
                    4 => forms.parts.iter().nth(random.below(forms.parts.len() as u32) as usize).map(|part| part.id),
                    _ => fitting_part(pick(&objects[..2], random), &now, random, loaded).map(|part| part.id),
                };
                let index = pick(&[0, 0, 0, 1, 255, 256], random);
                let receiver = if random.below(2) == 0 {
                    Handle::Form(THING)
                } else {
                    // The original would crash for a number that nothing has any more.
                    let stacks = world.inventory.held().iter().flat_map(|held| held.stacks());
                    let numbers = stacks.filter_map(|stack| Some(stack.particulars.unique?.number));
                    let numbers: Vec<_> = numbers.collect();
                    if numbers.is_empty() {
                        Handle::Form(THING)
                    } else {
                        Handle::Item { owner: OWNER, item: pick(&numbers, random) }
                    }
                };
                let theirs = match receiver {
                    Handle::Item { item, .. } => [0, owner, item.into()],
                    _ => [thing, 0, 0],
                };
                let theirs = std::ptr::from_ref(&theirs).expose_provenance();
                let item = (random.below(9) > 0).then_some(object);
                let asked = Asked { thing: theirs, owner, item, part, index };
                let (name, arguments, answer) = asked.ask(game, random);
                let context = format!("{context}: {name} on {receiver:?} with {arguments:?}");
                let receiver = if name.ends_with("InventoryItem") { Handle::Form(OWNER) } else { receiver };
                // Where the game shows something anew when a part was put on is inside of a function for that.
                let was_attached_in_world = name == "AttachMod" && receiver == Handle::Form(THING) && part.is_some();

                let class = Name::new(ObjectReference::NAME);
                let native = natives.get(class, Name::new(name)).unwrap();
                let (mut log, script) = (Vec::new(), Scripted { handle: Some(receiver), class });
                let outcome = native.call(&mut Call::new(StackId(7), &mut log), &mut world, Some(script), arguments);
                let Ok(Outcome::Done(ours)) = outcome else { panic!("{context}: {outcome:?}") };
                assert_eq!(answer, if let Value::Bool(ours) = ours { Some(ours) } else { None }, "{context}");

                let mut ours = std::mem::take(&mut world.deeds);
                if was_attached_in_world {
                    assert_eq!(ours, [Deed::Shown(THING)], "{context}");
                    ours.clear();
                }
                ours.extend(log.into_iter().map(|complaint| complained(&complaint, object, forms)));
                let theirs = take_deeds();
                assert_eq!(ours, theirs, "{context}");
                complaints += theirs.iter().filter(|deed| matches!(deed, Deed::Complained(..))).count();
                worn += theirs.iter().filter(|deed| matches!(deed, Deed::PutOn(..))).count();
                let before = changed;
                let now = Traits::there(game, read(thing, EXTRA));
                assert_eq!(Traits::here(&world.references, key), now, "{context}");
                changed += usize::from(now.parts.is_some_and(|(_, parts)| !parts.is_empty()));
                assert_eq!(listed_here(&world.inventory), listed_there(game, things.theirs), "{context}");
                done += usize::from(changed > before);
            }
        }
        println!("{done} times with parts, {complaints} complaints, {worn} worn anew");
        assert!(done > 800 && complaints > 300 && worn > 100);
    });
}

/// Which places for parts the menu shows, and in which order.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_places_are_shown() {
    with_forms(|loaded, game| {
        let forms = &loaded.forms;
        let catalog = loaded.catalog();
        let usual = ShownForms::find(forms);
        let random = &mut Random::new(3);
        let all: Vec<_> = forms.keywords.iter().filter(|label| label.data.kind == KeywordKind::AttachPoint).collect();
        let loose: Vec<_> = forms.parts.iter().filter_map(|part| Some(part.data.loose_item?.id)).collect();
        let (mut yes, mut no, mut by_loose, mut places) = (0, 0, 0, 0);
        for round in 0..rounds(200, 600) {
            // In some rounds, no condition is true.
            locked(&KNOWN).seed = if round % 3 == 0 { NOTHING_IS_TRUE } else { round };
            let object = pick(&loaded.with_places, random);
            let particulars =
                Particulars { assembly: Some(some_assembly(object, random, loaded)), ..Particulars::default() };
            let mut things = Both::new(game);
            things.add(object, Stack::new(1, particulars.clone()), loaded, game);
            let item = items_in(things.theirs)[0];
            let stack = stacks_in(item)[0];

            // Loose parts, and in half of the rounds something else behind them, as in the list of the original.
            let mut container = Both::new(game);
            let assembly = particulars.assembly.as_ref().unwrap();
            for _ in 0..random.below(12) {
                let fitting = fitting_part(object, assembly, random, loaded);
                let fitting = fitting.and_then(|part| forms.get(part)?.data.loose_item).map(|item| item.id);
                let object = fitting.filter(|_| random.below(2) == 0).unwrap_or_else(|| pick(&loose, random));
                if forms.misc_items.get(object).is_some() {
                    container.add(object, Stack::new(1, Particulars::default()), loaded, game);
                }
            }
            if random.below(2) == 0 {
                let junk = forms.misc_items.iter().nth(random.below(40) as usize).unwrap().id;
                container.add(junk, Stack::new(1, Particulars::default()), loaded, game);
            }
            call!(game, 0x1_40be_d7a0, fn(Object, &u8), container.theirs + 0x58, &0);
            // In some rounds, another list says in which order places are.
            let mut shown = usual;
            if random.below(3) == 0 {
                let list = forms.lists.iter().nth(random.below(forms.lists.len() as u32) as usize).unwrap();
                shown.places = Some(Link::new(list.id));
            }
            loaded.set_shown(game, &shown);
            let stock = Stock::of([&container.ours], &catalog);
            let reference = make_reference(game, FormId(0xff00_0a00), object, false);
            write(reference, INVENTORY, container.theirs);
            let containers = zeros(0x20);
            write_array(containers + 8, vec![reference]);

            let subject = Subject::new(object, &particulars, &catalog).unwrap();
            let shows = |place: FormId| {
                call!(
                    game,
                    0x1_412c_1ce0,
                    fn(Object, Object, Object, Object) -> bool,
                    find(place),
                    item,
                    stack,
                    containers
                )
            };
            let of_parts = assembly.parts.iter().map(|part| &forms.get(part.part).unwrap().data.attach_points);
            let own = Buildable::find(forms, object).unwrap().attach_points.iter();
            let own: Vec<_> = own.chain(of_parts.flatten()).flatten().map(|place| place.id).collect();
            for place in own.iter().copied().chain([all[random.below(all.len() as u32) as usize].id]) {
                let is_shown = subject.shows(Link::new(place), &stock, &judge, &catalog);
                assert_eq!(is_shown, shows(place), "round {round}: {place} on {object}");
                let empty = Stock::default();
                by_loose += usize::from(is_shown && !subject.shows(Link::new(place), &empty, &judge, &catalog));
                *(if is_shown { &mut yes } else { &mut no }) += 1;
            }

            // What `ExamineMenu::FindWeaponMods` does with each place: it looks where it belongs in the sorted list.
            let mut sorted: Vec<[Object; 2]> = Vec::new();
            for &place in own.iter().filter(|&&place| shows(place)) {
                if forms.keywords.get(place).unwrap().data.title.as_deref().unwrap_or_default().is_empty() {
                    continue;
                }
                let (array, mut is_there) = (zeros(0x18), false);
                write_array(array, sorted.clone());
                let new = [0, find(place)];
                let place = call!(
                    game,
                    0x1_40b2_a640,
                    fn(Object, &[Object; 2], Object, &mut bool) -> u32,
                    array,
                    &new,
                    0,
                    &mut is_there
                );
                sorted.insert(place as usize, new);
            }
            let theirs: Vec<_> = sorted.iter().map(|[_, place]| id_of(*place)).collect();
            let ours = subject.places(&stock, &judge, &shown, &catalog);
            assert_eq!(ours.iter().map(|place| place.id).collect::<Vec<_>>(), theirs, "round {round}: {object}");
            places += theirs.len();
        }
        loaded.set_shown(game, &usual);
        println!("{yes} are shown, {by_loose} of them only for loose parts, {no} not; {places} in lists");
        assert!(yes > 200 && no > 300 && by_loose > 5 && places > 120);
    });
}

/// Nothing at a workbench comes from leveled lists here: the test `crafting` has that.
struct NoChance;

impl Supply for NoChance {
    fn assemble(&mut self, _: FormId, _: Option<&Conditions>) -> Option<Assembly> {
        None
    }

    fn draw(&mut self, _: FormId, _: u16, _: u16) -> Vec<Taken<'_>> {
        Vec::new()
    }
}

/// The containers of a workbench: the workbench itself, and another one that it is linked to, which gets what is left.
const BENCH: FormId = FormId(0xff00_0b00);
const LINKED: FormId = FormId(0xff00_0b01);

/// Everything at a workbench, as the port and the game have it.
struct Room<'a> {
    loaded: &'a Loaded,
    catalog: Catalog<'a>,
    player: Both,
    bench: Both,
    linked: Both,
    has_link: bool,
    uses_own_things: bool,
}

impl<'a> Room<'a> {
    fn new(loaded: &'a Loaded, random: &mut Random, game: &Game) -> Self {
        let [player, bench, linked] = [(); 3].map(|()| Both::new(game));
        let [has_link, uses_own_things] = [(); 2].map(|()| random.below(3) > 0);
        Self { loaded, catalog: loaded.catalog(), player, bench, linked, has_link, uses_own_things }
    }

    /// Puts what something takes into the containers, in most rounds enough of it, and other junk.
    fn stock(&mut self, ingredients: &[(Link<f4_forms::Any>, u32)], random: &mut Random, game: &Game) {
        let forms = &self.loaded.forms;
        for _ in 0..random.below(4) * 2 {
            for &(ingredient, count) in ingredients {
                let has = |item: &&Form<MiscItem>| {
                    item.data.components.iter().any(|(component, _)| component.id == ingredient.id)
                };
                let junk: Vec<_> = forms.misc_items.iter().filter(has).map(|item| item.id).collect();
                let object = if junk.is_empty() { ingredient.id } else { pick(&junk, random) };
                if !self.loaded.addresses.contains_key(&object.0) {
                    continue;
                }
                let container = match random.below(3) {
                    0 => &mut self.player,
                    1 => &mut self.bench,
                    _ => &mut self.linked,
                };
                let stack = Stack::new(1 + random.below(count + 2), Particulars::default());
                container.add(object, stack, self.loaded, game);
            }
        }
    }

    /// The menu of the game for this, with all that its functions look at.
    fn menu(&self, game: &Game) -> Object {
        const SHARED: usize = 0xe0;
        const KEEPER: usize = 0xe8;
        const CONTAINERS: usize = 0xf0;
        const SORTED: usize = 0x250;
        const ROWS: usize = 0x2d0;
        const WORKBENCH: usize = 0x2f8;
        const PARTICULARS: usize = 0x300;
        const ENTRIES: usize = 0x3d0;
        /// The flag of a list of places that is not elsewhere.
        const IS_INSIDE: u32 = 1 << 31;
        const LIST_SIZE: usize = 0x80;
        /// Where the game has whether it takes the dearest junk first.
        const IS_DEAREST_FIRST: usize = 0x1_45a6_90d0;

        let functions = vec![stand_ins::nothing as *const c_void as usize; 0x100].leak();
        functions[0xc8 / 8] = stand_ins::row as *const c_void as usize;
        functions[0xf0 / 8] = stand_ins::object as *const c_void as usize;
        functions[0x128 / 8] = stand_ins::parts_before as *const c_void as usize;
        functions[0x130 / 8] = stand_ins::parts_after as *const c_void as usize;
        let menu = zeros(0x900);
        write(menu, 0, functions.as_ptr().expose_provenance());

        // A workbench is furniture, and nothing else is asked about it.
        let furniture = FormId(0xff00_0b03);
        let form = zeros(0x100);
        write(form, 0x1a, 0x2a_u8);
        locked(&KNOWN).addresses.insert(furniture.0, form);
        let player = find(PLAYER);
        write(player, INVENTORY, self.player.theirs);
        let bench = make_reference(game, BENCH, furniture, false);
        write(bench, INVENTORY, self.bench.theirs);
        let linked = make_reference(game, LINKED, furniture, false);
        write(linked, INVENTORY, self.linked.theirs);
        let mut containers = vec![bench];
        containers.extend(self.has_link.then_some(linked));
        containers.extend(self.uses_own_things.then_some(player));

        // As `BuildSharedContainer` and `UpdateOptimizedAutoBuildInv` do it.
        let shared = make_reference(game, FormId(0xff00_0b02), furniture, false);
        write(shared, INVENTORY, make_inventory(game));
        for &container in &containers {
            let list = read::<Object>(shared, INVENTORY);
            call!(game, 0x1_403f_ca00, fn(Object, Object, bool), container, list, true);
        }
        call!(game, 0x1_40be_d7a0, fn(Object, &u8), read::<Object>(shared, INVENTORY) + 0x58, &0);
        let sorted = make_inventory(game);
        call!(game, 0x1_403f_ca00, fn(Object, Object, bool), shared, sorted, true);
        write(IS_DEAREST_FIRST, 0, false);
        call!(game, 0x1_40be_d720, fn(Object, Object), sorted + 0x58, IS_DEAREST_FIRST + 2);
        write(menu, SHARED, shared);
        write(menu, KEEPER, if self.has_link { linked } else { bench });
        write_array(menu + CONTAINERS, containers);
        write(menu, SORTED, read::<[u8; LIST_SIZE]>(sorted, 0));
        write(menu, ROWS, locked(&KNOWN).row);
        write(menu, ROWS + 0x10, 1_u32);
        write(menu, WORKBENCH, bench);
        write(menu, PARTICULARS, make_list(game));
        let entry = zeros(0x20);
        write(entry, 8, IS_INSIDE);
        write(entry, 0x18, 1_u32);
        write(menu, ENTRIES, entry);
        write(menu, ENTRIES + 0x10, 1_u32);
        menu
    }

    /// Does something at our workbench, and gives what came of it, with what inventories say happened.
    fn here<R>(
        &mut self,
        action: impl FnOnce(&mut Workbench<'_>, &Rules<'_>, &mut Exchange<'_>) -> R,
    ) -> (R, Vec<Deed>) {
        let holder = |id, kind| Holder { id, base: id, kind, owner: None, level: 1 };
        let stocked = |id, both| {
            let both: &mut Both = both;
            Stocked { holder: holder(id, HolderKind::Container), inventory: &mut both.ours }
        };
        let Self { loaded, catalog, player, bench, linked, has_link, uses_own_things } = self;
        let mut containers = vec![stocked(BENCH, bench)];
        containers.extend(has_link.then(|| stocked(LINKED, linked)));
        let mut workbench = Workbench {
            player: Stocked { holder: holder(PLAYER, HolderKind::Living), inventory: &mut player.ours },
            rest_goes_to: Some(containers.len() - 1),
            containers,
            uses_own_things: *uses_own_things,
        };
        let rules =
            Rules { catalog, parts: PlayerParts::default(), scrapping: Scrapping::default(), magic_cost: &magic_cost };
        let mut events = Vec::new();
        let exchange = &mut Exchange { forms: &loaded.forms, supply: &mut NoChance, events: &mut events };
        let result = action(&mut workbench, &rules, exchange);
        let mut deeds: Vec<Deed> = Vec::new();
        for event in events {
            let Moving::Moved(moved) = event else { continue };
            match (moved.from, moved.to) {
                // What is taken from several stacks is one deed in the game.
                (Some(from), None) => match deeds.last_mut() {
                    Some(Deed::Removed(last, object, count)) if (*last, *object) == (from, moved.object) => {
                        *count += moved.count;
                    }
                    _ => deeds.push(Deed::Removed(from, moved.object, moved.count)),
                },
                (None, Some(to)) => deeds.push(Deed::Added(to, moved.object, moved.count, None)),
                other => panic!("nobody gives anything to anybody here: {other:?}"),
            }
        }
        (result, deeds)
    }
}

/// A row of the menu of the game.
fn make_row(product: FormId, recipe: Option<FormId>, ingredients: &[(Link<f4_forms::Any>, u32)], rank: u8) -> Object {
    let array = zeros(0x18);
    write_array(array, ingredients.iter().map(|(id, count)| (find(id.id), u64::from(*count))).collect());
    let row = zeros(0x38);
    write(row, 0, find(product));
    write(row, 8, recipe.map_or(0, find));
    write(row, 0x10, array);
    write(row, ROW_RANK, rank);
    row
}

/// Deeds of both sides without what the other side cannot say: how good loose parts are, and nothing that is moved.
fn moves(deeds: &[Deed]) -> Vec<Deed> {
    let moves = deeds.iter().filter_map(|deed| match deed {
        Deed::Added(to, object, count, _) => Some(Deed::Added(*to, *object, *count, None)),
        Deed::Removed(.., 0) => None,
        Deed::Removed(..) => Some(deed.clone()),
        _ => None,
    });
    moves.collect()
}

fn learned(built: &Built, place: Place) -> Option<Deed> {
    let points = Earnings::default().points(Doing::Making(place, built.worth?));
    (points > 0.0).then(|| Deed::Learned(points.to_bits()))
}

/// What the menu of the game has: the thing, the row, and the parts as they are and as they will be.
fn show(room: &Room<'_>, object: FormId, assembly: &Assembly, offer: &Offer<'_>, game: &Game) {
    let forms = &room.loaded.forms;
    let mut after = assembly.clone();
    let new = Attached { part: Link::new(offer.part.id), index: 0, rank: offer.rank, is_disabled: false };
    after.attach(new, Buildable::find(forms, object).unwrap(), forms);
    let parts = [assembly, &after].map(|assembly| make_parts(game, assembly));
    let row = make_row(offer.part.id, offer.recipe.map(|recipe| recipe.id), &offer.ingredients, offer.rank);
    let item = items_in(room.player.theirs)[0];
    let mut known = locked(&KNOWN);
    (known.parts, known.row, known.item) = (parts, row, item);
    known.is_loose = offer.loose.is_some();
}

/// The player puts parts on things at a workbench: `ExamineMenu::BuildConfirmed` itself, with a menu that answers what
/// was chosen.
#[test]
#[ignore = "needs the game's executable and files"]
fn parts_are_built_the_same() {
    with_forms(|loaded, game| {
        let forms = &loaded.forms;
        let random = &mut Random::new(4);
        let (mut made, mut loose, mut refused, mut came_off, mut worn) = (0, 0, 0, 0, 0);
        for round in 0..rounds(1200, 3000) {
            locked(&KNOWN).seed = round;
            let mut room = Room::new(loaded, random, game);
            let object = pick(&loaded.with_places, random);
            let mut particulars =
                Particulars { assembly: Some(some_assembly(object, random, loaded)), ..Particulars::default() };
            if random.below(4) == 0 {
                particulars.item.rename("Lucky");
            }
            particulars.item.favorite_key = (random.below(4) == 0).then_some(3);
            // Only single things are worn, as the game puts on one at a time.
            let count = 1 + random.below(2);
            let marks = if count == 1 && random.below(3) == 0 { Marks::FIRST_SLOT } else { Marks::empty() };
            room.player.add(object, Stack { count, marks, particulars: particulars.clone() }, loaded, game);
            // For most, a part that fits.
            let assembly = particulars.assembly.as_ref().unwrap();
            let Some(part) = fitting_part(object, assembly, random, loaded) else { continue };
            let part = forms.get(part).unwrap();
            let recipe = forms.recipes.iter().find(|recipe| {
                recipe.data.product.is_some_and(|product| product.id == part.id) && !recipe.is_deleted()
            });
            let rank = 1 + random.below(3) as u8;
            let item = part.data.loose_item.filter(|item| forms.misc_items.get(item.id).is_some());
            let item = item.filter(|_| random.below(3) == 0).map(|item| item.id);
            if let Some(item) = item {
                let particulars = Particulars { part_rank: Some(rank.into()), ..Particulars::default() };
                room.bench.add(item, Stack::new(1, particulars), loaded, game);
            }
            let Some(recipe) = recipe else { continue };
            let ingredients = recipe.data.ingredients.clone();
            if ingredients.iter().any(|(ingredient, _)| !loaded.addresses.contains_key(&ingredient.id.0)) {
                continue;
            }
            room.stock(&ingredients, random, game);
            let offer = Offer {
                part,
                rank,
                recipe: Some(recipe),
                ingredients: ingredients.clone(),
                perks: Vec::new(),
                loose: item,
            };
            let chosen = Chosen { object, stack: 0 };

            show(&room, object, assembly, &offer, game);
            let menu = room.menu(game);

            let (built, ours) = room.here(|workbench, rules, exchange| {
                let mut bench = workbench.look(rules.catalog);
                workbench.build(chosen, &offer, &mut bench, rules, exchange)
            });
            // The player names one of them, now or after it was changed: `ExamineMenu::RenameCurrent`.
            let held = |listed: Listed| listed.into_iter().find(|(held, _)| *held == object);
            let name_it = |room: &mut Room<'_>| {
                call!(game, 0x1_40b1_d8e0, fn(Object, *const c_char), menu, c"Bess".as_ptr());
                room.player.ours.rename(chosen, "Bess", &room.catalog);
                let (here, there) = (listed_here(&room.player.ours), listed_there(game, room.player.theirs));
                assert_eq!(held(here), held(there), "round {round}: one of {object} is named");
            };
            let Some(built) = built else {
                name_it(&mut room);
                refused += 1;
                continue;
            };
            call!(game, 0x1_40b1_9c80, fn(Object, bool), menu, false);
            let theirs = take_deeds();
            let context = format!("round {round}: {} on {object}, with {ingredients:?}", part.id);
            assert_eq!(ours, moves(&theirs), "{context}");
            // The same one without what the game only wrote down that it gave to others.
            let (here, there) = (listed_here(&room.player.ours), listed_there(game, room.player.theirs));
            assert_eq!(held(here), held(there), "{context}");
            for deed in &theirs {
                if let Deed::Added(PLAYER, item, _, Some(rank)) = deed {
                    let stacks = room.player.ours.get(*item).unwrap().stacks();
                    assert!(stacks.iter().any(|stack| stack.particulars.part_rank == Some(*rank)), "{context}");
                    came_off += 1;
                }
            }
            let has = |deed: &Deed| theirs.contains(deed);
            let learned_there: Vec<_> = theirs.iter().filter(|deed| matches!(deed, Deed::Learned(_))).collect();
            assert_eq!(learned_there, learned(&built, Place::Mods).iter().collect::<Vec<_>>(), "{context}");
            assert_eq!(built.worth.is_some(), has(&Deed::Crafted(recipe.id)), "{context}");
            assert_eq!(built.is_worn, has(&Deed::TookOff(object)) && has(&Deed::PutOn(object, 0)), "{context}");
            let Some(Event::PlayerModifiedItem { item: Some(item), part: Some(new) }) = built.event else {
                panic!("{built:?}")
            };
            assert!(has(&Deed::Told(item.id, new.id)), "{context}");
            name_it(&mut room);
            loose += usize::from(offer.loose.is_some());
            made += usize::from(offer.loose.is_none());
            worn += usize::from(built.is_worn);
        }
        println!("{made} made, {loose} loose ones, {refused} refused, {came_off} came off, {worn} worn");
        assert!(made > 90 && loose > 50 && refused > 40 && came_off > 50 && worn > 20);
    });
}

/// Damaged things are made whole: `PowerArmorModMenu::BuildConfirmed`, which does this if that was chosen. Everything that
/// a recipe makes stands for pieces of power armor here, as a recipe and its health are all that is asked about it.
#[test]
#[ignore = "needs the game's executable and files"]
fn damaged_things_are_repaired_the_same() {
    /// Where the menu has that something is repaired.
    const IS_REPAIRING: usize = 0x2f0;
    with_forms(|loaded, game| {
        let forms = &loaded.forms;
        let random = &mut Random::new(6);
        let (mut repaired, mut refused, mut whole, mut worn) = (0, 0, 0, 0);
        for round in 0..1000 {
            let mut room = Room::new(loaded, random, game);
            let object = pick(&loaded.made, random);
            let mut particulars = Particulars::default();
            let health = pick(&[0.0, 0.25, 0.5, 0.99, 1.0, 1.5], random);
            particulars.item.set_health(health);
            let count = 1 + random.below(2);
            let marks = if random.below(2) == 0 { Marks::FIRST_SLOT } else { Marks::empty() };
            room.player.add(object, Stack { count, marks, particulars }, loaded, game);
            let makes = |recipe: &&Form<Recipe>| recipe.data.product.is_some_and(|product| product.id == object);
            let recipe = forms.recipes.iter().find(makes).unwrap();
            let ingredients = recipe.data.ingredients.clone();
            room.stock(&ingredients, random, game);
            locked(&KNOWN).item = items_in(room.player.theirs)[0];
            locked(&KNOWN).row = make_row(object, Some(recipe.id), &ingredients, 0);
            let menu = room.menu(game);
            write(menu, IS_REPAIRING, true);

            // `ExtraDataList::IsDamaged` of its stack.
            let stack = stacks_in(items_in(room.player.theirs)[0])[0];
            let is_damaged = call!(game, 0x1_4008_b270, fn(Object) -> bool, read::<Object>(stack, 0x18));
            let (built, ours) = room.here(|workbench, rules, exchange| {
                let bench = &mut workbench.look(rules.catalog);
                let has_enough = bench.has(&Needs::new(&ingredients), rules.catalog);
                let built = workbench.repair(Chosen { object, stack: 0 }, bench, rules, exchange);
                assert_eq!(built.is_some(), is_damaged && has_enough, "round {round}: {object} with {health}");
                built
            });
            let Some(built) = built else {
                *(if is_damaged { &mut refused } else { &mut whole }) += 1;
                continue;
            };
            call!(game, 0x1_40ba_2fc0, fn(Object, bool), menu, false);
            let context = format!("round {round}: {object} with {ingredients:?}");
            assert_eq!(ours, moves(&take_deeds()), "{context}");
            let held = |listed: Listed| listed.into_iter().find(|(held, _)| *held == object);
            let (here, there) = (listed_here(&room.player.ours), listed_there(game, room.player.theirs));
            assert_eq!(held(here), held(there), "{context}");
            assert_eq!((built.worth, built.event), (None, None));
            assert_eq!(built.is_worn, !marks.is_empty());
            repaired += 1;
            worn += usize::from(built.is_worn);
        }
        println!("{repaired} repaired, {worn} of them worn, {refused} refused, {whole} were whole");
        assert!(repaired > 200 && worn > 50 && refused > 50 && whole > 200);
    });
}

/// `CookingMenu::BuildConfirmed`, and `ExamineMenu::ScrapCurrentItem`.
#[test]
#[ignore = "needs the game's executable and files"]
fn food_is_cooked_and_things_are_taken_apart_the_same() {
    const GAINS: usize = 0x428;
    with_forms(|loaded, game| {
        let forms = &loaded.forms;
        let random = &mut Random::new(5);
        let is_there = |id: FormId| loaded.addresses.contains_key(&id.0);
        let made: Vec<_> = forms
            .recipes
            .iter()
            .filter(|recipe| recipe.data.product.is_some_and(|product| forms.ingestibles.get(product.id).is_some()))
            .filter(|recipe| recipe.data.ingredients.iter().all(|(ingredient, _)| is_there(ingredient.id)))
            .collect();
        let (mut cooked, mut refused, mut apart) = (0, 0, 0);
        for round in 0..1000 {
            let recipe = pick(&made, random);
            let product = recipe.data.product.unwrap().id;
            let ingredients = recipe.data.ingredients.clone();
            let mut room = Room::new(loaded, random, game);
            room.stock(&ingredients, random, game);
            locked(&KNOWN).row = make_row(product, Some(recipe.id), &ingredients, 0);
            let menu = room.menu(game);
            let offer = recipes::Offer { recipe, product, ingredients, perks: Vec::new() };
            let (built, ours) = room.here(|workbench, rules, exchange| {
                workbench.cook(&offer, &mut workbench.look(rules.catalog), rules, exchange)
            });
            let Some(built) = built else {
                refused += 1;
                continue;
            };
            call!(game, 0x1_40b1_0dc0, fn(Object, bool), menu, false);
            let theirs = take_deeds();
            assert_eq!(ours, moves(&theirs), "round {round}: {}", recipe.id);
            let learned_there: Vec<_> = theirs.iter().filter(|deed| matches!(deed, Deed::Learned(_))).collect();
            assert_eq!(learned_there, learned(&built, Place::Cooking).iter().collect::<Vec<_>>());
            assert!(theirs.contains(&Deed::Crafted(recipe.id)));
            cooked += 1;
        }
        for round in 0..600 {
            let mut room = Room::new(loaded, random, game);
            let object = pick(&loaded.with_places, random);
            let assembly = Some(some_assembly(object, random, loaded));
            let stack = Stack::new(1 + random.below(3), Particulars { assembly, ..Particulars::default() });
            room.player.add(object, stack, loaded, game);
            locked(&KNOWN).item = items_in(room.player.theirs)[0];
            let menu = room.menu(game);
            let (gains, ours) = room.here(|workbench, rules, exchange| {
                let bench = &mut workbench.look(rules.catalog);
                workbench.take_apart(Chosen { object, stack: 0 }, bench, &|part| part, rules, exchange)
            });
            // What comes of it is compared in the test `crafting`.
            let gains = gains.unwrap();
            write_array(menu + GAINS, gains.iter().map(|(item, count)| (find(*item), u64::from(*count))).collect());
            call!(game, 0x1_40b1_9080, fn(Object, u32), menu, 0);
            let theirs = take_deeds();
            assert_eq!(ours, moves(&theirs), "round {round}: {object}");
            assert!(theirs.contains(&Deed::Scrapped));
            apart += usize::from(!gains.is_empty());
        }
        println!("{cooked} cooked, {refused} refused, {apart} gave something when taken apart");
        assert!(cooked > 200 && refused > 100 && apart > 100);
    });
}

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

/// The load order that a save was made with, so that every form has the number that the save has for it.
fn order_of(save: &Save<'_>) -> LoadOrder {
    let names = save.plugins.iter().map(|name| (name, false)).chain(save.small_plugins.iter().map(|name| (name, true)));
    let mut found: Vec<Found> = Vec::new();
    for (name, small) in names {
        // Each needs the one before it, so that they stay in this order.
        let masters = found.last().map(|before| before.name.clone()).into_iter().collect();
        let header = Header { master: true, small, version: 1.0, masters, ..Header::default() };
        let name = f4_formats::reader::text(name).into_owned();
        found.push(Found { name, written: SystemTime::UNIX_EPOCH, header });
    }
    let chosen: String = found.iter().map(|plugin| format!("*{}\n", plugin.name)).collect();
    LoadOrder::new(found, &[], &chosen).unwrap()
}

/// All things with parts in the owner's saves, those that lie around and those that somebody has, give the same bytes
/// again after they were things of the port.
#[test]
#[ignore = "needs saves of the game"]
fn saved_parts_keep_their_bytes() {
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        let plugins = SavedPlugins::new(&save.plugins, &save.small_plugins, &order_of(&save));
        let (mut around, mut carried, mut parts, mut named, mut written) = (0, 0, 0, 0, 0);
        let is_reference = |kind: Kind| [*b"REFR", *b"ACHR"].contains(&kind.tag().0);
        for form in save.changed_forms.iter().filter(|form| is_reference(form.kind)) {
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let data = form.unpack().unwrap().into_owned();
            let reader = Reader::new(&data, &numbers, form.layout);
            let reference = match ChangedForm::read(form.kind, id, form.changes, reader).unwrap() {
                ChangedForm::Object(object) => object.reference,
                ChangedForm::Actor(actor) => actor.reference,
                other => panic!("{other:?} is no reference"),
            };
            let ChangedReference { extra, inventory, .. } = reference;
            let has_parts = |extra: &[Extra]| extra.iter().any(|extra| matches!(extra, Extra::Mods(_)));
            for extra in extra.iter().flatten() {
                if let Extra::Mods(mods) = extra {
                    let assembly = f4_world::saved::assembly(mods);
                    assert_eq!(assembly.parts.len(), mods.mods.0.len());
                    assert_eq!(f4_world::saved::saved_mods(&assembly), *extra, "{id}");
                    around += 1;
                    parts += assembly.parts.len();
                }
            }
            // Of an inventory, only the stacks with parts, each in an inventory of its own.
            for item in inventory.iter().flat_map(|inventory| &inventory.0) {
                for stack in item.stacks.0.iter().filter(|stack| has_parts(&stack.extra)) {
                    let stacks = LongList(vec![stack.clone()]);
                    let saved = LongList(vec![f4_save::inventory::Item { base: item.base, stacks }]);
                    let (loaded, rest) = SavedInventory::load(saved.clone(), &plugins);
                    assert_eq!(rest.saved(&loaded, id), saved, "what {id} has");
                    let [held] = loaded.held() else { panic!("{loaded:?}") };
                    let assembly = held.stacks()[0].particulars.assembly.as_ref().unwrap();
                    carried += 1;
                    parts += assembly.parts.len();
                }
            }
            let all = inventory.iter().flat_map(|inventory| &inventory.0).flat_map(|item| &item.stacks.0);
            let all = all.map(|stack| &stack.extra).chain(&extra).filter(|extra| has_parts(extra));
            for extra in all.flatten() {
                if let Extra::Name(ChangedName { source: SavedName::Given(_), flags, .. }) = extra {
                    named += 1;
                    written += usize::from(flags & ChangedName::IS_WRITTEN != 0);
                }
            }
        }
        println!(
            "{around} lie around and {carried} are carried, {parts} parts; {named} have a name, {written} written"
        );
        assert!(around > 10 && carried > 200 && parts > 1000 && named > 50);
    }
}
