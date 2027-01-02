//! The made-up world in the memory of the game.

use std::{
    alloc::{Layout, alloc_zeroed},
    cell::RefCell,
    collections::HashMap,
    ffi::{CString, c_void},
};

use f4_gameplay::quests::ObjectiveState;
use f4_oracle::game::Game;

use super::{notes, stand_ins};
use crate::facts::{self, kind};

/// How large an object is, and what its address is a multiple of. So whoever gets a part of one finds the whole.
const SIZE: usize = 0x2000;

/// Where everything has its flags, number and type.
pub const FLAGS: usize = 0x10;
const NUMBER: usize = 0x14;
const TYPE: usize = 0x1a;

/// Fields of references and actors.
pub const COUNTED: usize = 0x20;
const ANIMATED: usize = 0x48;
const VALUES: usize = 0x58;
const CELL: usize = 0xb8;
const POSITION: usize = 0xd0;
pub const BASE: usize = 0xe0;
const INVENTORY: usize = 0xf8;
const EXTRA: usize = 0x100;
pub const MAGIC_TARGET: usize = 0x110;
const STATE: usize = 0x128;
const LIFE: usize = 0x130;
pub const ACTOR_FLAGS: usize = 0x2d0;
const PROCESS: usize = 0x300;
const CONTROLLER: usize = 0x328;
const MORE_FLAGS: usize = 0x43c;
const PLAYERS_OBJECTIVES: usize = 0x7d8;
/// A bit of it says that the player can take things that quests need.
pub const SHOWS_QUEST_ITEMS: usize = 0xdfc;

/// Parts of an object that do not belong to the game's layout of it.
const PARTS: usize = 0x1000;
pub const PROCESS_PART: usize = PARTS;
const EXTRA_PART: usize = PARTS + 0x100;
const CELL_PART: usize = PARTS + 0x200;
const INVENTORY_PART: usize = PARTS + 0x300;
const ITEMS_PART: usize = PARTS + 0x400;
/// What something casts with, one for each hand and one for what it casts at once.
pub const CASTERS: usize = PARTS + 0x800;
pub const CASTER_SIZE: usize = 0x10;
/// What is added to something that is no actor and can cast.
pub const EXTRA_CASTER: usize = CASTERS + 4 * CASTER_SIZE;
/// The controller of a fight, and where it notes that the fight ends soon.
const CONTROLLER_PART: usize = PARTS + 0xa00;
pub const ENDS_SOON: usize = CONTROLLER_PART + 0x189;
const LIST_PART: usize = PARTS + 0xc00;

/// Fields of quests.
pub const QUEST_DELAY: usize = 0xf0;
const QUEST_FLAGS: usize = 0xf4;
const QUEST_EVENT: usize = 0xf8;
const QUEST_INSTANCE: usize = 0x50;
const QUEST_STAGES: usize = 0x100;
const QUEST_OBJECTIVES: usize = 0x118;
const QUEST_STAGE: usize = 0x2b4;
/// Fields of topics: another object, whose first bit says that one can talk about it.
const TOPIC_DATA: usize = 0x38;
const TOPIC_PART: usize = PARTS;
pub const TOPIC_FLAGS: usize = TOPIC_PART + 0x20;

/// Types of forms that no condition asks about. All but the leveled lists and ammo have any number.
pub mod more {
    pub const AMMO: u8 = 0x2c;
    pub const LEVELED_PEOPLE: u8 = 0x2e;
    pub const LEVELED_ITEMS: u8 = 0x38;
    pub const LEVELED_SPELLS: u8 = 0x55;
    pub const SHADER: u8 = 0xb0;
    pub const REFERENCE_EFFECT: u8 = 0xb1;
    pub const ART: u8 = 0xb2;
    pub const MESSAGE: u8 = 0xb3;
    pub const TOPIC: u8 = 0xb4;
    pub const STYLE: u8 = 0xb5;
    pub const GLOBAL: u8 = 0xb6;
    pub const CELL: u8 = 0xb7;
}

thread_local! {
    static OBJECTS: RefCell<HashMap<u32, usize>> = RefCell::default();
    static NAMES: RefCell<HashMap<String, CString>> = RefCell::default();
}

/// The object with this number, or 0 for none. It is never freed.
pub fn address(number: u32) -> usize {
    if number == 0 {
        return 0;
    }
    OBJECTS.with_borrow_mut(|objects| {
        *objects.entry(number).or_insert_with(|| {
            let layout = Layout::from_size_align(SIZE, SIZE).unwrap();
            // SAFETY: the size is not 0, and the number has room.
            unsafe {
                let address = alloc_zeroed(layout).expose_provenance();
                write(address, NUMBER, number);
                address
            }
        })
    })
}

/// The number of the object that has this place, or 0 for none.
pub fn number(place: usize) -> u32 {
    // SAFETY: the callers have places in objects from here.
    if place == 0 { 0 } else { unsafe { read(whole(place), NUMBER) } }
}

/// The object that has this place.
pub fn whole(place: usize) -> usize {
    place & !(SIZE - 1)
}

/// How far into its object a place is.
pub fn part(place: usize) -> usize {
    place & (SIZE - 1)
}

/// # Safety
///
/// There must be a `T` at this place.
pub unsafe fn read<T: Copy>(address: usize, place: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + place) as *const T).read_unaligned() }
}

/// # Safety
///
/// There must be room for a `T` at this place, which nothing else uses now.
pub unsafe fn write<T>(address: usize, place: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + place) as *mut T).write_unaligned(value) };
}

/// A text that the game can keep as long as it wants.
pub fn text(text: String) -> *const c_void {
    NAMES.with_borrow_mut(|names| {
        let kept = names.entry(text).or_insert_with_key(|text| CString::new(text.as_str()).unwrap());
        kept.as_ptr().cast()
    })
}

// What both sides know. The keys are places of fields, or stand for themselves.

/// Types of what things are one of.
pub const BASES: [u8; 6] =
    [kind::WEAPON, more::AMMO, kind::TALKING_ACTIVATOR, kind::FURNITURE, kind::TERMINAL, kind::SPELL];

pub fn base(number: u32) -> u32 {
    let kind = if facts::is_actor(number) {
        kind::PERSON
    } else {
        BASES[facts::below(BASE, number, 1, BASES.len() as u32) as usize]
    };
    facts::numbered(kind, facts::below(BASE, number, 0, 3))
}

pub fn has_process(number: u32) -> bool {
    facts::below(PROCESS, number, 0, 5) != 0
}

pub fn fights(number: u32) -> bool {
    facts::whether(CONTROLLER, number, 0)
}

/// 3 for who is unconscious, 7 for who is down.
pub fn life(number: u32) -> u32 {
    [0, 3, 7][facts::below(LIFE, number, 0, 3) as usize]
}

pub fn flag(place: usize, number: u32, bit: u32) -> bool {
    facts::bits(place, number, 0) >> bit & 1 != 0
}

pub fn is_guard(number: u32) -> bool {
    flag(ACTOR_FLAGS, number, 30)
}

pub fn can_be_mounted(number: u32) -> bool {
    flag(MORE_FLAGS, number, 1)
}

pub fn is_disabled(number: u32) -> bool {
    facts::below(FLAGS, number, 11, 4) == 0
}

pub fn is_deleted(number: u32) -> bool {
    facts::below(FLAGS, number, 5, 4) == 0
}

pub fn race(person: u32) -> u32 {
    facts::form(0x1b8, person, 0, kind::RACE)
}

pub fn class(person: u32) -> u32 {
    facts::form(0x240, person, 0, kind::CLASS)
}

/// How many of a thing something has. It has all that it wears.
pub fn carried(by: u32, what: u32) -> u32 {
    facts::below(INVENTORY, by, what, 4)
}

/// The model and the shader that a magic effect shows by itself, or a visual effect.
pub fn look(effect: u32) -> [u32; 2] {
    [facts::form(0x108, effect, 0, more::ART), facts::form(0xa8, effect, 0, more::SHADER)]
}

/// The visual effect that a magic effect shows instead of its own.
pub fn visuals(effect: u32) -> u32 {
    facts::form(0x138, effect, 0, more::REFERENCE_EFFECT)
}

pub fn effect_flags(effect: u32) -> u32 {
    facts::below(0x30, effect, 0, 8)
}

pub fn quest_flags(quest: u32) -> u16 {
    facts::bits(QUEST_FLAGS, quest, 0) as u16
}

pub fn starts_with_event(quest: u32) -> bool {
    facts::whether(QUEST_EVENT, quest, 0)
}

/// What the records of quests have: the number of the stage that they have come to, all stages with the number of their
/// entries and whether they were there, and the objectives with what became of them.
pub fn stage(quest: u32) -> u16 {
    facts::below(QUEST_STAGE, quest, 0, 4) as u16 * 10
}

pub fn stages(quest: u32) -> Vec<(u16, u32, bool)> {
    let entries = |place| facts::below(QUEST_STAGES, quest, place, 4);
    (0..3).map(|place| (place as u16 * 10, entries(place), facts::whether(QUEST_STAGES, quest, place))).collect()
}

pub const STATES: [ObjectiveState; 6] = [
    ObjectiveState::Dormant,
    ObjectiveState::Displayed,
    ObjectiveState::Completed,
    ObjectiveState::CompletedDisplayed,
    ObjectiveState::Failed,
    ObjectiveState::FailedDisplayed,
];

/// The numbers of the objectives that every quest has.
pub const OBJECTIVES: [u16; 3] = [0, 10, 20];

pub fn objective(quest: u32, number: u16) -> u32 {
    facts::below(QUEST_OBJECTIVES, quest, number.into(), STATES.len() as u32)
}

pub fn instance(quest: u32) -> u32 {
    facts::below(QUEST_INSTANCE, quest, 0, 3)
}

/// The objectives that the player knows of: the quest, the number, for which time it is, and what became of it.
pub fn known_objectives() -> Vec<(u32, u16, u32, u32)> {
    let fact = |place, what, count| facts::below(PLAYERS_OBJECTIVES, place, what, count);
    let one = |place| {
        let quest = facts::numbered(kind::QUEST, fact(place / 3, 0, 3));
        (quest, OBJECTIVES[place as usize % 3], fact(place, 2, 3), fact(place, 3, STATES.len() as u32))
    };
    (0..fact(0, 4, 8)).map(one).collect()
}

/// Everybody whom the game looks at, in four lists by how close they are.
pub fn processed(level: u32) -> Vec<u32> {
    let of_level = |&number: &u32| facts::is_actor(number) && facts::below(0x40, number, 0, 5) == level;
    facts::references().filter(of_level).filter(|&number| number != facts::PLAYER).collect()
}

/// Goes to another world, and writes it into the memory of the game.
pub fn change_world(game: &Game, number: u32) {
    facts::set_world(number);
    let tables = stand_ins::tables();
    facts::references().for_each(|number| fill_reference(number, tables));
    let kinds = [
        kind::WEAPON,
        kind::TALKING_ACTIVATOR,
        kind::FURNITURE,
        kind::TERMINAL,
        kind::SPELL,
        kind::PERSON,
        kind::QUEST,
        kind::FACTION,
        kind::PACKAGE,
        kind::ACTOR_VALUE,
        kind::EFFECT,
        kind::PERK,
        kind::RACE,
        kind::CLASS,
        kind::IDLE,
        more::AMMO,
        more::LEVELED_PEOPLE,
        more::LEVELED_ITEMS,
        more::LEVELED_SPELLS,
        more::REFERENCE_EFFECT,
        more::SHADER,
        more::ART,
        more::MESSAGE,
        more::TOPIC,
        more::STYLE,
        more::GLOBAL,
        more::CELL,
    ];
    kinds.into_iter().flat_map(facts::forms).for_each(|number| fill_form(number, tables));
    fill_game(game);
}

/// Writes again what a command can have changed: what it is about, what it names, and what there is only once.
pub fn restore(game: &Game, named: impl IntoIterator<Item = u32>) {
    let tables = stand_ins::tables();
    for number in named.into_iter().filter(|&number| number != 0) {
        match facts::kind_of(number) {
            kind::ACTOR | kind::OBJECT => fill_reference(number, tables),
            _ => fill_form(number, tables),
        }
    }
    fill_game(game);
}

fn fill_reference(number: u32, tables: &stand_ins::Tables) {
    const COUNT: u32 = 0x300;
    let address = address(number);
    let is_actor = facts::is_actor(number);
    let field = |place| facts::bits(place, number, 0);
    let flags = facts::bits(FLAGS, number, 0) & !(1 << 11 | 1 << 5)
        | u32::from(is_disabled(number)) << 11
        | u32::from(is_deleted(number)) << 5;
    // SAFETY: an object has room for all fields of the player, who has the most, and for the parts behind them.
    unsafe {
        write(address, 0, tables.form);
        write(address, TYPE, facts::kind_of(number));
        write(address, FLAGS, flags);
        write(address, COUNTED, tables.counted);
        write(address, COUNTED + 8, COUNT);
        write(address, ANIMATED, tables.animated);
        write(address, VALUES, tables.values);
        write(address, CELL, address + CELL_PART);
        write(address, POSITION, number as f32);
        write(address, BASE, self::address(base(number)));
        write(address, EXTRA, address + EXTRA_PART);
        for source in 0..5 {
            write(address, CASTERS + source * CASTER_SIZE, tables.caster);
        }
        fill_inventory(address, number);
        if is_actor {
            write(address, MAGIC_TARGET, tables.target);
            write(address, STATE, tables.state);
            write(address, LIFE, life(number) << 17);
            write(address, ACTOR_FLAGS, field(ACTOR_FLAGS));
            write(address, MORE_FLAGS, field(MORE_FLAGS));
            write(address, PROCESS, if has_process(number) { address + PROCESS_PART } else { 0 });
            write(address, CONTROLLER, if fights(number) { address + CONTROLLER_PART } else { 0 });
            write(address, ENDS_SOON, false);
        }
    }
}

/// The lists of the game have their first entry at 0, and how many there are at 0x10.
unsafe fn write_list(address: usize, place: usize, first: usize, count: usize) {
    // SAFETY: the caller has room for a list.
    unsafe {
        write(address, place, first);
        write(address, place + 0x10, count as u32);
    }
}

/// # Safety
///
/// It has to be an object.
unsafe fn fill_inventory(address: usize, number: u32) {
    const ITEMS: usize = 0x58;
    const ITEM_SIZE: usize = 0x10;
    let things = [kind::WEAPON, more::AMMO].into_iter().flat_map(facts::forms);
    let things: Vec<_> = things.filter(|&what| carried(number, what) > 0).collect();
    // SAFETY: the parts have room for the few things that there are.
    unsafe {
        write(address, INVENTORY, address + INVENTORY_PART);
        write_list(address, INVENTORY_PART + ITEMS, address + ITEMS_PART, things.len());
        for (place, &what) in things.iter().enumerate() {
            write(address, ITEMS_PART + place * ITEM_SIZE, self::address(what));
        }
    }
}

fn fill_form(number: u32, tables: &stand_ins::Tables) {
    let address = address(number);
    // SAFETY: the object has room for all of these fields.
    unsafe {
        write(address, 0, tables.form);
        write(address, TYPE, facts::kind_of(number));
        match facts::kind_of(number) {
            kind::QUEST => fill_quest(address, number, tables),
            kind::SPELL => write(address, 0x68, tables.name),
            kind::FACTION | kind::PERK | more::MESSAGE | kind::TALKING_ACTIVATOR => write(address, 0x20, tables.name),
            kind::PERSON => {
                write(address, 0x70, facts::bits(0x70, number, 0));
                write(address, 0x1b8, self::address(race(number)));
                write(address, 0x240, self::address(class(number)));
            }
            kind::ACTOR_VALUE => {
                let flags: u32 = [1 << 2, 1 << 3, 1 << 26]
                    .into_iter()
                    .zip(0..)
                    .filter(|&(_, bit)| facts::below(0x16c, number, bit, 3) == 0)
                    .map(|(flag, _)| flag)
                    .sum();
                write(address, 0x16c, flags);
                write(address, 0x170, value_kind(number));
                write(address, 0x178, choices(number));
            }
            kind::PACKAGE => write(address, 0x24, package_kind(number)),
            kind::EFFECT => {
                let [model, shader] = look(number);
                write(address, 0x108, self::address(model));
                write(address, 0xa8, self::address(shader));
                write(address, 0x138, self::address(visuals(number)));
            }
            more::REFERENCE_EFFECT => {
                let [model, shader] = look(number);
                write(address, 0x20, self::address(model));
                write(address, 0x28, self::address(shader));
                write(address, 0x30, effect_flags(number));
            }
            more::GLOBAL => write(address, 0x30, facts::real(0x30, number, 0)),
            more::LEVELED_PEOPLE | more::LEVELED_ITEMS | more::LEVELED_SPELLS => write(address, 0x68, tables.list),
            more::TOPIC => {
                write(address, TOPIC_DATA, address + TOPIC_PART);
                write(address, TOPIC_FLAGS, 0_u32);
            }
            _ => {}
        }
    }
}

/// 5 for the condition of a limb. Health is none.
pub fn value_kind(number: u32) -> u32 {
    if number == stand_ins::HEALTH {
        return 9;
    }
    [2, 5][facts::below(0x170, number, 0, 2) as usize]
}

pub fn choices(number: u32) -> u32 {
    facts::below(0x178, number, 0, 6)
}

/// Numbers of packages that follow, escort or accompany somebody, or do something else.
pub fn package_kind(number: u32) -> u8 {
    [1, 2, 7, 12][facts::below(0x24, number, 0, 4) as usize]
}

/// # Safety
///
/// It has to be an object.
unsafe fn fill_quest(address: usize, number: u32, tables: &stand_ins::Tables) {
    const PART_SIZE: usize = 0x40;
    const NO_EVENT: u32 = u32::MAX;
    // SAFETY: the parts have room for three stages and three objectives.
    unsafe {
        write(address, 0x28, tables.name);
        write(address, QUEST_INSTANCE, instance(number));
        write(address, QUEST_DELAY, f32::NAN);
        write(address, QUEST_FLAGS, quest_flags(number));
        write(address, QUEST_EVENT, if starts_with_event(number) { 0 } else { NO_EVENT });
        write(address, QUEST_STAGE, stage(number));
        write_list(address, QUEST_STAGES, address + LIST_PART, 3);
        write_list(address, QUEST_OBJECTIVES, address + LIST_PART + 0x20, 3);
        for (place, (stage, _, is_done)) in stages(number).into_iter().enumerate() {
            let object = PARTS + place * PART_SIZE;
            write(address, LIST_PART + place * 8, address + object);
            write(address, object + 0x18, stage);
            write(address, object + 0x1a, is_done);
        }
        for (place, &objective) in OBJECTIVES.iter().enumerate() {
            let object = objective_part(place);
            write(address, LIST_PART + 0x20 + place * 8, address + object);
            write(address, object + 0x8, address);
            write(address, object + 0x1c, objective);
            write(address, object + 0x1f, self::objective(number, objective) as u8);
        }
    }
}

/// Where a quest has an objective, by its place in the list.
pub fn objective_part(place: usize) -> usize {
    PARTS + 0x200 + place * 0x40
}

/// Writes what the game has only once.
fn fill_game(game: &Game) {
    /// Who is near, and lists of all whom the game does something with.
    const PROCESS_LISTS: usize = 0x1_458c_ee98;
    const NEAR: usize = 0x40;
    const ALL: usize = 0xa0;
    const LISTS: u32 = 0xc1_01;
    const SHOWS_ALL_WORDS: usize = 0x37;
    const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
    const IS_RUNNING: usize = 0x1_45aa_425c;
    /// Words that the player reads behind the name of a thing, and how many may follow the player.
    const WORDS: [(usize, &str); 3] = [
        (0x1_4372_e7b0, stand_ins::LEARNED),
        (0x1_4372_e558, stand_ins::EQUIPPED),
        (0x1_4372_e570, stand_ins::UNEQUIPPED),
    ];
    const MOST_FOLLOWERS: usize = 0x1_4371_af28;
    /// Whether commands print, for each thread.
    const PRINTS: usize = 0x830;

    let player = address(facts::PLAYER);
    let lists = address(LISTS);
    // SAFETY: the variables have these types, and the objects have room.
    unsafe {
        for place in PLAYERS {
            *game.global::<usize>(place) = player;
        }
        *game.global::<usize>(PROCESS_LISTS) = lists;
        *game.global::<bool>(IS_RUNNING) = is_game_running();
        *game.global::<i32>(MOST_FOLLOWERS) = self::MOST_FOLLOWERS;
        for (place, words) in WORDS {
            *game.global(place) = text(words.to_owned());
        }
        *game.thread_local::<bool>(PRINTS) = true;
        write(lists, SHOWS_ALL_WORDS, NOT_SET);
        for level in 0..4 {
            let handles = processed(level);
            let first = lists + 0x200 + level as usize * 0x40;
            handles.iter().enumerate().for_each(|(place, &handle)| write(first, place * 4, handle));
            write_list(lists, 0x400 + level as usize * 0x18, first, handles.len());
            if level == 0 {
                write_list(lists, NEAR, first, handles.len());
            }
        }
        write(lists, ALL, lists + 0x400);
        write(player, SHOWS_QUEST_ITEMS, NOT_SET);
        let known = known_objectives();
        let first = player + LIST_PART;
        write_list(player, PLAYERS_OBJECTIVES, first, known.len());
        for (place, (quest, number, instance, state)) in known.into_iter().enumerate() {
            let in_quest = OBJECTIVES.iter().position(|&objective| objective == number).unwrap();
            write(first, place * 0x10, address(quest) + objective_part(in_quest));
            write(first, place * 0x10 + 8, instance);
            write(first, place * 0x10 + 0xc, state);
        }
    }
}

/// How many may follow the player.
pub const MOST_FOLLOWERS: i32 = 2;

/// What stands in a byte that no command has changed.
const NOT_SET: u8 = 0x7f;

pub fn is_game_running() -> bool {
    facts::whether(0x25c, 0, 0)
}

/// Notes what commands have written into fields instead of calling something.
pub fn note_fields(asked: &str, given: &[u32]) {
    use f4_gameplay::commands::people::Deed;
    let first = given.first().copied().unwrap_or_default();
    // SAFETY: the objects have these fields.
    unsafe {
        match asked {
            "AddTopic" if first != 0 && read::<u32>(address(first), TOPIC_FLAGS) == 1 => {
                notes::note(Deed::AddTopic(f4_forms::FormId(first)));
            }
            "ShowSubtitle" | "ShowDialogSubtitles" => {
                let value = read::<u8>(address(0xc1_01), 0x37);
                assert_ne!(value, NOT_SET);
                notes::note(Deed::SetShowsAllWords(value != 0));
            }
            "SetShowQuestItems" => {
                let value = read::<u8>(address(facts::PLAYER), SHOWS_QUEST_ITEMS);
                notes::note(Deed::SetShowsQuestItems(value & 0x20 != 0));
            }
            _ => {}
        }
    }
}
