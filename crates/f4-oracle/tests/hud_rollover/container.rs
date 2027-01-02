//! The small list of a container from one change to the next: when it is there, what one sees of it, and what the
//! buttons do. What is in it is made up.

use std::{
    collections::BTreeMap,
    ffi::{CString, c_char, c_void},
    ptr,
    sync::{Arc, Mutex},
};

use f4_core::{name::Name, random::Random};
use f4_forms::{Form, FormId, item::MiscItem};
use f4_oracle::game::{Game, game};
use f4_platform::input::{
    buttons::{Button, Device},
    event::Press,
};
use f4_ui::{
    hud::{
        modes::{Mode as HudMode, Part},
        quick_container::{
            Deed, Inventory, Keeper, Kind, Now, Picked,
            opening::{Candidate, Container, Situation, What},
        },
    },
    items::{
        list::{Entry, List, Rules},
        shown::{Pages, Shown, Wearing},
    },
    menus::{
        container::Mode,
        prompt::choices::{Choice, Slot},
    },
    names::{GameMenu, Named},
};
use f4_world::ReferenceKey;
use slotmap::SlotMap;

use super::{
    cases, once_in, one_of,
    player::Replaced,
    prompts::button_event,
    sights::give_handle,
    world::{Address, Given, World, call, exact_name, get, lock, memory, name, set, text},
};

/// Where the `HUDQuickContainerDataModel` is in the `HUDRolloverModel`.
const MODEL: usize = 0x20;
/// The numbers by which the game finds the two containers, the workshop, and a pile of ashes of the first one.
const NUMBERS: [u32; 4] = [5, 6, 7, 8];

/// A thing that can have a list.
#[derive(Clone, Copy, Debug, Default)]
struct Thing {
    base: u8,
    is_person: bool,
    is_companion: bool,
    is_dead: bool,
    refuses: bool,
    is_frame: bool,
    is_bench: bool,
    is_armor_bench: bool,
    is_workshop: bool,
    is_own: bool,
    is_no_crime: bool,
    is_locked: bool,
    has_container: bool,
    is_used_by_others: bool,
    is_blocked: bool,
    is_destroyed: bool,
    is_only_for_parents: bool,
    is_near: bool,
    has_ingredients: bool,
    works_in_fight: bool,
    has_core: bool,
    has_any: bool,
    has_dropped: bool,
    /// How many entries its list has.
    entries: usize,
}

impl Thing {
    const CONTAINER: u8 = 0x1f;
    const FURNITURE: u8 = 0x2a;
    const PERSON: u8 = 0x2d;
    const TERMINAL: u8 = 0x37;
    const ACTIVATOR: u8 = 0x18;

    fn is_furniture(&self) -> bool {
        matches!(self.base, Self::FURNITURE | Self::TERMINAL)
    }
}

/// What the stand-ins answer.
#[derive(Clone, Debug, Default)]
struct Answers {
    /// The references, in the order of [`NUMBERS`], and the facts about them.
    references: [usize; 4],
    things: [Thing; 3],
    workshop_of_benches: bool,
    choices: Vec<(CString, bool)>,
    is_commanding: bool,
    is_menu_coming: bool,
    is_sitting: bool,
    is_fighting: bool,
    wears_power_armor: bool,
    may_press: bool,
    may_use: bool,
    player_has_core: bool,
    /// The labels of power armor, and of companions with whom one cannot trade.
    labels: [usize; 2],
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);
/// What the game did, in our words.
static DEEDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn answer<R>(ask: impl FnOnce(&Answers) -> R) -> R {
    ask(lock(&ANSWERS).as_ref().expect("there is a world"))
}

fn place_of(reference: Address) -> usize {
    answer(|answers| answers.references.iter().position(|other| *other == reference as usize)).expect("one of ours")
}

fn about<R>(reference: Address, ask: impl FnOnce(&Thing) -> R) -> R {
    let place = place_of(reference);
    answer(|answers| ask(&answers.things[place]))
}

fn note(deed: String) {
    lock(&DEEDS).push(deed);
}

macro_rules! about_things {
    ($($name:ident),*) => {$(
        extern "win64" fn $name(reference: Address) -> bool {
            about(reference, |thing| thing.$name)
        }
    )*};
}
about_things!(is_workshop, is_blocked, has_ingredients, is_dead, is_used_by_others, works_in_fight);

extern "win64" fn is_furniture(reference: Address) -> bool {
    about(reference, Thing::is_furniture)
}

/// `TESFurniture::IsWorkbench`, for the form.
extern "win64" fn is_bench(form: Address, _: Address) -> bool {
    get(form, 0x100)
}

extern "win64" fn is_own(reference: Address, _: Address, _: bool, _: bool) -> bool {
    about(reference, |thing| thing.is_own)
}

/// Questions about extra data, which has its reference behind it here.
extern "win64" fn is_no_crime(extra: Address) -> bool {
    about(get(extra, 0x20), |thing| thing.is_no_crime)
}

extern "win64" fn is_only_for_parents(extra: Address) -> bool {
    about(get(extra, 0x20), |thing| thing.is_only_for_parents)
}

extern "win64" fn container(reference: Address) -> usize {
    about(reference, |thing| usize::from(thing.has_container))
}

extern "win64" fn is_near(_: Address, reference: Address) -> bool {
    about(reference, |thing| thing.is_near)
}

extern "win64" fn lock_of(reference: Address) -> Address {
    let is_locked = about(reference, |thing| thing.is_locked);
    let lock = memory(0x20);
    set(lock, 0x10, u8::from(is_locked));
    if is_locked || place_of(reference) == 0 { lock } else { ptr::null_mut() }
}

extern "win64" fn is_ash_pile(reference: Address) -> bool {
    place_of(reference) == 3
}

/// `ExtraDataList::GetAshPileRef`
extern "win64" fn who_burned(_: Address, into: Address) -> Address {
    set(into, 0, NUMBERS[0]);
    into
}

extern "win64" fn workshop(_: Address) -> usize {
    answer(|answers| if answers.workshop_of_benches { answers.references[2] } else { 0 })
}

extern "win64" fn companion() -> usize {
    answer(|answers| usize::from(answers.is_commanding))
}

/// The function of a thing, or of its form, that says whether it has a label.
extern "win64" fn has_label(labelled: Address, label: usize, _: Address) -> bool {
    // A form has its labels at one place, and a reference at another. Both say here whose they are.
    let reference: Address = get(labelled, 8);
    let [frame, refuses] = answer(|answers| answers.labels);
    about(reference, |thing| if label == frame { thing.is_frame } else { label == refuses && thing.refuses })
}

extern "win64" fn frame_label() -> usize {
    answer(|answers| answers.labels[0])
}

/// The function of somebody that says whether they fight, which is asked of the player.
extern "win64" fn is_fighting(_: Address) -> bool {
    answer(|answers| answers.is_fighting)
}

extern "win64" fn wears_power_armor(_: Address) -> bool {
    answer(|answers| answers.wears_power_armor)
}

/// `UI::GetMenuOpen`
extern "win64" fn is_menu_open(_: Address, menu: Address) -> bool {
    assert_eq!(text(get(menu, 0)), "SitWaitMenu");
    answer(|answers| answers.is_sitting)
}

extern "win64" fn is_menu_coming(_: Address, _: Address, _: u32) -> bool {
    answer(|answers| answers.is_menu_coming)
}

/// `BSInputEnableManager::UserEventEnabled`. The buttons and the list ask for different ones, which are the same here.
extern "win64" fn may_press(_: Address, actions: u32) -> bool {
    assert!(matches!(actions, 0x4 | 0xc), "{actions:#x}");
    answer(|answers| answers.may_press)
}

extern "win64" fn may_use(_: Address, _: u32) -> bool {
    answer(|answers| answers.may_use)
}

extern "win64" fn name_of(reference: Address) -> *const c_char {
    [c"Safe", c"Somebody dead", c"The Workshop"][place_of(reference)].as_ptr()
}

extern "win64" fn copy_choices(_: Address, into: Address) {
    answer(|answers| super::sights::put_choices(into, &answers.choices));
}

extern "win64" fn has_any(reference: Address, _: bool, _: bool) -> i32 {
    about(reference, |thing| i32::from(thing.has_any))
}

extern "win64" fn has_core(reference: Address) -> bool {
    if answer(|answers| answers.references.contains(&(reference as usize))) {
        about(reference, |thing| thing.has_core)
    } else {
        answer(|answers| answers.player_has_core)
    }
}

/// `HUDQuickContainerDataModel::AddTempDroppedItems`, by its loop over what somebody dropped.
extern "win64" fn add_dropped(extra: Address, visitor: Address) {
    let has_dropped = about(get(extra, 0x20), |thing| thing.has_dropped);
    note(format!("adds to {}", letter(get(extra, 0x20))));
    set(get(visitor, 8), 0, has_dropped);
}

// The game's list of entries.
const ENTRIES: usize = 0x60;
const COUNT: usize = 0x70;

/// `InventoryUserUIInterface::ClearEntries`. The entries here are not the game's own.
extern "win64" fn clear_entries(interface: Address) {
    set(interface, ENTRIES, 0_usize);
    set(interface, COUNT, 0_u32);
}

/// `InventoryUserUIInterface::Reset`
extern "win64" fn reset_entries(interface: Address) {
    /// The number of no reference.
    const NOBODY: usize = 0x1_438c_ce04;
    clear_entries(interface);
    // SAFETY: a number in the image.
    set(interface, 0x58, unsafe { (NOBODY as *const u32).read() });
    set(interface, 0x78, true);
}

/// What the game does with each kind of things in a container. Here there is only one, which adds all entries.
extern "win64" fn add_entries(visitor: Address, item: Address) -> u32 {
    let interface: Address = get(visitor, 8);
    let reference: Address = get(item, 0);
    let count = about(reference, |thing| thing.entries);
    let entries = memory(count * 0x20);
    for place in 0..count {
        let entry = entries.wrapping_byte_add(place * 0x20);
        // A number for the kind, and one stack with the number 0.
        set(entry, 0, place as u32 + 1);
        set(entry, 8, 0x8000_0000_u32);
        set(entry, 0x18, 1_u32);
    }
    set(interface, ENTRIES, entries);
    set(interface, COUNT, count as u32);
    note(format!("lists {}", letter(reference)));
    1
}

extern "win64" fn is_entry(entry: Address) -> bool {
    get::<u32>(entry, 0) != 0
}

/// `InventoryItemDisplayData::InventoryItemDisplayData`
extern "win64" fn show_entry(into: Address, _: Address, entry: Address) -> Address {
    let number: u32 = get(entry, 0);
    set(into, 0, exact_name(&format!("Thing {number}")));
    set(into, 8, [number * 3, 0, 1 << 9]);
    set(into, 0x14, [false, false, number.is_multiple_of(2), false]);
    into
}

/// The copy of an entry, which shares nothing with the other.
extern "win64" fn copy_handle(into: Address, from: Address) -> Address {
    set(into, 0, get::<u32>(from, 0));
    into
}

extern "win64" fn nothing() -> usize {
    0
}

fn letter(reference: Address) -> char {
    ['A', 'B', 'W'][place_of(reference)]
}

/// Makes functions of the game that do something, in our words.
macro_rules! deeds {
    ($($name:ident($($argument:ident: $type:ty),*) $text:expr;)*) => {$(
        extern "win64" fn $name($($argument: $type),*) -> usize {
            note($text);
            0
        }
    )*};
}
deeds! {
    remove_dropped(reference: Address) format!("removes from {}", letter(reference));
    close(reference: Address) format!("closes {}", letter(reference));
    push_mode(mode: Address) { assert_eq!(text(get(mode, 0)), "ActivateTypeMode"); "mode on".to_owned() };
    pop_mode(mode: Address) { assert_eq!(text(get(mode, 0)), "ActivateTypeMode"); "mode off".to_owned() };
    count_menu(_ui: Address, is_open: bool) format!("menu {is_open}");
    add_keys(_map: Address, context: u32) format!("keys {context} on");
    remove_keys(_map: Address, context: u32) format!("keys {context} off");
    refuse(_sound: Address, _is_menu: bool) "refuses".to_owned();
    open_workshop(_context: Address, reference: Address) format!("workshop {}", letter(reference));
    use_target(_player: Address) "uses".to_owned();
    lock_controls(_player: Address, name: *const c_char, actions: u32) {
        assert_eq!((super::world::text_at(name).as_str(), actions), ("PowerArmorQuickContainerMenu", 0x924));
        "locks controls".to_owned()
    };
    give_core(_model: Address, reference: Address) {
        // What it does at its end, as was read in its code.
        lock(&DEEDS).push(format!("gives {} a core", letter(reference)));
        "locks controls".to_owned()
    };
    open_menu(reference: Address, mode: u32, is_lid_moved: bool) {
        assert!(!is_lid_moved);
        format!("menu of {} for {mode}", letter(reference))
    };
    choose(_manager: Address, place: u32) { assert_eq!(place, 1); "chooses".to_owned() };
}

/// `HUDQuickContainerDataModel::TakeSelectedItem`, which has a test of its own in `item_cards`.
extern "win64" fn take(model: Address) {
    const COUNT: usize = 0x220;
    const IS_STALE: usize = 0x228;
    const CHOSEN: usize = 0x274;
    const WAS_USED: usize = 0x282;
    // If the list got shorter while its container was locked, the original reads beyond the end. The port takes nothing.
    // If the list was empty before that, the original may have chosen nothing: see `Scene::compare`.
    if get::<i32>(model, CHOSEN).max(0) < get(model, COUNT) {
        note("takes".to_owned());
        set(model, WAS_USED, true);
        // The game hears that something is gone from the container.
        set(model, IS_STALE, true);
    }
}

fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    unsafe {
        Replaced::new(
            game,
            [
                // What registers for events, as in `sights`.
                (0x1_4043_5220, nothing as *const c_void),
                (0x1_4043_52e0, nothing as *const c_void),
                (0x1_4043_54a0, nothing as *const c_void),
                (0x1_405d_12a0, nothing as *const c_void),
                (0x1_40aa_5400, nothing as *const c_void),
                // Facts.
                (0x1_401f_2ce0, is_workshop as *const c_void),
                (0x1_4040_c6d0, is_blocked as *const c_void),
                (0x1_412c_0c10, has_ingredients as *const c_void),
                (0x1_4047_c800, is_used_by_others as *const c_void),
                (0x1_4031_5370, works_in_fight as *const c_void),
                (0x1_4047_c9a0, is_furniture as *const c_void),
                (0x1_4031_51f0, is_bench as *const c_void),
                (0x1_4047_f770, is_own as *const c_void),
                (0x1_4008_b100, is_no_crime as *const c_void),
                (0x1_4008_ef30, is_only_for_parents as *const c_void),
                (0x1_4040_11f0, container as *const c_void),
                (0x1_40eb_71f0, is_near as *const c_void),
                (0x1_4048_0070, nothing as *const c_void),
                (0x1_4047_fee0, lock_of as *const c_void),
                (0x1_4040_bbf0, is_ash_pile as *const c_void),
                (0x1_4008_db30, who_burned as *const c_void),
                (0x1_401f_5800, workshop as *const c_void),
                (0x1_40eb_5ce0, companion as *const c_void),
                (0x1_401e_29d0, frame_label as *const c_void),
                (0x1_409c_c980, wears_power_armor as *const c_void),
                (0x1_4204_2160, is_menu_open as *const c_void),
                (0x1_4204_cd20, is_menu_coming as *const c_void),
                (0x1_41b2_0ce0, may_press as *const c_void),
                (0x1_41b2_0d70, may_use as *const c_void),
                (0x1_4040_b760, name_of as *const c_void),
                (0x1_4008_a430, nothing as *const c_void),
                (0x1_40b7_b690, copy_choices as *const c_void),
                (0x1_403f_b4e0, has_any as *const c_void),
                (0x1_409c_b2b0, has_core as *const c_void),
                (0x1_40a9_8470, add_dropped as *const c_void),
                // The list, without what the player wears. `GetInventoryItemCount` only decides about the order.
                (0x1_403f_b5f0, nothing as *const c_void),
                (0x1_40af_0410, make_sorter as *const c_void),
                (0x1_40ae_d4c0, clear_entries as *const c_void),
                (0x1_40ae_d4e0, reset_entries as *const c_void),
                (0x1_412b_9820, nothing as *const c_void),
                (0x1_403f_c990, nothing as *const c_void),
                (0x1_40a9_6230, add_entries as *const c_void),
                (0x1_401a_3730, is_entry as *const c_void),
                (0x1_401a_3480, copy_handle as *const c_void),
                (0x1_401a_3530, nothing as *const c_void),
                (0x1_40ae_cec0, show_entry as *const c_void),
                // Deeds.
                (0x1_403f_c730, remove_dropped as *const c_void),
                (0x1_40a9_34b0, close as *const c_void),
                (0x1_40ae_1ff0, push_mode as *const c_void),
                (0x1_40ae_2030, pop_mode as *const c_void),
                (0x1_4204_2050, count_menu as *const c_void),
                (0x1_41b2_85a0, add_keys as *const c_void),
                (0x1_41b2_8690, remove_keys as *const c_void),
                (0x1_40a9_2810, take as *const c_void),
                (0x1_40c8_e910, nothing as *const c_void),
                (0x1_412b_e3f0, refuse as *const c_void),
                (0x1_401f_8830, nothing as *const c_void),
                (0x1_401e_f1d0, open_workshop as *const c_void),
                (0x1_40ea_cf30, use_target as *const c_void),
                (0x1_403f_7520, lock_controls as *const c_void),
                (0x1_40a9_2d60, give_core as *const c_void),
                (0x1_4126_4f40, open_menu as *const c_void),
                (0x1_40b7_b4d0, choose as *const c_void),
            ],
        )
    }
}

/// The port's things, which are the same as the game's.
struct Things {
    answers: Answers,
    keys: [ReferenceKey; 3],
    deeds: Vec<String>,
    /// What was done with the things at once.
    changes: Vec<String>,
}

impl Things {
    fn letter(&self, key: ReferenceKey) -> char {
        ['A', 'B', 'W'][self.place(key)]
    }

    fn place(&self, key: ReferenceKey) -> usize {
        self.keys.iter().position(|other| *other == key).unwrap()
    }

    fn thing(&self, key: ReferenceKey) -> &Thing {
        &self.answers.things[self.place(key)]
    }

    fn note(&mut self, deeds: Vec<Deed>) {
        if deeds.iter().any(|deed| matches!(deed, Deed::Exchange(_))) {
            // All of them are about taking something.
            self.deeds.push("takes".to_owned());
            return;
        }
        for deed in deeds {
            let mut words = match deed {
                Deed::AddKeys(context) => vec![format!("keys {} on", context as u32)],
                Deed::RemoveKeys(context) => vec![format!("keys {} off", context as u32)],
                Deed::SetListShown(is_shown) => {
                    vec![if is_shown { "mode on" } else { "mode off" }.to_owned(), format!("menu {is_shown}")]
                }
                Deed::Close(key) => vec![format!("closes {}", self.letter(key))],
                Deed::BlockPipboy => vec!["blocks".to_owned()],
                Deed::PlayRefusal => vec!["refuses".to_owned()],
                Deed::UseTarget => vec!["uses".to_owned()],
                Deed::LockControls => vec!["locks controls".to_owned()],
                Deed::OpenWorkshop(key) => vec![format!("workshop {}", self.letter(key))],
                Deed::OpenMenu(key, mode) => vec![format!("menu of {} for {}", self.letter(key), number(mode))],
                Deed::GiveCore { frame, .. } => vec![format!("gives {} a core", self.letter(frame))],
                Deed::Use(_) | Deed::Exchange(_) | Deed::Alarm { .. } => panic!("only for taking: {deed:?}"),
            };
            self.deeds.append(&mut words);
        }
    }
}

/// The number of a mode of the menu for containers.
fn number(mode: Mode) -> u32 {
    mode as u32
}

impl Inventory for Things {
    fn add_dropped(&mut self, container: ReferenceKey) -> bool {
        self.changes.push(format!("adds to {}", self.letter(container)));
        self.thing(container).has_dropped
    }

    fn remove_dropped(&mut self, container: ReferenceKey) {
        self.changes.push(format!("removes from {}", self.letter(container)));
    }

    fn list(&mut self, inventory: ReferenceKey, list: &mut List) {
        self.changes.push(format!("lists {}", self.letter(inventory)));
        let count = self.thing(inventory).entries;
        fill(list, count);
    }

    fn show(&self, _: ReferenceKey, entry: &Entry) -> Option<Shown> {
        let number = entry.object.0;
        Some(Shown {
            name: format!("Thing {number}"),
            count: number * 3,
            wearing: Wearing::No,
            pages: Pages::MISC,
            is_favorite: false,
            is_legendary: false,
            is_tagged: number.is_multiple_of(2),
            is_better: false,
        })
    }

    fn has_any(&self, container: ReferenceKey) -> bool {
        self.thing(container).has_any
    }

    fn count(&self, _: ReferenceKey, _: &Entry) -> u32 {
        1
    }

    fn lying(&self, _: ReferenceKey, _: &Entry) -> Option<FormId> {
        None
    }

    fn steal_value(&self, _: ReferenceKey, _: &Entry, _: u32) -> u32 {
        0
    }

    fn best_core(&self) -> Option<(FormId, u16)> {
        self.answers.player_has_core.then_some((FormId(0x75fe4), 0))
    }

    fn has_core(&self, frame: ReferenceKey) -> bool {
        self.thing(frame).has_core
    }
}

/// Junk with this number.
fn form(number: u32) -> Form<MiscItem> {
    Form { id: FormId(number), ..Form::default() }
}

/// Makes a list with so many entries, whose kinds have the numbers from 1.
fn fill(list: &mut List, count: usize) {
    use f4_ui::items::{Object, Thing, Worn};
    use f4_world::item::Item;

    let forms: Vec<Form<MiscItem>> = (1..=count as u32).map(form).collect();
    let item = Item::default();
    let things: Vec<_> = forms
        .iter()
        .map(|form| Thing {
            object: Object::Misc(form),
            stack: 0,
            count: 1,
            item: &item,
            assembly: None,
            worn: Worn::empty(),
            is_worn_again: false,
            is_temporary: false,
            is_needed_by_quest: false,
            is_safe_from_thieves: false,
            has_reference: false,
            is_loose_part: false,
            name: "".into(),
            weight: 0.0,
            load: 0.0,
            price: 0,
        })
        .collect();
    let rules = Rules {
        is_shown: &|_| true,
        looks_same: &|_, _| true,
        compare: &|one, other| one.object.id().cmp(&other.object.id()),
    };
    list.fill(&things, &rules);
}

/// `ItemChangeComparator`, whose list of worn armor is empty. Nothing is sorted here.
extern "win64" fn make_sorter(sorter: Address) -> Address {
    set(sorter, 0, [0_u64; 3]);
    sorter
}

/// What the list shows, in words.
#[derive(Debug, PartialEq)]
struct View {
    places: [u32; 2],
    texts: [String; 3],
    chosen: i32,
    kind: u32,
    /// Whether the perk's button works, whether the container is new, has dropped things, is locked, whether the first
    /// button works and the second, whether the size has to fit, and whether the container was used.
    flags: [bool; 8],
    lines: Vec<(String, [u32; 3], [bool; 4])>,
}

struct Scene {
    model: Address,
    world: World,
    references: [Address; 4],
    manager: Address,
    keys: [ReferenceKey; 3],
    keeper: Keeper,
    things: Things,
    /// What one looks at, by its place among the references.
    picked: Option<usize>,
    situation: Situation,
    holds_something: bool,
    choices: Vec<Choice<()>>,
}

impl Scene {
    fn new() -> Self {
        /// Where the game has what shows the choices, and the label of companions with whom one cannot trade.
        const MANAGER: usize = 0x1_45a6_5b00;
        const REFUSES: usize = 0x1_458d_f0e8;

        let mut world = World::new(Given::default());
        let model = memory(0x5b0);
        call!(0x1_40ab_6100, (Address) -> Address, model);
        let manager = memory(0x100);
        world.set_global(MANAGER, manager as u64);
        let labels = [memory(0x30) as usize, memory(0x30) as usize];
        world.set_global(REFUSES, labels[1] as u64);

        let table = memory(0x800);
        set(table, 0x600, is_dead as *const c_void);
        let label_table = memory(0x20);
        set(label_table, 8, has_label as *const c_void);
        let references = NUMBERS.map(|number| {
            let (reference, base, extra, list) = (memory(0x600), memory(0x200), memory(0x30), memory(0x90));
            set(reference, 0, table);
            // The form number, by which the game says who got something.
            set(reference, 0x14, number);
            set(reference, 0x50, label_table);
            set(reference, 0x58, reference);
            set(reference, 0xe0, base);
            set(base, 0xd8, label_table);
            set(base, 0xe0, reference);
            set(extra, 0x20, reference);
            set(reference, 0x100, extra);
            // A list of things with a single kind, which stands for all.
            let item = memory(0x10);
            set(item, 0, reference);
            set(list, 0x58, item);
            set(list, 0x68, 1_u32);
            set(reference, 0xf8, list);
            give_handle(reference, number);
            reference
        });
        set(world.player, 0x14, 0x14_u32);
        let player_table: Address = get(world.player, 0);
        set(player_table, 0x7f0, is_fighting as *const c_void);

        let mut all_keys = SlotMap::with_key();
        let keys = [(); 3].map(|()| all_keys.insert(()));
        let references_there = references.map(|reference| reference as usize);
        let answers =
            Answers { references: references_there, labels, may_press: true, may_use: true, ..Answers::default() };
        let things = Things { answers, keys, deeds: Vec::new(), changes: Vec::new() };
        Self {
            model: model.wrapping_byte_add(MODEL),
            world,
            references,
            manager,
            keys,
            keeper: Keeper::default(),
            things,
            picked: None,
            situation: Situation::default(),
            holds_something: false,
            choices: Vec::new(),
        }
    }

    fn some_thing(&self, random: &mut Random) -> Thing {
        let base = one_of(
            &[
                Thing::CONTAINER,
                Thing::CONTAINER,
                Thing::PERSON,
                Thing::PERSON,
                Thing::FURNITURE,
                Thing::FURNITURE,
                Thing::TERMINAL,
                Thing::ACTIVATOR,
            ],
            random,
        );
        let is_person = base == Thing::PERSON && !once_in(8, random);
        let is_furniture = base == Thing::FURNITURE;
        let is_bench = is_furniture && once_in(2, random);
        Thing {
            base,
            is_person,
            is_companion: is_person && once_in(3, random),
            is_dead: !once_in(5, random),
            refuses: once_in(8, random),
            is_frame: is_furniture && once_in(3, random),
            is_bench,
            is_armor_bench: is_furniture && once_in(3, random),
            is_workshop: base == Thing::ACTIVATOR && once_in(2, random),
            is_own: once_in(2, random),
            is_no_crime: once_in(4, random),
            is_locked: once_in(5, random),
            has_container: !once_in(12, random),
            is_used_by_others: once_in(5, random),
            is_blocked: once_in(8, random),
            is_destroyed: once_in(12, random),
            is_only_for_parents: once_in(12, random),
            is_near: once_in(2, random),
            has_ingredients: !once_in(3, random),
            works_in_fight: once_in(2, random),
            has_core: once_in(2, random),
            has_any: !once_in(6, random),
            has_dropped: once_in(3, random),
            entries: one_of(&[0, 1, 2, 3, 4, 5, 6, 7, 9, 14], random),
        }
    }

    fn set_thing(&mut self, place: usize, thing: Thing) {
        let (reference, base) = (self.references[place], get::<Address>(self.references[place], 0xe0));
        set(reference, 0x1a, if thing.is_person { 0x41_u8 } else { 0x40 });
        set(reference, 0x10, u32::from(thing.is_destroyed) << 23);
        set(reference, 0x2d0, u32::from(thing.is_companion) << 26);
        set(base, 0x1a, thing.base);
        set(base, 0x100, thing.is_bench);
        set(base, 0x178, if thing.is_armor_bench { 8_u8 } else { 2 });
        self.things.answers.things[place] = thing;
    }

    /// Changes something at random.
    fn change(&mut self, random: &mut Random) {
        match random.below(16) {
            0..=3 => {
                self.picked = [None, Some(0), Some(0), Some(1), Some(1), Some(3)][random.below(6) as usize];
                let is_known = self.picked.is_some() || once_in(2, random);
                let sink = self.model.wrapping_byte_add(0x140);
                set(sink, 8, self.picked.map_or(0, |place| NUMBERS[place]));
                set(sink, 0x40, is_known);
            }
            4..=7 => {
                let place = random.below(3) as usize;
                let thing = self.some_thing(random);
                // Who is burned is a person, and the workshop is a thing for itself.
                self.set_thing(place, thing);
            }
            8 => {
                // Something in the list is gone or new.
                let place = random.below(3) as usize;
                self.things.answers.things[place].entries = random.below(12) as usize;
                let numbers = [0, NUMBERS[place], 0x14, 99];
                let (from, to) = (one_of(&numbers, random), one_of(&numbers, random));
                let event = memory(0x20);
                set(event, 0, [from, to]);
                call!(0x1_40a9_1760, (Address, Address), self.model.wrapping_byte_add(0x28), event);
                let player = self.player_key();
                let key = |number: u32| match number {
                    0x14 => Some(player),
                    _ => NUMBERS[..3].iter().position(|other| *other == number).map(|place| self.keys[place]),
                };
                self.keeper.note_moved(key(from), key(to), player);
            }
            9 => {
                let count = random.below(4) as usize;
                let text = |random: &mut Random| one_of(&["Hotwire", "Charm", "Eat"], random);
                let choice = |slot| {
                    let (text, is_enabled) = (text(random).into(), once_in(2, random));
                    Choice { slot, text, is_enabled, source: () }
                };
                self.choices = Slot::ALL.into_iter().take(count).map(choice).collect();
                // They are shown as soon as there are any.
                set(self.manager, 0xe0, count > 0);
                set(self.manager, 0xc0, count as u32);
                self.things.answers.choices =
                    self.choices.iter().map(|one| (CString::new(&*one.text).unwrap(), one.is_enabled)).collect();
            }
            10 => {
                let player = self.world.player;
                let gun = one_of(&[0_u32, 0, 0, 0, 5, 6, 7, 8], random);
                set(player, 0x134, gun << 14);
                self.situation.is_aiming = matches!(gun, 6 | 8);
                let grab = one_of(&[0_u32, 0, 0, 0, 1, 2], random);
                set(player, 0xce8, grab);
                self.situation.is_carrying = grab == 1;
                self.holds_something = grab != 0;
            }
            11 => {
                let is_in_pipboy = once_in(4, random);
                self.situation.is_in_pipboy = is_in_pipboy;
                set(self.model, 0x1a0, u32::from(is_in_pipboy));
                set(self.model, 0x1a1, is_in_pipboy || once_in(2, random));
            }
            12 => {
                let menu = one_of(GameMenu::ALL, random);
                let event = memory(0x10);
                set(event, 0, name(menu.text()));
                // Menus close after they open.
                for is_open in [true, false] {
                    set(event, 8, is_open);
                    call!(0x1_40a9_1570, (Address, Address), self.model.wrapping_byte_add(0x10), event);
                    self.keeper.note_menu(menu.name(), is_open);
                    self.compare_suppression();
                    if is_open && once_in(2, random) {
                        self.look();
                    }
                }
            }
            13 => {
                let count = if once_in(3, random) { 1 + random.below(3) } else { 0 };
                let modes: Vec<_> = (0..count).map(|_| one_of(HudMode::ALL, random)).collect();
                self.change_modes(&modes);
                self.compare_suppression();
            }
            14 => {
                let answers = &mut self.things.answers;
                answers.is_menu_coming = once_in(5, random);
                answers.is_sitting = once_in(4, random);
                answers.is_commanding = once_in(4, random);
                answers.is_fighting = once_in(3, random);
                answers.wears_power_armor = once_in(3, random);
                answers.player_has_core = once_in(2, random);
                answers.workshop_of_benches = once_in(2, random);
                answers.may_press = !once_in(5, random);
                answers.may_use = !once_in(5, random);
            }
            _ => {
                // The game loads, and the list goes.
                self.tell_answers();
                call!(0x1_40a9_1880, (Address), self.model.wrapping_byte_add(0x30));
                let deeds = self.keeper.clear(&mut self.things);
                self.things.note(deeds);
            }
        }
    }

    /// The player is somebody else than all containers.
    fn player_key(&self) -> ReferenceKey {
        ReferenceKey::default()
    }

    fn compare_suppression(&self) {
        assert_eq!(self.keeper.is_suppressed(), get::<bool>(self.model, 0x118));
    }

    fn tell_answers(&self) {
        *lock(&ANSWERS) = Some(self.things.answers.clone());
    }

    fn picked(&self) -> Option<Picked> {
        // A pile of ashes stands for who was burned.
        let place = self.picked? % 3;
        let thing = self.things.answers.things[place];
        let answers = &self.things.answers;
        let workshop = answers.things[2];
        let shares =
            thing.base == Thing::FURNITURE && answers.workshop_of_benches && !workshop.is_blocked && thing.is_bench;
        let inventory = if shares { 2 } else { place };
        let container = if thing.is_workshop {
            Container::Workshop
        } else if thing.is_furniture() {
            if thing.is_frame {
                Container::PowerArmor
            } else if thing.is_bench || thing.is_armor_bench {
                Container::Workbench
            } else {
                Container::Furniture
            }
        } else if thing.is_person {
            Container::Person { is_companion: thing.is_companion }
        } else {
            Container::Other
        };
        let what = match thing.base {
            Thing::CONTAINER => What::Container { is_locked: thing.is_locked },
            Thing::PERSON if thing.is_person => What::Person { is_dead: thing.is_dead, refuses: thing.refuses },
            Thing::TERMINAL => What::Terminal,
            _ => What::Other,
        };
        Some(Picked {
            container: self.keys[place],
            inventory: self.keys[inventory],
            name: ["Safe", "Somebody dead", "The Workshop"][place].into(),
            kind: Kind::of(container, thing.is_own, thing.is_no_crime),
            candidate: Candidate {
                what,
                has_container: thing.has_container,
                is_worn_by_others: thing.is_frame && thing.is_used_by_others,
                is_blocked: thing.is_blocked,
                is_armor_bench: thing.is_furniture() && thing.is_bench && thing.is_armor_bench,
                is_destroyed: thing.is_destroyed,
                is_only_for_parents: thing.is_only_for_parents,
                is_near: thing.is_near,
            },
            is_locked: thing.is_locked,
            is_inventory_locked: answers.things[inventory].is_locked,
            is_actor: thing.is_person,
            is_useless_in_fight: answers.is_fighting && thing.is_furniture() && !thing.works_in_fight,
            has_ingredients: thing.has_ingredients,
        })
    }

    fn now(&self) -> Now {
        let answers = &self.things.answers;
        Now {
            situation: Situation {
                is_commanding: answers.is_commanding,
                is_menu_coming: answers.is_menu_coming,
                ..self.situation
            },
            may_press: answers.may_press,
            may_use: answers.may_use,
            holds_something: self.holds_something,
            is_in_menu: false,
            is_sitting: answers.is_sitting,
            wears_power_armor: answers.wears_power_armor,
        }
    }

    /// The HUD says that the player does something else.
    fn change_modes(&mut self, modes: &[HudMode]) {
        let (event, list) = (memory(8), memory(0x18));
        let names: Vec<_> = modes.iter().map(|mode| name(mode.text())).collect();
        set(event, 0, list);
        set(list, 0, names.as_ptr());
        set(list, 0x10, names.len() as u32);
        // `ProcessEvent` for a `HUDModeEvent`
        call!(0x1_40a9_1600, (Address, Address) -> u32, self.model.wrapping_byte_add(0x18), event);
        self.keeper.set_fitting(Part::ActivatePrompt.shown().is_shown(modes));
    }

    /// Lets both look again.
    fn look(&mut self) {
        self.tell_answers();
        call!(0x1_40a9_03a0, (Address), self.model);
        let (mut keeper, mut things) = (std::mem::take(&mut self.keeper), self.take_things());
        let (picked, now) = (self.picked(), self.now());
        let deeds = keeper.look(picked.as_ref(), &now, &self.choices, &mut things);
        things.note(deeds);
        (self.keeper, self.things) = (keeper, things);
    }

    fn take_things(&self) -> Things {
        let Things { deeds, changes, .. } = &self.things;
        Things { answers: self.things.answers.clone(), keys: self.keys, deeds: deeds.clone(), changes: changes.clone() }
    }

    fn press(&mut self, random: &mut Random) -> bool {
        let action = one_of(
            &[
                "QCTakeItem",
                "QCTakeItem",
                "QuickContainerUp",
                "QuickContainerDown",
                "QuickContainerDown",
                "QuickContainerDown",
                "QCOpenTransferMenu",
                "QuickContainerPerk",
                "Activate",
            ],
            random,
        );
        let holds = [(1.0, 0.0), (1.0, 0.0), (1.0, 0.31), (1.0, 0.33), (1.0, 0.36), (1.0, 0.4), (0.0, 0.1), (0.0, 0.5)];
        let (value, held) = one_of(&holds, random);
        self.tell_answers();
        let (event, _) = button_event(action, value, held);
        let is_wanted = call!(0x1_40a9_1080, (Address, Address) -> bool, self.model, event);
        if is_wanted {
            call!(0x1_40a9_11d0, (Address, Address), self.model, event);
        }
        let is_taken = get::<u32>(event, 0x24) == 1;

        const LATER_REPEAT: f32 = 0.05;
        let press = Press { device: Device::Keyboard, button: Button(0), value, held };
        let (mut keeper, mut things) = (std::mem::take(&mut self.keeper), self.take_things());
        let now = self.now();
        let pressed = keeper.press(Name::new(action), &press, &now, LATER_REPEAT, &mut things);
        things.note(pressed.deeds);
        if pressed.is_perk_used {
            things.deeds.push("chooses".to_owned());
        }
        (self.keeper, self.things) = (keeper, things);
        assert_eq!(pressed.is_taken, is_taken, "{action} {value} {held}");
        is_taken
    }

    fn view_there(&self) -> Option<View> {
        const STATE: usize = 0x48;
        let state = self.model.wrapping_byte_add(STATE);
        get::<bool>(state, 0xb8).then(|| {
            let items = if get::<u32>(state, 0) & 1 << 31 != 0 { state.wrapping_byte_add(8) } else { get(state, 8) };
            let line = |place: usize| {
                let item = items.wrapping_byte_add(place * 0x18);
                (text(get(item, 0)), get(item, 8), get(item, 0x14))
            };
            View {
                places: get(state, 0x88),
                texts: [0x98, 0x90, 0xa0].map(|offset| text(get(state, offset))),
                chosen: get(state, 0xa8),
                kind: get(state, 0xac),
                flags: get(state, 0xb0),
                lines: (0..get::<u32>(state, 0x80) as usize).map(line).collect(),
            }
        })
    }

    fn view_here(&self) -> Option<View> {
        let contents = self.keeper.contents.get()?;
        let number = |key| NUMBERS[self.things.place(key)];
        let line = |shown: &Shown| {
            let numbers = [shown.count, shown.wearing as u32, shown.pages.bits()];
            (shown.name.clone(), numbers, [shown.is_legendary, shown.is_favorite, shown.is_tagged, shown.is_better])
        };
        Some(View {
            places: [number(contents.container), number(contents.inventory)],
            texts: [
                contents.name.to_string(),
                contents.button.to_owned(),
                Arc::clone(&contents.perk_button).to_string(),
            ],
            chosen: contents.chosen.map_or(-1, |line| line as i32),
            kind: Kind::ALL.iter().position(|kind| *kind == contents.kind).unwrap() as u32,
            flags: [
                contents.is_perk_enabled,
                contents.is_new,
                contents.has_dropped,
                contents.is_locked,
                contents.is_enabled,
                contents.is_menu_enabled,
                contents.fits_anew,
                contents.is_used,
            ],
            lines: contents.lines.iter().map(line).collect(),
        })
    }

    /// What both did since this was last asked has to be the same.
    fn compare(&mut self, what: &str) -> Vec<String> {
        let ours = std::mem::take(&mut self.things.deeds);
        let changes = std::mem::take(&mut self.things.changes);
        let theirs = std::mem::take(&mut *lock(&DEEDS));
        // The port does this at once, and says the rest at the end.
        let is_change = |deed: &String| ["adds", "removes", "lists"].iter().any(|start| deed.starts_with(start));
        let (theirs_at_once, mut theirs): (Vec<_>, Vec<_>) = theirs.into_iter().partition(is_change);
        assert_eq!(changes, theirs_at_once, "{what}");
        // The game counts the menu only after it has changed the keys.
        sort_keys(&mut theirs);
        let blocks = ours.iter().any(|deed| deed == "blocks");
        assert_eq!(blocks, get::<bool>(self.model, 0x130), "{what}");
        set(self.model, 0x130, false);
        let mut expected = ours.clone();
        expected.retain(|deed| deed != "blocks");
        assert_eq!(expected, theirs, "{what}");
        let (here, mut there) = (self.view_here(), self.view_there());
        if let Some(there) = there.as_mut().filter(|there| there.lines.iter().any(|line| line.0 == "$LockedContainer"))
            && there.chosen == -1
            && self.things.answers.may_press
        {
            // In an empty list, the original chooses nothing and the first line in turns. One can only see that if it is
            // locked afterwards.
            there.chosen = 0;
        }
        assert_eq!(here, there, "{what}");
        ours.into_iter().chain(changes).collect()
    }
}

/// Puts each `menu` in front of the keys that the game changes before it, behind its mode.
fn sort_keys(deeds: &mut [String]) {
    for place in 1..deeds.len() {
        let is_swapped = deeds[place].starts_with("menu t") || deeds[place].starts_with("menu f");
        if is_swapped && deeds[place - 1].starts_with("keys") {
            deeds.swap(place - 1, place);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_list_does_the_same() {
    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    lock(&DEEDS).clear();
    for round in 0..cases(2_000) {
        // A round that fails can be made again alone.
        let random = &mut Random::new(round);
        let mut scene = Scene::new();
        scene.change_modes(&[]);
        for place in 0..3 {
            let thing = scene.some_thing(random);
            scene.set_thing(place, thing);
        }
        for step in 0..60 {
            let what = format!("round {round}, step {step}");
            if scene.keeper.contents.get().is_some() && !once_in(4, random) {
                for _ in 0..1 + random.below(3) {
                    scene.press(random);
                }
            } else {
                scene.change(random);
            }
            scene.look();
            for deed in scene.compare(&what) {
                *seen.entry(deed).or_default() += 1;
            }
            if let Some(contents) = scene.keeper.contents.get() {
                *seen.entry(format!("{:?}", contents.kind)).or_default() += 1;
                *seen.entry(format!("chosen {:?}", contents.chosen)).or_default() += 1;
            }
            let container = random.below(3) as usize;
            let number = memory(4);
            set(number, 0, NUMBERS[container]);
            let is_suppressed = call!(0x1_40a9_3220, (Address, Address) -> bool, scene.model, number);
            assert_eq!(scene.keeper.allows_menu(scene.keys[container]), !is_suppressed, "{what}");
        }
    }
    println!("{seen:#?}");
    for deed in [
        "takes",
        "refuses",
        "chooses",
        "uses",
        "blocks",
        "locks controls",
        "workshop A",
        "gives A a core",
        "lists W",
        "removes from A",
        "closes B",
        "keys 28 on",
        "keys 28 off",
        "menu of W for 6",
        "menu of A for 8",
        "chosen Some(4)",
        "chosen None",
    ] {
        assert!(seen.get(deed).is_some_and(|count| *count > 3), "{deed}");
    }
    assert!(Kind::ALL.iter().all(|kind| seen.get(&format!("{kind:?}")).is_some_and(|count| *count > 50)));
}
