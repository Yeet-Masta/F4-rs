//! `f4_gameplay::progress` against the game: the same deeds and choices lead to the same player.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::{CStr, c_char, c_void},
    fs, ptr,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use f4_core::{
    formulas::{difficulty::DifficultyFactors, experience::Levels, locks::LockLevel},
    random::Random,
};
use f4_formats::plugin::{self, Header, Item, Items, Record, Tag};
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    condition::{Condition, Subject, Value},
    global::Global,
    item::{Book, Teaches},
    load_order::{Found, LoadOrder, Plugin},
    magic::Spell,
    perk::{Perk, PerkChange, PerkEffect},
};
use f4_gameplay::progress::{
    Attribute, Bench, BookRead, Chain, Choice, Consequence, Deed, DifficultyChange, Earnings, ExperienceChange, Lesson,
    LoadedDifficulty, News, PerkChart, Player, Progress, Reading, Reminder, ReminderPause, Requirements,
    StartingPoints, Words, chosen_difficulty, consequences, consequences_of_loading, consequences_of_losing,
    survival_flag,
};
use f4_oracle::{
    data,
    game::{Game, game},
    numbers::same,
    records::GameForm,
};

/// Something that the game did, as one of the functions in [`STAND_INS`] saw it.
#[derive(Clone, Debug, PartialEq)]
enum Event {
    Experience {
        level: u32,
        before: u32,
        added: u32,
        waits: bool,
    },
    Level(u32),
    LevelsDone,
    PerkPoints(u8),
    Perk(FormId, u8),
    Stage(FormId, u16),
    AddAbility(FormId),
    RemoveAbility(FormId),
    Begin(usize),
    End(usize),
    Book(FormId, bool, bool),
    RaiseValue(FormId, u32),
    Difficulty(u32, u32),
    Statistic(i32),
    WasLowered,
    /// A perk in the chart: the lowest rank, the rank that the player has, and how many there are.
    Listed(FormId, u32, u32),
    /// The perk whose description is shown.
    Described(FormId),
    /// A number that the menu gets.
    Member(String, u32),
    Reminded,
}

/// What the stand-ins share.
#[derive(Default)]
struct Shared {
    events: Vec<Event>,
    /// Numbers of forms for what the game looks for.
    forms: BTreeMap<FormId, usize>,
    plugin: Option<Plugin>,
    /// The made-up player of the game, and the actor values of that.
    player: usize,
    values: HashMap<FormId, f32>,
    permanent: HashMap<FormId, f32>,
    recipe_value: u32,
    statistic: i32,
    abbreviations: BTreeMap<FormId, Vec<u8>>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn log(event: Event) {
    shared().events.push(event);
}

fn take_events() -> Vec<Event> {
    std::mem::take(&mut shared().events)
}

/// The number of a form of the game.
fn id_of(form: usize) -> FormId {
    // SAFETY: the callers pass forms, which have their number there.
    FormId(unsafe { GameForm { address: form }.get(place::ID) })
}

/// Where the original has what the tests read and write.
mod place {
    pub const ID: usize = 0x14;
    /// Actors.
    pub const USERS: usize = 0x28;
    pub const VALUES: usize = 0x58;
    pub const BASE: usize = 0xe0;
    pub const PROCESS: usize = 0x300;
    /// The player.
    pub const PERK_POINTS: usize = 0xcf1;
    pub const WAITS_FOR_MESSAGE: usize = 0xdfc;
    pub const PLAYER_SIZE: usize = 0xe10;
    /// People as forms.
    pub const PERSON_FLAGS: usize = 0x70;
    /// Perks.
    pub const ENTRIES: usize = 0x68;
    /// Books.
    pub const BOOK_FLAGS: usize = 0x170;
    /// Global variables.
    pub const GLOBAL: usize = 0x30;
}

// Stand-ins for functions of the game that reach into parts of it which are not there.

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn some_place() -> usize {
    static ROOM: [u64; 64] = [0; 64];
    ROOM.as_ptr().addr()
}

extern "win64" fn notify_experience(_source: usize, event: &[u32; 5]) {
    let [level, before, added, waits, has_value] = *event;
    assert_eq!(has_value & 0xff, 1);
    log(Event::Experience { level, before, added, waits: waits & 0xff != 0 });
}

extern "win64" fn notify_level(_source: usize, level: &u32) {
    log(Event::Level(*level));
}

extern "win64" fn levels_done(_handler: usize) {
    log(Event::LevelsDone);
}

extern "win64" fn notify_points(_source: usize, points: &u8) {
    log(Event::PerkPoints(*points));
}

/// The event has the actor, the perk and the rank.
extern "win64" fn notify_perk(_source: usize, event: &[usize; 3]) {
    log(Event::Perk(id_of(event[1]), event[2] as u8));
}

/// The original puts this into a queue, from which it is called in the next frame.
extern "win64" fn apply_perk(_queue: usize, actor: usize, perk: usize, old: u8, new: u8) {
    const APPLY: usize = 0x1_4057_1090;
    // SAFETY: the signature of `BGSPerk::ApplyPerk`.
    unsafe {
        std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize, u8, u8)>(APPLY)(perk, actor, old, new);
    };
}

extern "win64" fn start_quest(_quest: usize, _changed: usize, _now: bool) -> bool {
    true
}

extern "win64" fn set_stage(quest: usize, stage: u16) -> bool {
    log(Event::Stage(id_of(quest), stage));
    true
}

extern "win64" fn add_ability(_actor: usize, spell: usize) -> bool {
    log(Event::AddAbility(id_of(spell)));
    true
}

extern "win64" fn remove_ability(_actor: usize, spell: usize) -> bool {
    log(Event::RemoveAbility(id_of(spell)));
    true
}

/// The place of an entry in its perk. Entries know their perk.
fn place_of_entry(entry: usize) -> usize {
    /// What an entry that changes something works with, which knows the perk.
    const PARENT: usize = 0x28;
    // SAFETY: the game passes entries of this kind.
    let perk = unsafe { GameForm { address: entry }.get::<usize>(PARENT) };
    // SAFETY: perks have their entries there.
    let entries: Vec<usize> = unsafe { GameForm { address: perk }.array(place::ENTRIES) };
    entries.iter().position(|&other| other == entry).unwrap()
}

extern "win64" fn begin_entry(_actor: usize, entry: usize) {
    log(Event::Begin(place_of_entry(entry)));
}

extern "win64" fn end_entry(_actor: usize, entry: usize) {
    log(Event::End(place_of_entry(entry)));
}

extern "win64" fn notify_book(_source: usize, event: &(usize, bool, bool)) {
    log(Event::Book(id_of(event.0), event.1, event.2));
}

extern "win64" fn notify_difficulty(_source: usize, event: &[u32; 2]) {
    log(Event::Difficulty(event[0], event[1]));
}

extern "win64" fn notify_lowered(_source: usize, _event: usize) {
    log(Event::WasLowered);
}

extern "win64" fn set_statistic(_name: usize, value: i32) {
    log(Event::Statistic(value));
}

extern "win64" fn statistic(_name: usize, value: &mut i32) -> bool {
    *value = shared().statistic;
    true
}

extern "win64" fn list_perk(_menu: usize, perk: usize, held: u32, count: u32, is_owned: bool) {
    assert_eq!(is_owned, held != 0);
    log(Event::Listed(id_of(perk), held, count));
}

extern "win64" fn describe(perk: usize, _text: usize) {
    log(Event::Described(id_of(perk)));
}

unsafe extern "win64" fn set_member(_object: usize, _data: usize, name: *const c_char, value: &[usize; 3], _: bool) {
    // SAFETY: the game passes text that ends with a zero.
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    let is_yes_or_no = value[1] & 0x8f == 2;
    log(Event::Member(name, if is_yes_or_no { value[2] as u8 as u32 } else { value[2] as u32 }));
}

extern "win64" fn remind(_text: usize, _sound: usize, _: bool, _: bool) {
    log(Event::Reminded);
}

extern "win64" fn recipe_value(_recipe: usize, _instance: usize) -> u32 {
    shared().recipe_value
}

extern "win64" fn abbreviation(value: usize) -> *const c_char {
    shared().abbreviations.get(&id_of(value)).map_or(c"".as_ptr(), |name| name.as_ptr().cast())
}

/// Turns a number of a plugin into that of the running game.
extern "win64" fn number_in_game(id: &mut u32, _file: usize) {
    if let Some(plugin) = &shared().plugin {
        *id = plugin.form_id(*id).0;
    }
}

extern "win64" fn form_by_number(id: u32) -> usize {
    shared().forms.get(&FormId(id)).copied().unwrap_or(0)
}

// The values of the player. Their effects and damage do not matter here.

extern "win64" fn value_now(_owner: usize, value: usize) -> f32 {
    shared().values.get(&id_of(value)).copied().unwrap_or(0.0)
}

extern "win64" fn value_permanent(_owner: usize, value: usize) -> f32 {
    shared().permanent.get(&id_of(value)).copied().unwrap_or(0.0)
}

/// Changes the base value, of which the game tells the player if it is the experience.
extern "win64" fn change_base(_owner: usize, value: usize, added: f32) {
    const EXPERIENCE_MODIFIED: usize = 0x1_40ec_1f40;
    let id = id_of(value);
    let (player, before) = {
        let mut shared = shared();
        let value = shared.values.entry(id).or_default();
        let before = *value;
        *value += added;
        (shared.player, before)
    };
    assert_eq!(id, EXPERIENCE);
    // SAFETY: the signature of `PlayerCharacter::OnExperienceModified`.
    unsafe {
        std::mem::transmute::<usize, unsafe extern "win64" fn(usize, f32, f32)>(EXPERIENCE_MODIFIED)(
            player, before, added,
        );
    };
}

extern "win64" fn change(_owner: usize, kind: u32, value: usize, added: f32) {
    assert_eq!(kind, 0, "only permanent changes are expected");
    log(Event::RaiseValue(id_of(value), added.to_bits()));
}

/// Gives the reference that a condition is about, which is always the player here. The caller lets go of it again.
unsafe extern "win64" fn player_by_handle(_handle: usize, reference: &mut usize) -> bool {
    *reference = shared().player;
    // SAFETY: references count their users there.
    unsafe { *((*reference + place::USERS) as *mut u32) += 1 };
    true
}

extern "win64" fn no_damage(_owner: usize, _kind: u32, _value: usize) -> f32 {
    0.0
}

extern "win64" fn yes() -> bool {
    true
}

#[repr(transparent)]
struct FunctionTable([*const c_void; 11]);

// SAFETY: addresses of functions, which any thread may use.
unsafe impl Sync for FunctionTable {}

static VALUES: FunctionTable = FunctionTable([
    nothing as *const c_void,
    value_now as *const c_void,
    value_permanent as *const c_void,
    value_now as *const c_void,
    nothing as *const c_void,
    change_base as *const c_void,
    change as *const c_void,
    no_damage as *const c_void,
    nothing as *const c_void,
    nothing as *const c_void,
    yes as *const c_void,
]);

/// The functions of the game that these tests do without.
const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_4015_49f0, number_in_game as *const c_void),
    (0x1_4015_2c90, form_by_number as *const c_void),
    (0x1_4000_ac90, player_by_handle as *const c_void),
    (0x1_4002_29c0, some_place as *const c_void),
    // Sound, the story manager, and who tells menus.
    (0x1_41ac_9a70, nothing as *const c_void),
    (0x1_41ac_d1e0, nothing as *const c_void),
    (0x1_4038_ad70, nothing as *const c_void),
    (0x1_407e_d840, nothing as *const c_void),
    (0x1_40c3_e6e0, some_place as *const c_void),
    (0x1_40a6_bbc0, some_place as *const c_void),
    (0x1_40a5_6eb0, some_place as *const c_void),
    // What is told.
    (0x1_40ee_caf0, notify_experience as *const c_void),
    (0x1_40ee_88f0, notify_level as *const c_void),
    (0x1_40ee_bef0, notify_points as *const c_void),
    (0x1_4057_3990, notify_perk as *const c_void),
    (0x1_40de_e080, nothing as *const c_void),
    (0x1_4057_3c90, nothing as *const c_void),
    (0x1_4033_8270, notify_book as *const c_void),
    (0x1_40ee_9df0, notify_difficulty as *const c_void),
    (0x1_40ee_c4f0, notify_lowered as *const c_void),
    (0x1_401e_11e0, set_statistic as *const c_void),
    (0x1_401e_1440, statistic as *const c_void),
    (0x1_40ae_1e90, remind as *const c_void),
    // After new levels: people whose level follows the player's, and their items.
    (0x1_4010_efa0, levels_done as *const c_void),
    (0x1_40f0_e7c0, nothing as *const c_void),
    (0x1_40ec_daa0, nothing as *const c_void),
    (0x1_40e2_5d20, nothing as *const c_void),
    // What perks do.
    (0x1_40d5_da50, apply_perk as *const c_void),
    (0x1_405d_70c0, start_quest as *const c_void),
    (0x1_405d_71e0, set_stage as *const c_void),
    (0x1_40e1_0890, add_ability as *const c_void),
    (0x1_40e1_0a60, remove_ability as *const c_void),
    (0x1_40da_6640, begin_entry as *const c_void),
    (0x1_40da_6660, end_entry as *const c_void),
    (0x1_40da_66d0, nothing as *const c_void),
    (0x1_40d8_9690, some_place as *const c_void),
    // The menu.
    (0x1_40b3_9c00, list_perk as *const c_void),
    (0x1_420d_05e0, set_member as *const c_void),
    (0x1_4014_faf0, nothing as *const c_void),
    (0x1_4069_f7f0, abbreviation as *const c_void),
    // The console.
    (0x1_4126_2e90, nothing as *const c_void),
    (0x1_4016_9b10, recipe_value as *const c_void),
];

const EXPERIENCE: FormId = FormId(0x2c9);

/// The types of records that the rules need.
const TYPES: [Tag; 5] = [ActorValue::TAG, Global::TAG, Spell::TAG, Book::TAG, Perk::TAG];

/// The last record of each form, with its plugin.
type Records<'a> = BTreeMap<FormId, (&'a Plugin, Record<'a>)>;

fn find_records<'a>(items: Items<'a>, plugin: &'a Plugin, records: &mut Records<'a>) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if TYPES.contains(&record.tag) => {
                let id = plugin.form_id(record.id);
                // What a plugin takes out of the game stays as it was.
                if record.flags & Record::DELETED == 0 || !records.contains_key(&id) {
                    records.insert(id, (plugin, record));
                }
            }
            Item::Record(_) => {}
            Item::Group(group) => find_records(group.items, plugin, records),
        }
    }
}

/// A plugin without the groups of records that are not needed.
fn without_others(data: &[u8]) -> Vec<u8> {
    const HEAD: usize = 24;
    let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let mut kept = data[..HEAD + number(4)].to_vec();
    let mut at = kept.len();
    while at < data.len() {
        let group = &data[at..at + number(at + 4)];
        if TYPES.iter().any(|tag| tag.0 == group[8..12]) {
            kept.extend(group);
        }
        at += group.len();
    }
    kept
}

/// Plugins that both have read.
struct World {
    forms: Forms,
    /// Where the game has each form.
    theirs: BTreeMap<FormId, usize>,
}

/// Made-up records, for what the owner's plugins do not have.
mod made_up {
    use f4_core::random::Random;

    pub const GLOBALS: u32 = 0x1000;
    pub const QUEST: u32 = 0x1100;
    pub const SPELL: u32 = 0x1200;
    pub const BOOKS: u32 = 0x2000;
    pub const PERKS: u32 = 0x4000;
    /// How many books there are: all kinds of flags, each with everything that a book can teach.
    const BOOK_COUNT: u32 = 32 * 4;
    const VERSION: u32 = 131;
    /// The first attribute.
    const STRENGTH: u32 = 0x2c2;

    /// A field of a record.
    pub fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
        [&tag[..], &u16::try_from(value.len()).unwrap().to_le_bytes(), value].concat()
    }

    fn numbers(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|value| value.to_le_bytes()).collect()
    }

    fn record(tag: &[u8; 4], flags: u32, id: u32, data: &[u8]) -> Vec<u8> {
        [&tag[..], &numbers(&[data.len() as u32, flags, id, 0, VERSION]), data].concat()
    }

    fn group(tag: &[u8; 4], records: &[u8]) -> Vec<u8> {
        [b"GRUP", &(records.len() as u32 + 24).to_le_bytes()[..], tag, &[0; 12], records].concat()
    }

    fn one_of<T: Copy>(random: &mut Random, choices: &[T]) -> T {
        choices[random.below(choices.len() as u32) as usize]
    }

    /// Conditions of a perk. Some ask for the sex again and again, of which the original sees only the last in one place.
    fn conditions(random: &mut Random, perks: u32) -> Vec<u8> {
        if random.below(4) == 0 {
            // Without a value, a perk has no place in the chart.
            let value = condition(random, perks, &[277]);
            return (0..3).fold(value, |all, _| [all, condition(random, perks, &[70])].concat());
        }
        (0..random.below(4)).flat_map(|_| condition(random, perks, &[277, 277, 277, 494, 494, 70, 448])).collect()
    }

    fn condition(random: &mut Random, perks: u32, functions: &[u32]) -> Vec<u8> {
        /// Compares with a global variable.
        const GLOBAL: u32 = 4;
        let function = one_of(random, functions);
        let parameter = match function {
            70 => random.below(3),
            448 => PERKS + random.below(perks),
            // Also values that are no attributes, such as experience and health.
            _ => STRENGTH + one_of(random, &[0, 1, 2, 3, 4, 5, 6, 7, 0x12]),
        };
        let comparison = random.below(6) << 5;
        let (flags, value) = if random.below(4) == 0 {
            (GLOBAL, GLOBALS + random.below(4))
        } else {
            let number: f32 = if function == 70 { 1.0 } else { one_of(random, &[0.0, 1.0, 2.5, 3.0, 7.0, 10.0, -2.0]) };
            (0, number.to_bits())
        };
        let or_next = u32::from(random.below(5) == 0);
        field(b"CTDA", &numbers(&[flags | comparison | or_next, value, function, parameter, 0, 0, 0, u32::MAX]))
    }

    fn entry(random: &mut Random) -> Vec<u8> {
        let kind = random.below(3) as u8;
        let rank = one_of(random, &[0, 0, 0, 1, 2, 255]);
        let head = field(b"PRKE", &[kind, rank, random.below(4) as u8]);
        let is_empty = random.below(6) == 0;
        let data = match kind {
            0 => [&if is_empty { 0 } else { QUEST }.to_le_bytes()[..], &(random.below(900) as u16).to_le_bytes()]
                .concat(),
            1 => if is_empty { 0 } else { SPELL }.to_le_bytes().to_vec(),
            _ => vec![random.below(150) as u8, 3, 0],
        };
        let operand = if kind == 2 {
            [field(b"EPFT", &[1]), field(b"EPFB", &[0, 0]), field(b"EPFD", &1.5_f32.to_le_bytes())].concat()
        } else {
            Vec::new()
        };
        [head, field(b"DATA", &data), operand, field(b"PRKF", &[])].concat()
    }

    /// For each perk, the place of the next one.
    fn next_perks(random: &mut Random) -> Vec<Option<u32>> {
        let mut next = Vec::new();
        // Around the longest circle that the original follows.
        for length in [98, 99, 100, 101, 102] {
            let start = next.len() as u32;
            next.extend((0..length).map(|place| Some(start + (place + 1) % length)));
        }
        for _ in 0..160 {
            let (start, length) = (next.len() as u32, 1 + random.below(6));
            let way = random.below(8);
            next.extend((0..length).map(|place| match way {
                // Each leads anywhere, also to itself.
                0 | 1 => Some(start + random.below(length)),
                // The last one ends it.
                2 => (place + 1 < length).then_some(start + place + 1),
                _ => Some(start + (place + 1) % length),
            }));
        }
        next
    }

    /// A plugin with perks in circles and other shapes, and books.
    pub fn plugin(seed: u32) -> Vec<u8> {
        let random = &mut Random::new(seed);
        let next = next_perks(random);
        let count = next.len() as u32;
        let mut perks = Vec::new();
        for (place, next) in next.iter().enumerate() {
            let conditions = conditions(random, count);
            let level = one_of(random, &[0, 0, 1, 5, 5, 20, 50, 127, 128, 255]);
            let [is_playable, is_hidden] = [random.below(8) != 0, random.below(8) == 0].map(u8::from);
            let data = [0, level, random.below(5) as u8, is_playable, is_hidden];
            let next = next.map(|next| field(b"NNAM", &(PERKS + next).to_le_bytes())).unwrap_or_default();
            let entries: Vec<u8> = (0..random.below(5)).flat_map(|_| entry(random)).collect();
            let fields = [conditions, field(b"DATA", &data), next, entries].concat();
            perks.extend(record(b"PERK", 0, PERKS + place as u32, &fields));
        }
        let globals: Vec<u8> = (0..4)
            .flat_map(|place| record(b"GLOB", 0, GLOBALS + place, &field(b"FLTV", &(place as f32 * 3.0).to_le_bytes())))
            .collect();
        let books: Vec<u8> = (0..BOOK_COUNT)
            .flat_map(|place| {
                let teaches = [0, STRENGTH + 2, SPELL, PERKS + 500][place as usize / 32];
                let data = [&[place as u8 % 32][..], &numbers(&[teaches, 0, 0])].concat();
                record(b"BOOK", 0, BOOKS + place, &field(b"DNAM", &data))
            })
            .collect();
        let head = field(b"HEDR", &[&1.0_f32.to_le_bytes()[..], &numbers(&[0, 0x800])].concat());
        [
            record(b"TES4", 1, 0, &head),
            group(b"GLOB", &globals),
            group(b"SPEL", &record(b"SPEL", 0, SPELL, &[])),
            group(b"PERK", &perks),
            group(b"BOOK", &books),
        ]
        .concat()
    }
}

/// Lets the game make a form of a type with this number.
fn empty_form(game: &Game, tag: Tag, id: FormId) -> usize {
    let form = game.create_form(tag).unwrap();
    // SAFETY: all forms have their number there.
    unsafe { ((form.address + place::ID) as *mut u32).write(id.0) };
    form.address
}

impl World {
    /// The owner's plugins.
    fn real() -> &'static Self {
        static WORLD: LazyLock<World> = LazyLock::new(|| {
            let read = |path: std::path::PathBuf| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, without_others(&fs::read(path).unwrap()))
            };
            World::new(&data::files("esm").into_iter().map(read).collect::<Vec<_>>())
        });
        &WORLD
    }

    fn made_up() -> &'static Self {
        static WORLD: LazyLock<World> = LazyLock::new(|| World::new(&[("MadeUp.esm".to_owned(), made_up::plugin(7))]));
        &WORLD
    }

    fn both() -> [&'static Self; 2] {
        [Self::real(), Self::made_up()]
    }

    fn new(contents: &[(String, Vec<u8>)]) -> Self {
        let found = contents.iter().map(|(name, data)| {
            let header: Header = plugin::read(data).unwrap().0;
            Found { name: name.clone(), written: SystemTime::UNIX_EPOCH, header }
        });
        let chosen: String = contents.iter().map(|(name, _)| format!("*{name}\n")).collect();
        let order = LoadOrder::new(found.collect(), &[], &chosen).unwrap();
        assert_eq!(order.plugins().len(), contents.len());

        let mut forms = Forms::default();
        let mut records = Records::new();
        for plugin in order.plugins() {
            let (_, data) = contents.iter().find(|(name, _)| *name == plugin.name).unwrap();
            forms.load(plugin, data, None).unwrap();
            find_records(plugin::read(data).unwrap().1, plugin, &mut records);
        }
        let theirs = load_into_game(&mut game(), &records, &forms);
        Self { forms, theirs }
    }

    fn theirs<T>(&self, form: &Form<T>) -> usize {
        self.theirs[&form.id]
    }

    /// Has the game, which finds the forms of this world.
    fn game(&self) -> MutexGuard<'static, Game> {
        let game = game();
        let abbreviations = self.forms.actor_values.iter().map(|value| {
            let name = value.data.abbreviation.clone().unwrap_or_default();
            (value.id, [name.as_bytes(), &[0]].concat())
        });
        *shared() = Shared { forms: self.theirs.clone(), abbreviations: abbreviations.collect(), ..Shared::default() };
        game
    }

    /// All perks that are in the game.
    fn perks(&self) -> impl Iterator<Item = &Form<Perk>> {
        self.forms.perks.iter().filter(|perk| !perk.is_deleted())
    }
}

/// Lets the game read the records, and then look for what they refer to.
fn load_into_game(game: &mut Game, records: &Records<'_>, ours: &Forms) -> BTreeMap<FormId, usize> {
    /// Where the table of a form has the function that looks for what it refers to.
    const INITIALIZE: usize = 0xb0;
    /// The function that takes apart chains of perks that are not circles, and the object with the list of them.
    const VALIDATE_CHAINS: usize = 0x1_4057_0610;
    const ALL_FORMS: usize = 0x1_458c_f080;
    const PERKS: usize = 0x950;

    for &(address, function) in STAND_INS {
        // SAFETY: the signatures are those of the original, as far as the stand-ins look at the arguments.
        unsafe { game.replace(address, function) };
    }
    let built_in = game.actor_values().into_iter().map(|form| (id_of(form.address), form.address)).collect();
    *shared() = Shared { forms: built_in, ..Shared::default() };
    let add = |id: FormId, address| shared().forms.insert(id, address);

    for value in ours.actor_values.iter() {
        if !shared().forms.contains_key(&value.id) {
            add(value.id, empty_form(game, ActorValue::TAG, value.id));
        }
    }
    let entries = || ours.perks.iter().flat_map(|perk| &perk.data.entries);
    let quests = entries().filter_map(|entry| match entry.effect {
        PerkEffect::Quest(quest, _) => quest.map(|quest| (Tag(*b"QUST"), quest.id)),
        PerkEffect::Ability(spell) => spell.map(|spell| (Tag(*b"SPEL"), spell.id)),
        PerkEffect::Change(_) => None,
    });
    let spells = ours.books.iter().filter_map(|book| match book.data.teaches {
        Teaches::Spell(Some(spell)) => Some((Tag(*b"SPEL"), spell.id)),
        _ => None,
    });
    for (tag, id) in quests.chain(spells).collect::<Vec<_>>() {
        if !shared().forms.contains_key(&id) {
            add(id, empty_form(game, tag, id));
        }
    }

    let mut loaded = Vec::new();
    for tag in [Global::TAG, Perk::TAG, Book::TAG] {
        for (&id, (plugin, record)) in records.iter().filter(|(_, (_, record))| record.tag == tag) {
            let data = record.data().unwrap();
            // Of books, only what they teach matters.
            let wanted = plugin::Fields::new(&data)
                .map(Result::unwrap)
                .filter(|part| part.tag != Tag(*b"VMAD") && (tag != Book::TAG || part.tag == Tag(*b"DNAM")));
            let data: Vec<u8> = wanted.flat_map(|part| made_up::field(&part.tag.0, part.data)).collect();
            shared().plugin = Some((*plugin).clone());
            let form = game.load_form_with(tag, record.flags & !Record::COMPRESSED, record.version, &data);
            // SAFETY: all forms have their number there.
            unsafe { ((form.address + place::ID) as *mut u32).write(id.0) };
            add(id, form.address);
            loaded.push((form, *plugin));
        }
    }
    for (form, plugin) in &loaded {
        shared().plugin = Some((*plugin).clone());
        // SAFETY: the function is that of the form's class.
        unsafe {
            let initialize = *((form.get::<usize>(0) + INITIALIZE) as *const usize);
            game.function::<unsafe extern "win64" fn(usize)>(initialize)(form.address);
        }
    }
    let theirs = std::mem::take(&mut *shared()).forms;

    let perks: Vec<usize> = ours.perks.iter().filter_map(|perk| theirs.get(&perk.id).copied()).collect();
    let mut all_forms = vec![0_usize; 0x1020 / 8];
    all_forms[PERKS / 8] = perks.as_ptr().expose_provenance();
    all_forms[PERKS / 8 + 2] = perks.len();
    // SAFETY: the function only looks at the list of perks. The object is taken away again before it goes.
    unsafe {
        *game.global::<usize>(ALL_FORMS) = all_forms.as_ptr().expose_provenance();
        game.function::<unsafe extern "win64" fn()>(VALIDATE_CHAINS)();
        *game.global::<usize>(ALL_FORMS) = 0;
    }
    theirs
}

/// The player here, as far as others keep it.
#[derive(Clone)]
struct OurPlayer<'a> {
    world: &'a World,
    progress: Progress,
    values: HashMap<FormId, f32>,
    permanent: HashMap<FormId, f32>,
    is_female: bool,
    ranks: HashMap<FormId, u8>,
}

impl Player for OurPlayer<'_> {
    fn rank(&self, perk: Link<Perk>) -> u8 {
        self.ranks.get(&perk.id).copied().unwrap_or(0)
    }

    fn base_value(&self, value: Link<ActorValue>) -> f32 {
        self.values.get(&value.id).copied().unwrap_or(0.0)
    }

    fn permanent_value(&self, value: Link<ActorValue>) -> f32 {
        self.permanent.get(&value.id).copied().unwrap_or(0.0)
    }

    fn is_female(&self) -> bool {
        self.is_female
    }

    fn meets(&self, condition: &Condition) -> bool {
        const PLAYER: FormId = FormId(0x14);
        match condition.subject {
            Subject::Itself => {}
            Subject::Reference => assert_eq!(condition.reference.map(|it| it.id), Some(PLAYER)),
            subject => panic!("a perk that players can have asks about {subject:?}"),
        }
        let parameter = &condition.parameters[0];
        let answer = match condition.function {
            70 => f32::from(u8::from(parameter.number == u32::from(self.is_female))),
            277 => self.base_value(Link::new(parameter.form.link::<Any>().unwrap().id)),
            494 => self.permanent_value(Link::new(parameter.form.link::<Any>().unwrap().id)),
            448 => f32::from(u8::from(self.rank(Link::new(parameter.form)) != 0)),
            function => panic!("a perk that players can have asks function {function}"),
        };
        condition.comparison.holds(answer, self.compared_with(condition))
    }

    fn compared_with(&self, condition: &Condition) -> f32 {
        match condition.value {
            Value::Number(number) => number,
            Value::Global(global) => global.and_then(|it| self.world.forms.get(it)).map_or(0.0, |it| it.data.value),
        }
    }
}

/// The same player in both.
struct Players<'a> {
    game: &'a Game,
    ours: OurPlayer<'a>,
    /// The address of the game's player, and of that person's form.
    theirs: usize,
    person: usize,
}

impl<'a> Players<'a> {
    fn new(game: &'a Game, world: &'a World, random: &mut Random) -> Self {
        const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
        /// The constructor of `Actor`, and the thread's variable that says that new forms get no number.
        const ACTOR: usize = 0x1_40d6_e9a0;
        const HAS_NO_NUMBER: usize = 0x6fa;

        let theirs = Box::leak(vec![0_u128; place::PLAYER_SIZE / 16].into_boxed_slice()).as_mut_ptr();
        let theirs = theirs.expose_provenance();
        let person = game.create_form(Tag(*b"NPC_")).unwrap().address;
        // What belongs to somebody near is never looked at, but has to be there.
        let process = Box::leak(Box::new([0_usize; 64]));
        process[1] = some_place();
        let is_female = random.below(2) == 1;
        // SAFETY: the places are those of the original's classes, and nothing else uses the new objects.
        unsafe {
            game.thread_local::<u8>(HAS_NO_NUMBER).write(1);
            game.with_actor_values(|| {
                game.function::<unsafe extern "win64" fn(usize, bool) -> usize>(ACTOR)(theirs, false)
            });
            game.thread_local::<u8>(HAS_NO_NUMBER).write(0);
            ((theirs + place::VALUES) as *mut *const FunctionTable).write(&raw const VALUES);
            ((theirs + place::USERS) as *mut u32).write(1);
            ((theirs + place::BASE) as *mut usize).write(person);
            ((theirs + place::PROCESS) as *mut usize).write(process.as_ptr().expose_provenance());
            let flags = (person + place::PERSON_FLAGS) as *mut u32;
            *flags = *flags & !1 | u32::from(is_female);
            for player in PLAYERS {
                *game.global::<usize>(player) = theirs;
            }
        }
        let values = |random: &mut Random| {
            Attribute::ALL.map(|attribute| (attribute.value().id, random.below(25) as f32 * 0.5)).into()
        };
        let progress = Progress { level: 1, perk_points: 0 };
        let ours = OurPlayer {
            world,
            progress,
            values: values(random),
            permanent: values(random),
            is_female,
            ranks: HashMap::new(),
        };
        let mut shared = shared();
        shared.events.clear();
        shared.player = theirs;
        shared.values.clone_from(&ours.values);
        shared.permanent.clone_from(&ours.permanent);
        drop(shared);
        let mut players = Self { game, ours, theirs, person };
        players.set_progress(progress);
        players
    }

    /// Gives both this level and these points.
    fn set_progress(&mut self, progress: Progress) {
        const SET_LEVEL: usize = 0x1_4014_9870;
        self.ours.progress = progress;
        // SAFETY: the signature of `TESActorBaseData::SetLevel`, and a byte of the player.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, u16)>(SET_LEVEL)(self.person + 0x68, progress.level);
            ((self.theirs + place::PERK_POINTS) as *mut u8).write(progress.perk_points);
        }
    }

    fn set_experience(&mut self, experience: f32) {
        self.ours.values.insert(EXPERIENCE, experience);
        shared().values.insert(EXPERIENCE, experience);
    }

    fn experience(&self) -> f32 {
        self.ours.values.get(&EXPERIENCE).copied().unwrap_or(0.0)
    }

    /// The intelligence within the limits that the game has for it, which are not part of this.
    fn intelligence(&self) -> f32 {
        const LIMIT: usize = 0x1_4069_f6a0;
        let value = Attribute::Intelligence.value();
        // SAFETY: the signature of `ActorValueInfo::ClampActorValue`.
        unsafe {
            let limit: unsafe extern "win64" fn(usize, f32) -> f32 = self.game.function(LIMIT);
            limit(self.ours.world.theirs[&value.id], self.ours.base_value(value))
        }
    }

    /// Their level and points.
    fn their_progress(&self) -> Progress {
        // SAFETY: the signature of `Actor::GetLevel`, and a byte of the player.
        unsafe {
            let level = self.game.function::<unsafe extern "win64" fn(usize) -> u16>(0x1_40d7_9e90)(self.theirs);
            Progress { level, perk_points: ((self.theirs + place::PERK_POINTS) as *const u8).read() }
        }
    }

    /// Their rank of a perk.
    fn their_rank(&self, perk: FormId) -> u8 {
        let perk = self.ours.world.theirs[&perk];
        // SAFETY: the signature of `Actor::GetPerkRank`.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, usize) -> u8>(0x1_40da_6600)(self.theirs, perk) }
    }

    /// Adds experience here, and gives what is told.
    fn gain(&mut self, added: f32, levels: &Levels, waits_for_message: bool) -> Vec<Event> {
        let before = self.experience();
        let now = before + added;
        self.ours.values.insert(EXPERIENCE, now);
        let mut news = Vec::new();
        let change = ExperienceChange { before, added, now, waits_for_message };
        self.ours.progress.experience_changed(change, levels, &mut news);
        news.into_iter().map(as_event).collect()
    }

    /// Gives the next rank of a perk here, as the values of actors will do it, and says what happens.
    fn add_perk(&mut self, perk: &Form<Perk>) -> Vec<Event> {
        let old = self.ours.rank(Link::new(perk.id));
        let new = old + 1;
        if new > perk.data.ranks {
            return Vec::new();
        }
        self.ours.ranks.insert(perk.id, new);
        let mut events = events_of(&perk.data, consequences(&perk.data, old, new));
        events.push(as_event(News::Perk(Link::new(perk.id), new)));
        events
    }

    /// Compares both, and what both told since the last time.
    fn compare(&self, events: &[Event], about: impl std::fmt::Display) {
        assert_eq!(events, take_events(), "{about}");
        assert_eq!(self.ours.progress, self.their_progress(), "{about}");
        let experience = shared().values.get(&EXPERIENCE).copied().unwrap_or(0.0);
        assert!(same(self.experience(), experience), "{about}: {} and {experience}", self.experience());
    }
}

/// News in the words of the stand-ins.
fn as_event(news: News) -> Event {
    match news {
        News::Experience { level, before, added, waits_for_message } => Event::Experience {
            level: level.into(),
            before: before.to_bits(),
            added: added.to_bits(),
            waits: waits_for_message,
        },
        News::Level(level) => Event::Level(level.into()),
        News::LevelsDone => Event::LevelsDone,
        News::PerkPoints(points) => Event::PerkPoints(points),
        News::Perk(perk, rank) => Event::Perk(perk.id, rank),
        News::Book(BookRead { book, gave_perk }) => Event::Book(book, false, gave_perk),
        News::Bobblehead => panic!("nothing here finds one"),
        News::Difficulty { from, to } => Event::Difficulty(from as u32, to as u32),
    }
}

/// Consequences in the words of the stand-ins.
fn events_of<'a>(perk: &'a Perk, all: impl Iterator<Item = Consequence<'a>>) -> Vec<Event> {
    let place = |change: &PerkChange| {
        let is_it = |effect: &PerkEffect| matches!(effect, PerkEffect::Change(other) if ptr::eq(other, change));
        perk.entries.iter().position(|entry| is_it(&entry.effect)).unwrap()
    };
    all.map(|consequence| match consequence {
        Consequence::SetStage(quest, stage) => Event::Stage(quest.id, stage),
        Consequence::AddAbility(ability) => Event::AddAbility(ability.id),
        Consequence::RemoveAbility(ability) => Event::RemoveAbility(ability.id),
        Consequence::Begin(change) => Event::Begin(place(change)),
        Consequence::End(change) => Event::End(place(change)),
    })
    .collect()
}

const ADD_EXPERIENCE: usize = 0x1_40db_90f0;
type AddExperience = unsafe extern "win64" fn(usize, f32, bool, usize, usize);

/// What perks make of experience in these tests.
const PERK: f4_oracle::stand_ins::Perk =
    f4_oracle::stand_ins::Perk { entry_point: Earnings::PERK_PLACE as u32, before_value: 2, factor: 1.25, bonus: 0.5 };

/// The points of a deed in the game, before perks and intelligence.
fn their_points(game: &Game, deed: Deed) -> Option<f32> {
    const KILL: u32 = 0;
    const HACK: u32 = 1;
    // SAFETY: the signatures of `GetExperienceReward`, `GetLockXPReward` and `GetSpeechChallangeXP`.
    unsafe {
        let reward: unsafe extern "win64" fn(u32, u32, f32) -> f32 = game.function(0x1_4066_4b80);
        match deed {
            Deed::Kill { worth, difficulty, .. } => Some(reward(KILL, difficulty as u32, worth.into())),
            Deed::Terminal(level) => Some(reward(HACK, level.map_or(1, |level| (level as u32 + 2).min(4)), -1.0)),
            Deed::Lock(level) => {
                Some(game.function::<unsafe extern "win64" fn(u32) -> f32>(0x1_4066_4940)(level as u32))
            }
            Deed::Persuasion(_) | Deed::Place | Deed::Quest(_) | Deed::Building(_) | Deed::Making(..) => None,
        }
    }
}

fn random_deed(random: &mut Random) -> Deed {
    let level = [LockLevel::Easy, LockLevel::Average, LockLevel::Hard, LockLevel::VeryHard][random.below(4) as usize];
    let worth = [-5, 0, 1, 7, 300, i16::MAX][random.below(6) as usize];
    match random.below(5) {
        0 => Deed::Kill { worth, difficulty: chosen_difficulty(random.below(7) as i32, true), by_player: false },
        1 => Deed::Lock(level),
        2 => Deed::Terminal(if random.below(5) == 0 { None } else { Some(level) }),
        3 => Deed::Building(random.below(3000) as i32 - 200),
        _ => {
            let bench = [Bench::Mods, Bench::Cooking, Bench::Robots][random.below(3) as usize];
            Deed::Making(
                bench,
                match random.below(4) {
                    0 => u32::MAX - random.below(9),
                    1 => random.below(3),
                    _ => random.below(2000),
                },
            )
        }
    }
}

/// The same settings for both.
fn earnings(game: &Game, seed: u32) -> Earnings {
    Earnings {
        rewards: game.settings(seed),
        difficulty: game.settings::<DifficultyFactors>(seed),
        locks: game.settings(seed),
        persuasion: game.settings(seed),
        discovery: game.settings(seed),
        building: game.settings(seed),
        crafting: game.settings(seed),
    }
}

/// Does a deed in the game: gives the points, as the callers of the original do.
fn do_deed(players: &Players<'_>, deed: Deed, earnings: &Earnings) {
    const BUILD: usize = 0x1_401f_c400;
    const MAKE: usize = 0x1_40b1_a6f0;
    let game = players.game;
    // SAFETY: the signatures of `RewardWorkshopExperience`, `RewardExperienceForBuildingConstructibleObject` and
    // `RewardExperience`. The first two only ask the recipe for its value, which a stand-in tells.
    unsafe {
        match deed {
            Deed::Building(value) => {
                shared().recipe_value = value.cast_unsigned();
                game.function::<unsafe extern "win64" fn(usize)>(BUILD)(some_place());
            }
            Deed::Making(bench, value) => {
                shared().recipe_value = value;
                let crafting = &earnings.crafting;
                let (base, factor, most) = match bench {
                    Bench::Mods => (crafting.mod_base, crafting.mod_value_factor, crafting.mod_most),
                    Bench::Cooking => (crafting.cooking_base, crafting.cooking_value_factor, crafting.cooking_most),
                    Bench::Robots => (crafting.robot_base, crafting.robot_value_factor, crafting.robot_most),
                };
                let make: unsafe extern "win64" fn(usize, usize, f32, f32, f32) = game.function(MAKE);
                make(some_place(), some_place(), base, factor, most);
            }
            _ => {
                let points = their_points(game, deed).unwrap();
                game.function::<AddExperience>(ADD_EXPERIENCE)(players.theirs, points, false, 0, 0);
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn deeds_and_choices_lead_to_the_same_player() {
    const TAKE_PERK: usize = 0x1_40e9_eb70;
    const ADD_POINTS: usize = 0x1_413c_02b0;
    const RAISE: usize = 0x1_40ea_1d60;

    let mut done = [0; 6];
    for world in World::both() {
        let mut game = world.game();
        game.set_perk(PERK);
        let game = &*game;
        let all: Vec<_> = world.perks().collect();
        for seed in 0..120 {
            let random = &mut Random::new(seed);
            let levels: Levels = game.settings(seed);
            let earnings = earnings(game, seed);
            let mut players = Players::new(game, world, random);
            for step in 0..60 {
                let mut about = format!("seed {seed}, step {step}");
                let what = random.below(6) as usize;
                let events = match what {
                    0 | 1 => {
                        let deed = random_deed(random);
                        about += &format!(": {deed:?}");
                        do_deed(&players, deed, &earnings);
                        let intelligence = players.intelligence();
                        let earned = earnings.earned(earnings.points(deed), intelligence, |it| PERK.change(it));
                        earned.map_or(Vec::new(), |points| players.gain(points, &levels, false))
                    }
                    2 => {
                        // Points as they are, as scripts and quests give them.
                        let points = if random.below(4) == 0 {
                            // Exactly as many as are missing.
                            let level = u32::from(players.ours.progress.level);
                            players.set_experience(levels.points(level + 1) - 64.0);
                            64.0
                        } else {
                            random.between(-100.0, 9000.0)
                        };
                        let waits = random.below(2) == 1;
                        // SAFETY: a byte of the player whose second bit this is, and the signature of `RewardExperience`.
                        unsafe {
                            let flags = (players.theirs + place::WAITS_FOR_MESSAGE) as *mut u8;
                            *flags = u8::from(waits) << 1;
                            game.function::<AddExperience>(ADD_EXPERIENCE)(players.theirs, points, true, 0, 0);
                            *flags = 0;
                        }
                        if points > 0.0 { players.gain(points, &levels, waits) } else { Vec::new() }
                    }
                    3 => {
                        let points = [-1, 0, 1, 3, 200, 300][random.below(6) as usize];
                        // SAFETY: the signature of the script function `AddPerkPoints`.
                        unsafe {
                            game.function::<unsafe extern "win64" fn(usize, u32, usize, i32)>(ADD_POINTS)(
                                0, 0, 0, points,
                            );
                        }
                        let mut news = Vec::new();
                        players.ours.progress.add_perk_points(points, &mut news);
                        news.into_iter().map(as_event).collect()
                    }
                    4 => {
                        let perk = all[random.below(all.len() as u32) as usize];
                        let ranks = [0, 0, 1, 2, 7, 250][random.below(6) as usize];
                        // SAFETY: the signature of `SelectPerk`.
                        unsafe {
                            game.function::<unsafe extern "win64" fn(usize, u32, u32)>(TAKE_PERK)(
                                players.theirs,
                                perk.id.0,
                                ranks,
                            );
                        }
                        let mut news = Vec::new();
                        let link = Link::new(perk.id);
                        let taken = players.ours.progress.take_perk(link, ranks, &world.forms, &mut news);
                        let mut events = taken.map_or(Vec::new(), |taken| players.add_perk(taken));
                        events.extend(news.into_iter().map(as_event));
                        if let Some(taken) = taken {
                            assert_eq!(players.ours.rank(Link::new(taken.id)), players.their_rank(taken.id), "{about}");
                        }
                        events
                    }
                    _ => {
                        let level = u32::from(players.ours.progress.level) + random.below(4);
                        if random.below(3) == 0 {
                            // As after loading a broken save.
                            players.set_experience(random.between(0.0, 20_000.0));
                        }
                        // SAFETY: the signature of `RaiseLevelTo`.
                        unsafe { game.function::<unsafe extern "win64" fn(usize, u32)>(RAISE)(players.theirs, level) };
                        let corrected = players.ours.progress.experience_for(level, players.experience(), &levels);
                        let steps = [corrected.repair, corrected.award].into_iter().flatten();
                        steps.flat_map(|points| players.gain(points, &levels, false)).collect()
                    }
                };
                done[what] += usize::from(!events.is_empty());
                players.compare(&events, &about);
            }
        }
    }
    assert!(done.iter().all(|&count| count > 500), "{done:?}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn levels_are_done_in_the_same_parts() {
    let world = World::made_up();
    let game = world.game();
    for seed in 0..40 {
        let random = &mut Random::new(seed);
        let levels: Levels = game.settings(seed);
        let mut players = Players::new(&game, world, random);
        for _ in 0..50 {
            players.set_progress(Progress { level: 1 + random.below(300) as u16, perk_points: 0 });
            let level = u32::from(players.ours.progress.level);
            players.set_experience(levels.points(level) + random.between(-2000.0, 40_000.0));
            let span = players.ours.progress.span(players.experience(), &levels);
            // SAFETY: the signatures of `GetLevelProgress`, `GetLevelThreshold`, `GetLevelProgressPct` and
            // `SynchronizePlayerLevelAndExperience`.
            unsafe {
                let player = players.theirs;
                let ask = |address| game.function::<unsafe extern "win64" fn(usize) -> f32>(address)(player);
                assert!(same(span.gained, ask(0x1_40ea_18b0)));
                assert!(same(span.needed, ask(0x1_40ea_19d0)));
                let share: unsafe extern "win64" fn(usize, f32) -> f32 = game.function(0x1_40ea_1910);
                assert!(same(span.share(), share(player, -1.0)));
                game.function::<unsafe extern "win64" fn(usize)>(0x1_40ea_bf20)(player);
            }
            let missing = players.ours.progress.missing_experience(players.experience(), &levels);
            let events = missing.map_or(Vec::new(), |points| players.gain(points, &levels, false));
            players.compare(&events, format!("seed {seed}"));
        }
    }
}

/// What the game's menu is told about the perks that it shows, as the last of [`their_chart`] for each place.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    perk: u32,
    shown: u32,
    held: u32,
    count: u32,
    is_available: bool,
}

/// The chart of the game: for each perk that it lists, the row, the column and what the menu gets.
fn their_chart(game: &mut Game, world: &World, player: usize) -> BTreeMap<(u32, usize), Shown> {
    const VISIT: usize = 0x1_40b3_9b20;
    const POPULATE: usize = 0x1_40b3_9f00;
    const DESCRIBE: usize = 0x1_4057_1290;
    const ATTRIBUTE: usize = 0x1_4057_1690;
    const COLUMN: usize = 0x1_412c_1500;

    take_events();
    let mut menu = [0_usize; 8];
    for perk in &world.forms.perks {
        // SAFETY: the signature of the visitor. All that it needs of itself is the sorted list of perks that it saw.
        unsafe {
            let visit: unsafe extern "win64" fn(*mut usize, usize) -> u32 = game.function(VISIT);
            visit(menu.as_mut_ptr(), world.theirs(perk));
        }
    }
    let listed = take_events();
    let mut chart = BTreeMap::new();
    for event in listed {
        let Event::Listed(perk, held, count) = event else { panic!("{event:?}") };
        let perk = world.theirs[&perk];
        let (mut value, mut row) = (0_usize, 0_u32);
        // SAFETY: the signatures of `GetSPECIALForPerk` and `GetSPECIALIndex`.
        let column = unsafe {
            game.function::<unsafe extern "win64" fn(usize, &mut usize, &mut u32)>(ATTRIBUTE)(
                perk, &mut value, &mut row,
            );
            game.function::<unsafe extern "win64" fn(usize) -> i32>(COLUMN)(value)
        };
        if value == 0 || column < 0 {
            continue;
        }
        // SAFETY: the signature of `BuildDescriptionString`, and that of the function that fills an entry.
        unsafe {
            game.with_replaced(DESCRIBE, describe as *const c_void, |game| {
                let object = [0_usize, 10, 0];
                type Populate = unsafe extern "win64" fn(usize, usize, *const usize, usize, u32, u32, bool);
                game.function::<Populate>(POPULATE)(0, 0, object.as_ptr(), perk, held, count, held != 0);
            });
        }
        let mut entry = Shown { held, count, ..Shown::default() };
        for event in take_events() {
            match event {
                Event::Described(shown) => entry.shown = shown.0,
                Event::Member(name, value) => match name.as_str() {
                    "clipName" => entry.perk = value,
                    "available" => entry.is_available = value != 0,
                    "rank" => assert_eq!(value, held),
                    "maxRank" => assert_eq!(value, count),
                    _ => {}
                },
                event => panic!("{event:?}"),
            }
        }
        chart.insert((row, column as usize), entry);
    }
    assert_eq!(player, shared().player);
    chart
}

fn our_chart(chart: &PerkChart<'_>) -> BTreeMap<(u32, usize), Shown> {
    let as_shown = |choice: &Choice<'_>, count| Shown {
        perk: choice.chain.lowest().id.0,
        shown: choice.shown.id.0,
        held: choice.held,
        count,
        is_available: choice.is_available,
    };
    let entries = chart.choices.iter();
    entries.map(|(&(row, column), choice)| ((row, column as usize), as_shown(choice, choice.chain.len()))).collect()
}

/// Gives both a player with some level, points and ranks.
fn random_player<'a>(game: &'a Game, world: &'a World, random: &mut Random) -> Players<'a> {
    const ADD_PERK: usize = 0x1_40da_6200;
    let all: Vec<_> = world.perks().collect();
    let mut players = Players::new(game, world, random);
    for _ in 0..random.below(150) {
        let perk = all[random.below(all.len() as u32) as usize];
        // SAFETY: the signature of `Actor::AddPerk`.
        unsafe {
            let add: unsafe extern "win64" fn(usize, usize, u8) = game.function(ADD_PERK);
            add(players.theirs, world.theirs(perk), 0);
        }
        players.add_perk(perk);
    }
    players.set_progress(Progress { level: 1 + random.below(140) as u16, perk_points: random.below(2) as u8 });
    players
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn players_choose_from_the_same_chart() {
    let (mut available, mut ahead) = (0, 0);
    for world in World::both() {
        let mut game = world.game();
        for seed in 0..25 {
            let players = random_player(&game, world, &mut Random::new(seed));
            let (ours, theirs) = (players.ours.clone(), players.theirs);
            let chart = our_chart(&PerkChart::new(&world.forms, &ours.progress, &ours));
            assert_eq!(chart, their_chart(&mut game, world, theirs), "seed {seed}");
            available += chart.values().filter(|entry| entry.is_available).count();
            ahead += chart.values().filter(|entry| entry.held != 0 && entry.shown != entry.perk).count();
        }
    }
    assert!(available > 500 && ahead > 50, "{available} could be taken, {ahead} showed a later rank");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn chains_have_the_same_ranks() {
    const RANK_INFO: usize = 0x1_40c3_3390;
    let mut longest = HashSet::new();
    for world in World::both() {
        let game = world.game();
        for seed in 100..104 {
            let players = random_player(&game, world, &mut Random::new(seed));
            for perk in world.perks() {
                let (mut lowest, mut held, mut count) = (0_usize, 0_u32, 0_u32);
                // SAFETY: the signature of `GetPerkRankInfo`.
                unsafe {
                    type RankInfo = unsafe extern "win64" fn(usize, &mut usize, &mut u32, &mut u32);
                    game.function::<RankInfo>(RANK_INFO)(world.theirs(perk), &mut lowest, &mut held, &mut count);
                }
                let chain = Chain::of(perk, &world.forms);
                let ours = (chain.lowest().id, chain.held(&players.ours), chain.len());
                assert_eq!(ours, (id_of(lowest), held, count), "{}", perk.id);
                longest.insert(count);
            }
        }
    }
    // The original follows 100 perks, and not more.
    assert!(longest.contains(&100) && !longest.contains(&101), "{longest:?}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn requirements_read_the_same() {
    const DESCRIBE: usize = 0x1_4057_1290;
    /// The settings `sRequirementsText` and `sLevelAbbrev`.
    const WORDS: [usize; 2] = [0x1_4373_12d0, 0x1_4373_1330];
    let mut missing = 0;
    for world in World::both() {
        let game = world.game();
        // SAFETY: both settings are texts that end with a zero.
        let [requirements, level] =
            WORDS.map(|address| unsafe { f4_oracle::game::text(*game.global::<*const u8>(address)) });
        let words = Words { requirements: &requirements, level: &level };
        for seed in 200..206 {
            let players = random_player(&game, world, &mut Random::new(seed));
            for perk in world.perks() {
                let mut text = [0_usize; 2];
                // SAFETY: the signature of `BuildDescriptionString`, which puts a pointer to its text there.
                let theirs = unsafe {
                    let describe: unsafe extern "win64" fn(usize, *mut usize) = game.function(DESCRIBE);
                    describe(world.theirs(perk), text.as_mut_ptr());
                    if text[0] == 0 { String::new() } else { f4_oracle::game::text(text[0] as *const u8) }
                };
                let ours = Requirements::of(perk, players.ours.progress.level, &players.ours, &world.forms);
                assert_eq!(ours.line(words), theirs, "{}", perk.id);
                missing += usize::from(theirs.contains("font"));
            }
        }
    }
    assert!(missing > 500, "{missing}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn ranks_begin_and_end_the_same() {
    const APPLY: usize = 0x1_4057_1090;
    const LOSE: usize = 0x1_4057_1190;
    const LOAD: usize = 0x1_4057_11f0;
    let mut seen = 0;
    for world in World::both() {
        let game = world.game();
        let players = Players::new(&game, world, &mut Random::new(1));
        for perk in world.perks() {
            let theirs = world.theirs(perk);
            for (old, new) in [(0, 1), (1, 2), (2, 1), (1, 1), (3, 3), (0, 0), (255, 0), (0, 255)] {
                // SAFETY: the signature of `BGSPerk::ApplyPerk`.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, usize, u8, u8)>(APPLY)(
                        theirs,
                        players.theirs,
                        old,
                        new,
                    );
                }
                let mut ours = events_of(&perk.data, consequences(&perk.data, old, new));
                seen += ours.len();
                ours.push(Event::Perk(perk.id, new));
                assert_eq!(ours, take_events(), "{} from {old} to {new}", perk.id);
            }
            // SAFETY: the signatures of `RemovePerk` and `AddPerkEntryPoints`.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize, usize)>(LOSE)(theirs, players.theirs);
                assert_eq!(events_of(&perk.data, consequences_of_losing(&perk.data)), take_events(), "{}", perk.id);
                for rank in 0..4 {
                    game.function::<unsafe extern "win64" fn(usize, usize, u8)>(LOAD)(theirs, players.theirs, rank);
                    let ours = events_of(&perk.data, consequences_of_loading(&perk.data, rank));
                    assert_eq!(ours, take_events(), "{} loaded with {rank}", perk.id);
                }
            }
        }
    }
    assert!(seen > 2000, "{seen}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn books_teach_the_same() {
    const READ: usize = 0x1_4033_6eb0;
    let mut lessons = [0; 4];
    for world in World::both() {
        let mut game = world.game();
        game.set_perk(f4_oracle::stand_ins::Perk {
            entry_point: Lesson::VALUE_PERK_PLACE.into(),
            before_value: 0,
            factor: 2.0,
            bonus: 0.25,
        });
        let mut players = Players::new(&game, world, &mut Random::new(3));
        for book in &world.forms.books {
            let Some(&theirs) = world.theirs.get(&book.id) else { continue };
            // Of one that says it teaches both, the original takes the spell for a value.
            if book.data.flags & (Book::TEACHES_VALUE | Book::TEACHES_SPELL)
                == Book::TEACHES_VALUE | Book::TEACHES_SPELL
            {
                continue;
            }
            let mut flags = book.data.flags;
            // The second time, there is nothing to learn.
            for _ in 0..2 {
                // SAFETY: the signature of `TESObjectBOOK::Read`, and the byte where a book has its flags.
                let (is_new, their_flags) = unsafe {
                    let read: unsafe extern "win64" fn(usize, usize) -> bool = game.function(READ);
                    (read(theirs, players.theirs), ((theirs + place::BOOK_FLAGS) as *const u8).read())
                };
                let Some(reading) = Reading::new(&book.data, flags, &world.forms) else {
                    assert!(!is_new);
                    assert_eq!((take_events(), flags), (vec![], their_flags), "{} again", book.id);
                    continue;
                };
                flags = reading.flags;
                let (mut events, has_learned) = match reading.lesson {
                    Lesson::Nothing => (vec![], false),
                    Lesson::Value(value) => {
                        let bonus = Lesson::VALUE_BONUS * 2.0 + 0.25;
                        (vec![Event::RaiseValue(value.id, bonus.to_bits())], true)
                    }
                    Lesson::Spell(spell) => (vec![Event::AddAbility(spell.id), Event::Reminded], true),
                    Lesson::Perk(perk) => {
                        let events = players.add_perk(world.forms.get(perk).unwrap());
                        let has_learned = !events.is_empty();
                        (events, has_learned)
                    }
                };
                assert_eq!(has_learned, is_new, "{}", book.id);
                let told = as_event(News::Book(reading.told(book.id, has_learned)));
                let at = events.iter().position(|event| *event == Event::Reminded).unwrap_or(events.len());
                events.insert(at, told);
                assert_eq!((events, flags), (take_events(), their_flags), "{}", book.id);
                let kind = match reading.lesson {
                    Lesson::Nothing => 0,
                    Lesson::Value(_) => 1,
                    Lesson::Spell(_) => 2,
                    Lesson::Perk(_) => 3,
                };
                lessons[kind] += 1;
            }
        }
    }
    assert!(lessons.iter().all(|&count| count >= 4), "{lessons:?}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn difficulties_change_the_same() {
    const SETTING: usize = 0x1_4379_5c60;
    const HAS_TRUE_SURVIVAL: usize = 0x1_4379_5de0;
    const SET: usize = 0x1_40eb_06e0;
    const SURVIVAL_LIST: usize = 0x1_459d_de10;

    let world = World::made_up();
    let game = world.game();
    // The list of global variables that say whether it is survival.
    let global = world.theirs[&FormId(made_up::GLOBALS + 1)];
    let list = empty_form(&game, Tag(*b"FLST"), FormId(0x1400));
    let items = [global, world.theirs[&FormId(made_up::PERKS)]];
    // SAFETY: global variables have their value there.
    let value = unsafe { ((global + place::GLOBAL) as *const f32).read() };
    // SAFETY: a list of forms has the address of its items and their number there, and the game gets it back.
    unsafe {
        ((list + 0x20) as *mut usize).write(items.as_ptr().expose_provenance());
        ((list + 0x30) as *mut u32).write(2);
        *game.global::<usize>(SURVIVAL_LIST) = list;
    }
    let numbers = [i32::MIN, -1, 0, 1, 2, 3, 4, 5, 6, 7, i32::MAX];
    for has_true_survival in [false, true] {
        let choose = |number| chosen_difficulty(number, has_true_survival);
        // SAFETY: the signatures of the functions of the player that have to do with difficulty, which look at no part
        // of the player, and the two settings.
        unsafe {
            let setting = game.global::<i32>(SETTING);
            *game.global::<bool>(HAS_TRUE_SURVIVAL) = has_true_survival;
            let without_arguments = |address| game.function::<unsafe extern "win64" fn(usize) -> i32>(address)(0);
            for old in numbers {
                *setting = old;
                assert_eq!(choose(old) as i32, without_arguments(0x1_40eb_06b0));
                let constrain: unsafe extern "win64" fn(usize, i32) -> i32 = game.function(0x1_40eb_07c0);
                assert_eq!(choose(old) as i32, constrain(0, old));

                without_arguments(0x1_40eb_0810);
                let new_game = as_event(DifficultyChange::for_new_game(choose(old)).news());
                let statistic = Event::Statistic(LoadedDifficulty::statistic(choose(old)));
                assert_eq!(vec![statistic, new_game], take_events());
                assert!(same(survival_flag(choose(old)), ((global + place::GLOBAL) as *const f32).read()));

                for new in numbers {
                    *setting = old;
                    game.function::<unsafe extern "win64" fn(usize, i32, bool, bool)>(SET)(0, new, false, true);
                    let change = DifficultyChange::new(choose(old), choose(new));
                    let told = change.map_or(vec![], |change| {
                        vec![Event::Statistic(LoadedDifficulty::statistic(change.to)), as_event(change.news())]
                    });
                    assert_eq!(told, take_events(), "{old} to {new}");

                    *setting = old;
                    shared().statistic = new;
                    without_arguments(0x1_40eb_0920);
                    let loaded = LoadedDifficulty::new(new, old, has_true_survival);
                    let lowered = loaded.was_lowered.then_some(Event::WasLowered);
                    let statistic = Event::Statistic(LoadedDifficulty::statistic(loaded.difficulty));
                    assert_eq!(lowered.into_iter().chain([statistic]).collect::<Vec<_>>(), take_events());
                    assert_eq!(loaded.difficulty as i32, *setting, "{new} loaded with {old}");
                }
            }
        }
    }
    // Other tests compare with the variable. SAFETY: as above.
    unsafe {
        ((global + place::GLOBAL) as *mut f32).write(value);
        *game.global::<usize>(SURVIVAL_LIST) = 0;
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn players_are_reminded_at_the_same_time() {
    const ADVANCE: usize = 0x1_40b3_a570;
    const LEFT: usize = 0x1_45a6_7380;
    const IS_RUNNING: usize = 0x1_45a6_7388;
    const SECONDS: usize = 0x1_45b5_b6d4;

    let world = World::made_up();
    let game = world.game();
    let mut count = 0;
    for seed in 0..30 {
        let random = &mut Random::new(seed);
        let mut pause: ReminderPause = game.settings(seed);
        if seed % 10 == 9 {
            pause.milliseconds = -1;
            // SAFETY: the setting, which is read from where the game's function reads it.
            unsafe { *game.global::<i32>(0x1_4372_fd28) = -1 };
        }
        let mut reminder = Reminder::default();
        // SAFETY: the variables and the signature of `TickLevelUpReminder`.
        unsafe {
            *game.global::<bool>(IS_RUNNING) = false;
            game.function::<unsafe extern "win64" fn()>(ADVANCE)();
            assert!(take_events().is_empty());
            assert!(!reminder.advance(1e9, &pause));

            reminder.start(&pause);
            *game.global::<f32>(LEFT) = pause.milliseconds.cast_unsigned() as f32 * 0.001;
            *game.global::<bool>(IS_RUNNING) = true;
            for _ in 0..200 {
                let seconds = if random.below(4) == 0 { *game.global::<f32>(LEFT) } else { random.between(0.0, 90.0) };
                *game.global::<f32>(SECONDS) = seconds;
                game.function::<unsafe extern "win64" fn()>(ADVANCE)();
                let is_reminded = reminder.advance(seconds, &pause);
                count += usize::from(is_reminded);
                assert_eq!(is_reminded, take_events() == [Event::Reminded]);
            }
            *game.global::<bool>(IS_RUNNING) = false;
        }
    }
    assert!(count > 200, "{count}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn attributes_are_those_of_the_game() {
    let world = World::made_up();
    let game = world.game();
    let _: StartingPoints = game.settings(0);
    for (place, attribute) in Attribute::ALL.into_iter().enumerate() {
        // SAFETY: the signature of `GetSPECIALActorValueInfo`.
        let value = unsafe { game.function::<unsafe extern "win64" fn(u32) -> usize>(0x1_412c_14a0)(place as u32) };
        assert_eq!(attribute.value().id, id_of(value));
    }
    // SAFETY: the function that gives the object with the game's own actor values, which has experience there.
    let experience = unsafe {
        let values = game.function::<unsafe extern "win64" fn() -> usize>(0x1_4006_b1f0)();
        GameForm { address: values }.get::<usize>(0xd0)
    };
    assert_eq!(id_of(experience), EXPERIENCE);
}
