//! The same things and people here and in the game.
//!
//! The game reads the forms from records that are made here, makes the references itself, and fills them with its own
//! functions. Of people it makes the object. Their minds are empty, as only stand-ins look at them.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    load_order::{Plugin, Slot},
    placed::{ActivateParents, PlacedObject, PlacedPerson},
};
use f4_gameplay::activate::{Activation, Labels, Player, Request, TerminalLevels, Uses};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_world::{
    ActorKey, Reference, ReferenceKey, References,
    door::Door,
    item::Item,
    lock::{Lock, LockLevels},
    ownership::{Owner, Ownership, Who},
};
use glam::Vec3;

use super::{
    answers::{self, Answers},
    stand_ins,
};

/// An object of the game.
pub type Object = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(crate) use call;

/// Writes into an object of the game.
pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads from an object of the game.
pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// The number of a form, or 0 for nothing.
pub fn id_of(form: Object) -> u32 {
    if form == 0 { 0 } else { read(form, 0x14) }
}

/// Memory for an object of the game, full of zeros. Nobody frees it.
pub fn zeroed(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

pub const PLAYER: u32 = 0x14;
pub const NEIGHBOR: u32 = 0x0100_0010;
pub const COMPANION: u32 = 0x0100_0011;
/// What is used.
pub const THING: u32 = 0x0100_0100;
/// What it is linked to, or leads to.
pub const SEAT: u32 = 0x0100_0101;
/// What belongs to it.
pub const CHILDREN: [u32; 2] = [0x0100_0102, 0x0100_0103];

/// The name of what is behind a door.
pub const PLACE_BEHIND: &str = "Somewhere";

/// Where people have their race, and references their angles.
pub const RACE: usize = 0x418;
pub const ANGLE: usize = 0xc0;
const POSITION: usize = 0xd0;
const FLAGS: usize = 0x10;
const BASE: usize = 0xe0;
const LIST: usize = 0x100;
const MIND: usize = 0x300;

// Where the game has the labels that it finds by their name.
pub const IS_ASH_PILE: usize = 0x1_459d_7468;
pub const BLOCKS_USE: usize = 0x1_459d_74b8;
pub const NO_WORKBENCH: usize = 0x1_458e_3678;
pub const FEATURED: usize = 0x1_459d_7430;
pub const ALLOWED_IN_COMBAT: usize = 0x1_458e_3608;
pub const POWER_ARMOR: usize = 0x1_458d_e920;

/// The labels that the rules look for, as places in [`Kinds::labels`].
mod label {
    pub const ASH_PILE: usize = 0;
    pub const BLOCKS_USE: usize = 1;
    pub const NO_WORKBENCH: usize = 2;
    pub const ALLOWED_IN_COMBAT: usize = 3;
    pub const POWER_ARMOR: usize = 4;
    pub const NOT_FOR_PLAYER: usize = 5;
    pub const NO_SEAT: usize = 6;
    pub const FEATURED: usize = 7;
    pub const COUNT: usize = 8;
}

/// The sound of taking something from a plant that has none of its own.
pub const HARVEST_SOUND: usize = 0x53;

/// What the tests say about the player.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerFacts {
    pub cannot_use_anything: bool,
    pub has_companion: bool,
    pub can_pass_time: bool,
    pub is_asleep: bool,
    pub greeting_pause: f32,
}

/// What the stand-ins have to find.
#[derive(Default)]
struct Shared {
    handles: HashMap<u32, u32>,
    actors: HashMap<u32, Object>,
    facts: PlayerFacts,
    body: Option<u32>,
    cell_behind: Object,
    place_behind: Object,
    arrivals: Vec<[f32; 6]>,
    /// The only model, if not the things themselves are their models.
    node: Object,
    /// Whether things have a behavior graph, and whether that has the animation that they need.
    graph: Option<bool>,
    is_in_workshop: bool,
    changes: HashMap<u32, u32>,
    /// The models of the stages of what breaks.
    models: Vec<Object>,
}

fn shared() -> MutexGuard<'static, Shared> {
    static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
    SHARED.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn player_facts() -> PlayerFacts {
    shared().facts
}
pub fn actor(id: u32) -> Object {
    shared().actors[&id]
}
pub fn body() -> Option<u32> {
    shared().body
}
pub fn node() -> Object {
    shared().node
}
pub fn set_node(node: Object) {
    shared().node = node;
}
pub fn model() -> Option<bool> {
    shared().graph
}
pub fn is_in_workshop() -> bool {
    shared().is_in_workshop
}
pub fn set_model(graph: Option<bool>, is_in_workshop: bool) {
    let mut shared = shared();
    (shared.graph, shared.is_in_workshop) = (graph, is_in_workshop);
}
pub fn change(thing: u32, bits: u32, is_set: bool) {
    let mut shared = shared();
    let changes = shared.changes.entry(thing).or_default();
    *changes = if is_set { *changes | bits } else { *changes & !bits };
}
pub fn changes_of(thing: u32) -> u32 {
    shared().changes.get(&thing).copied().unwrap_or(0)
}
pub fn stage_of_model(model: Object) -> usize {
    shared().models.iter().position(|&other| other == model).unwrap()
}
pub fn set_models(models: Vec<Object>) {
    shared().models = models;
}
pub fn cell_behind() -> Object {
    let (shared, is_interior) = (shared(), !answers::one_in(4, answers::Question::CellInterior, THING, 0));
    const KIND: usize = 0x40;
    write(shared.cell_behind, KIND, u16::from(is_interior));
    shared.cell_behind
}
pub fn place_behind() -> Object {
    shared().place_behind
}
/// Notes where the game puts the player.
pub fn add_arrival(place: [f32; 6]) {
    shared().arrivals.push(place);
}
/// Where the game put the player since this was asked before.
pub fn take_arrivals() -> Vec<[f32; 6]> {
    std::mem::take(&mut shared().arrivals)
}
pub fn handle(id: u32) -> u32 {
    shared().handles.get(&id).copied().unwrap_or_else(no_handle)
}
pub fn no_handle() -> u32 {
    const NOTHING: Object = 0x1_438c_ce04;
    read(NOTHING, 0)
}
/// Whose handle it is.
pub fn thing_of(handle: u32) -> u32 {
    shared().handles.iter().find(|(_, other)| **other == handle).map_or(0, |(&id, _)| id)
}
/// A reference for whoever lets it go again.
pub fn new_reference() -> Object {
    static OTHER: OnceLock<Object> = OnceLock::new();
    // Each use takes one away, and it must never come to none.
    const COUNT: usize = 0x28;
    let other = *OTHER.get_or_init(|| zeroed(0x200));
    write(other, COUNT, 1000_u32);
    other
}
/// The skill of somebody with locks.
pub fn skill(who: u32) -> f32 {
    answers::pick(answers::Question::Level, who, 1, 110) as f32
}

/// A kind of things, with the same record here and in the game.
#[derive(Debug)]
pub struct Kind {
    pub tag: Tag,
    pub id: u32,
    flags: u32,
    data: Vec<u8>,
    form: Object,
    title: &'static str,
}

impl Kind {
    /// The form of the game.
    pub fn form(&self) -> Object {
        self.form
    }
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}
fn text(tag: &[u8; 4], text: &str) -> Vec<u8> {
    field(tag, &[text.as_bytes(), &[0]].concat())
}
fn number(tag: &[u8; 4], number: u32) -> Vec<u8> {
    field(tag, &number.to_le_bytes())
}

/// All kinds that the tests use, and our forms of them.
pub struct Kinds {
    pub all: Vec<Kind>,
    pub forms: Forms,
    pub lockpick: u32,
    pub item: u32,
    pub key: u32,
    owner: Object,
    /// The numbers of the labels.
    labels: [u32; label::COUNT],
}

impl Kinds {
    pub fn get(&self, id: u32) -> &Kind {
        self.all.iter().find(|kind| kind.id == id).unwrap()
    }

    /// Those that can be used.
    pub fn usable(&self) -> Vec<&Kind> {
        const ONLY_TAKE_PART: [&[u8; 4]; 6] = [b"KEYM", b"LVLI", b"WATR", b"FACT", b"KYWD", b"NPC_"];
        self.all.iter().filter(|kind| !ONLY_TAKE_PART.contains(&&kind.tag.0)).collect()
    }

    /// One that can be used. The types with which most can happen are three times as likely as others.
    pub fn any(&self, random: &mut Random) -> &Kind {
        const RICH: [&[u8; 4]; 5] = [b"CONT", b"DOOR", b"FURN", b"TERM", b"ACTI"];
        let usable = self.usable();
        let mut types: Vec<_> = usable.iter().map(|kind| kind.tag).collect();
        types.sort_unstable();
        types.dedup();
        types.extend([RICH, RICH].into_iter().flatten().map(|&tag| Tag(tag)));
        let tag = types[random.below(types.len() as u32) as usize];
        let kinds: Vec<_> = usable.into_iter().filter(|kind| kind.tag == tag).collect();
        kinds[random.below(kinds.len() as u32) as usize]
    }
}

const VERSION: u16 = 131;

/// The labels that the game finds by number.
fn known() -> MutexGuard<'static, HashMap<u32, Object>> {
    static KNOWN: OnceLock<Mutex<HashMap<u32, Object>>> = OnceLock::new();
    KNOWN.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stands in for what finds a form by its number.
extern "win64" fn find_form(id: u32) -> Object {
    known().get(&id).copied().unwrap_or(0)
}

/// Makes a form of the game from a record.
fn add(game: &Game, all: &mut Vec<Kind>, tag: &[u8; 4], flags: u32, title: &'static str, data: Vec<u8>) -> usize {
    let data = if title.is_empty() { data } else { [text(b"FULL", title), data].concat() };
    let form = game.load_form_with(Tag(*tag), flags, VERSION, &data).address;
    all.push(Kind { tag: Tag(*tag), id: id_of(form), flags, data, form, title });
    all.len() - 1
}

/// Lets a field of a form of the game lead to another form, as the game does when it looks for the forms.
fn link(form: Object, to: &Kind) {
    // No other field before it has such a number. Looking on could leave the form.
    let place = (0x20..0x1a0).step_by(8).find(|&at| read::<u64>(form, at) == u64::from(to.id)).unwrap();
    write(form, place, to.form);
}

fn labels(labels: &[u32]) -> Vec<u8> {
    let bytes: Vec<u8> = labels.iter().flat_map(|label| label.to_le_bytes()).collect();
    if labels.is_empty() { Vec::new() } else { [number(b"KSIZ", labels.len() as u32), field(b"KWDA", &bytes)].concat() }
}

/// The flag of a form that only children can use.
const FOR_CHILDREN: u32 = 1 << 29;

/// Makes terminals and furniture of all kinds.
fn add_seats(game: &Game, all: &mut Vec<Kind>, random: &mut Random, keywords: &[u32; label::COUNT], water: usize) {
    for place in 0..30 {
        let mut kind = [0, 1 << 30, 1 << 31, 3 << 30, 1 << 30][random.below(5) as usize];
        let mut marks = Vec::new();
        for label in [label::NO_WORKBENCH, label::POWER_ARMOR, label::NOT_FOR_PLAYER, label::NO_SEAT] {
            if random.below(5) == 0 {
                marks.push(label);
            }
        }
        let mut bench = [0, 0, 0, 2, 7, 8, 5][random.below(7) as usize];
        if place == 7 {
            // One has only the label that a seat is none.
            (marks, kind, bench) = (vec![label::NO_SEAT], 1 << 30, 0);
        }
        let mut data = labels(&marks.iter().map(|&place| keywords[place]).collect::<Vec<_>>());
        data.extend(number(b"MNAM", kind | 1));
        data.extend(field(b"WBDT", &[bench]));
        if place % 6 == 0 {
            data.extend(text(b"ATTX", "Rest"));
        }
        let is_terminal = place < 6;
        let is_wet = !is_terminal && place % 5 == 0;
        if is_wet {
            data.extend(number(b"WNAM", all[water].id));
        }
        let tag = if is_terminal { b"TERM" } else { b"FURN" };
        let flags = if random.below(2) == 0 { FOR_CHILDREN } else { 0 };
        let new = add(game, all, tag, flags, if is_terminal { "Computer" } else { "Chair" }, data);
        if is_wet {
            link(all[new].form, &all[water]);
        }
    }
}

/// Reads all kinds with our own code.
fn read_back(all: &[Kind]) -> Forms {
    let header = |tag: &[u8; 4], size: usize, numbers: [u32; 4]| {
        let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
        tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect::<Vec<u8>>()
    };
    let mut plugin = header(b"TES4", 0, [1, 0, 0, VERSION.into()]);
    for kind in all {
        plugin.extend(header(&kind.tag.0, kind.data.len(), [kind.flags, kind.id, 0, VERSION.into()]));
        plugin.extend(&kind.data);
    }
    let mut forms = Forms::default();
    let made_up =
        Plugin { name: "made up.esm".to_owned(), header: Header::default(), slot: Slot::Normal(0), masters: vec![] };
    forms.load(&made_up, &plugin, None).unwrap();
    forms
}

fn make_kinds(game: &Game) -> Kinds {
    let mut all = Vec::new();
    let all = &mut all;
    let random = &mut Random::new(7);
    // Forms look for their labels as they are read, and not later.
    let keywords = [(); label::COUNT].map(|()| {
        let keyword = add(game, all, b"KYWD", 0, "", vec![]);
        known().insert(all[keyword].id, all[keyword].form);
        all[keyword].id
    });
    let labels = |places: &[usize]| labels(&places.iter().map(|&place| keywords[place]).collect::<Vec<_>>());
    let lockpick = add(game, all, b"MISC", 0, "Bobby Pin", vec![]);
    let item = add(game, all, b"MISC", 0, "Bottle", vec![]);
    let key = add(game, all, b"KEYM", 0, "Old Key", vec![]);
    let list = add(game, all, b"LVLI", 0, "", vec![]);
    let water = add(game, all, b"WATR", 0, "Pond", vec![]);
    let owner = add(game, all, b"FACT", 0, "Traders", vec![]);
    add(game, all, b"NPC_", 0, "Somebody", vec![]);
    for place in 0..6 {
        let title = if place == 0 { "" } else { "Gate" };
        let flags = [0, 2, 0x10, 0x40, 0x42, 0][place];
        let mut data = field(b"FNAM", &[flags]);
        if place % 2 == 1 {
            data.extend([text(b"ONAM", "Push"), text(b"CNAM", "Pull"), number(b"SNAM", 0x61)].concat());
        }
        add(game, all, b"DOOR", 0, title, data);
    }
    for flags in [0, 2, 4, 6] {
        add(game, all, b"CONT", 0, "Crate", field(b"DATA", &[flags, 0, 0, 0, 0]));
    }
    for place in 0..10 {
        let mut data = labels(&[label::ASH_PILE, label::POWER_ARMOR][..usize::from(place % 5 == 0)]);
        data.extend(field(b"FNAM", &[if place % 3 == 0 { 0x10 } else { 0 }, 0]));
        if place % 2 == 0 {
            data.extend(number(b"VNAM", 0x62));
        }
        if place % 4 == 1 {
            data.extend(text(b"ATTX", "Ring"));
        }
        let is_wet = place % 4 == 2;
        if is_wet {
            data.extend(number(b"WNAM", all[water].id));
        }
        let new = add(game, all, b"ACTI", if place < 5 { FOR_CHILDREN } else { 0 }, "Lever", data);
        if is_wet {
            link(all[new].form, &all[water]);
        }
    }
    add(game, all, b"TACT", 0, "Speaker", vec![]);
    add(game, all, b"TACT", 0, "Radio", text(b"ATTX", "Listen"));
    for place in 0..4 {
        let product = [item, list, item, item][place];
        let mut data = if place == 3 { vec![] } else { number(b"PFIG", all[product].id) };
        if place == 0 {
            data.extend([number(b"SNAM", 0x63), text(b"ATTX", "Pluck")].concat());
        }
        for tag in [b"FLOR", b"TREE"] {
            let title = if place == 2 && tag == b"TREE" { "" } else { "Melon" };
            // The chances of a tree and how it moves are not looked at, and neither is a word of its own.
            let data = if tag == b"TREE" { data[..data.len().min(20)].to_vec() } else { data.clone() };
            let new = add(game, all, tag, 0, title, data);
            if place != 3 {
                link(all[new].form, &all[product]);
            }
        }
    }
    add_seats(game, all, random, &keywords, water);
    for place in 0..2_u32 {
        let mut data = vec![0; 64];
        data[12..16].copy_from_slice(&(place * 2).to_le_bytes());
        add(game, all, b"LIGH", 0, "Lantern", field(b"DATA", &data));
    }
    for flags in [0, 2, 4, 6] {
        add(game, all, b"BOOK", 0, "Diary", field(b"DNAM", &[flags, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    }
    for tag in [b"NOTE", b"ALCH", b"AMMO", b"STAT", b"MSTT", b"IDLM"] {
        add(game, all, tag, 0, if tag == b"IDLM" { "" } else { "Object" }, vec![]);
    }

    let forms = read_back(all);
    let id = |place: usize| all[place].id;
    Kinds {
        forms,
        lockpick: id(lockpick),
        item: id(item),
        key: id(key),
        owner: all[owner].form,
        labels: keywords,
        all: std::mem::take(all),
    }
}

/// Makes somebody, with tables of functions of their own, in which some are replaced.
fn make_actor(game: &Game, id: u32, base: Object) -> Object {
    const ACTOR_SIZE: usize = 0x490;
    const PLAYER_SIZE: usize = 0xe10;
    const TABLE_SIZE: usize = 0x900;
    let made = game.create_form(PlacedPerson::TAG).unwrap().address;
    // The player has more fields, which are all zero, and there is nothing else of theirs in this object.
    let who = zeroed(PLAYER_SIZE);
    // SAFETY: the game made an object of this size, and the new one is larger.
    unsafe { std::ptr::copy_nonoverlapping(made as *const u8, who as *mut u8, ACTOR_SIZE) };
    for part in [0x0, 0x58, 0x128] {
        // Before its first function, a table has what the class is, which casts look at.
        let table = zeroed(TABLE_SIZE + 16) + 8;
        let original = read::<Object>(who, part);
        // SAFETY: the tables of the executable are followed by others.
        unsafe { std::ptr::copy_nonoverlapping((original - 8) as *const u8, (table - 8) as *mut u8, TABLE_SIZE) };
        for &(_, place, stand_in) in stand_ins::OF_ACTORS.iter().filter(|(of, ..)| *of == part) {
            write(table, place, stand_in);
        }
        write(who, part, table);
    }
    // It counts who holds on to it, and has its place in the table of those who can be found, which is not that of the
    // object that it was copied from.
    const COUNT: usize = 0x28;
    write(who, COUNT, 1_u32);
    write(who, 0x14, id);
    write(who, BASE, base);
    write(who, RACE, zeroed(0x800));
    who
}

static PARTS: OnceLock<Kinds> = OnceLock::new();

/// The item that the tests give away.
pub fn item() -> Object {
    let kinds = PARTS.get().unwrap();
    kinds.get(kinds.item).form
}

/// The game, prepared for these tests.
pub fn alone() -> (MutexGuard<'static, Game>, &'static Kinds) {
    /// Where the game has the player, twice.
    const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
    /// Where it has labels and the lockpick.
    const LABELS: [(usize, usize); 6] = [
        (IS_ASH_PILE, label::ASH_PILE),
        (BLOCKS_USE, label::BLOCKS_USE),
        (NO_WORKBENCH, label::NO_WORKBENCH),
        (FEATURED, label::FEATURED),
        (ALLOWED_IN_COMBAT, label::ALLOWED_IN_COMBAT),
        (POWER_ARMOR, label::POWER_ARMOR),
    ];
    const LOCKPICK: usize = 0x1_459d_6f60;
    /// What it only passes on, such as the camera and the lists of who is near.
    const PASSED_ON: [usize; 8] = [
        0x1_458c_eb28,
        0x1_458c_ee98,
        0x1_458d_0ae8,
        0x1_458d_0aa0,
        0x1_458d_0778,
        0x1_458c_eb30,
        0x1_458d_42c0,
        0x1_45aa_4288,
    ];
    const FIND_FORM: usize = 0x1_4015_2c90;
    let mut game = game();
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        // The game holds on to references by places in a table, which it only prepares when it starts.
        call!(game, 0x1_40d4_d320, fn());
        // SAFETY: it has the signature of the original.
        unsafe { game.replace(FIND_FORM, find_form as *const c_void) };
        let kinds = make_kinds(&game);
        let base = kinds.all.iter().find(|kind| kind.tag.0 == *b"NPC_").unwrap().form;
        let people = [PLAYER, NEIGHBOR, COMPANION].map(|id| (id, make_actor(&game, id, base)));
        stand_ins::put_in(&mut game);
        let set = |address: usize, value: Object| {
            // SAFETY: a pointer of the game, which nothing else uses now.
            unsafe { *game.global::<Object>(address) = value };
        };
        for place in PLAYERS {
            set(place, people[0].1);
        }
        for (place, label) in LABELS {
            set(place, kinds.get(kinds.labels[label]).form);
        }
        set(LOCKPICK, kinds.get(kinds.lockpick).form);
        for place in PASSED_ON {
            set(place, zeroed(0x1000));
        }
        // The list of forms that the code asks for by place.
        let label = |label: usize| kinds.get(kinds.labels[label]).form;
        let listed = [(221, label(label::NO_SEAT)), (224, label(label::NOT_FOR_PLAYER)), (169, HARVEST_SOUND)];
        let objects = call!(game, 0x1_4006_b2a0, fn() -> Object);
        for (place, form) in listed {
            write(objects, 0x20 + place * 8, form);
        }
        let place_behind = zeroed(8);
        let name = [PLACE_BEHIND.as_bytes(), &[0]].concat();
        call!(game, 0x1_41b4_2740, fn(Object, *const u8) -> Object, place_behind, name.as_ptr());
        let mut shared = shared();
        shared.actors.extend(people);
        shared.cell_behind = zeroed(0x200);
        shared.place_behind = place_behind;
        drop(shared);
        assert!(PARTS.set(kinds).is_ok());
    });
    stand_ins::put_in(&mut game);
    set_node(0);
    shared().changes.clear();
    (game, PARTS.get().unwrap())
}

/// One thing with its neighbors, both here and in the game.
pub struct Stage<'g> {
    pub game: &'g Game,
    pub kinds: &'static Kinds,
    pub references: References,
    pub uses: Uses,
    pub answers: Answers,
    pub player: Player,
    pub lock_levels: LockLevels,
    pub terminals: TerminalLevels,
    pub theirs: HashMap<u32, Object>,
    pub keys: HashMap<u32, ReferenceKey>,
    /// What the records of the things would say about their parents.
    parents: HashMap<u32, ActivateParents>,
}

impl<'g> Stage<'g> {
    /// Random people around a random thing of a kind.
    pub fn new(game: &'g Game, kinds: &'static Kinds, kind: &Kind, random: &mut Random) -> Self {
        let mut references = References::default();
        let person = kinds.all.iter().find(|kind| kind.tag.0 == *b"NPC_").map(|kind| Link::new(FormId(kind.id)));
        let actors = [PLAYER, NEIGHBOR, COMPANION].map(|id| {
            let mut actor = Reference::actor(FormId(id));
            actor.base = person;
            (id, references.add(actor).unwrap())
        });
        let key = |place: usize| -> ActorKey { references.actor(actors[place].1).unwrap() };
        let mut odds = |rarity| random.below(rarity) == 0;
        let has_companion = odds(3);
        let player = Player {
            key: key(0),
            cannot_use_anything: odds(20),
            is_child: odds(8),
            commanded: has_companion.then(|| key(2)),
            is_choosing_target: odds(4),
            is_sentenced: odds(4),
            is_escaping: odds(2),
            can_pass_time: odds(2),
            is_asleep: odds(6),
            is_made_to_use: odds(2),
            greeting_pause: if odds(4) { 1.5 } else { 0.0 },
        };
        let answers = Answers {
            ids: actors.iter().map(|&(id, key)| (key, id)).collect(),
            names: HashMap::new(),
            owners: HashMap::new(),
            bodies: HashMap::new(),
            ash_piles: kinds
                .all
                .iter()
                .filter(|kind| kind.data.windows(4).any(|bytes| bytes == kinds.labels[label::ASH_PILE].to_le_bytes()))
                .map(|kind| kind.id)
                .collect(),
        };
        let mut this = Self {
            game,
            kinds,
            references,
            uses: Uses::default(),
            answers,
            player,
            lock_levels: game.settings(random.number()),
            terminals: game.settings(0),
            theirs: shared().actors.clone(),
            keys: actors.into_iter().collect(),
            parents: HashMap::new(),
        };
        this.add(THING, kind);
        this.add_neighbors(kind, random);
        this.prepare_people(random);
        this.describe(random);
        this.forget_changes();
        shared().changes.clear();
        this
    }

    /// Puts a thing into both worlds.
    pub fn add(&mut self, id: u32, kind: &Kind) {
        /// It is ready for use, and never moves between those that are there for now and for good.
        const IS_READY: u32 = 1 << 3;
        const IS_PERSISTENT: u16 = 1 << 6;
        let theirs = self.game.create_form(PlacedObject::TAG).unwrap().address;
        write(theirs, 0x14, id);
        write(theirs, FLAGS, IS_READY);
        write(theirs, 0x18, read::<u16>(theirs, 0x18) | IS_PERSISTENT);
        write(theirs, BASE, kind.form);
        let mut ours = Reference::object(FormId(id));
        ours.base = Some(Link::new(FormId(kind.id)));
        let key = self.references.add(ours).unwrap();
        self.answers.ids.insert(key, id);
        self.answers.names.insert(id, kind.title);
        self.theirs.insert(id, theirs);
        self.keys.insert(id, key);
    }

    fn list(&self, id: u32) -> Object {
        read(self.theirs[&id], LIST)
    }

    fn handle_of(&self, id: u32) -> u32 {
        let mut handle = 0;
        call!(self.game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, self.theirs[&id], &mut handle);
        handle
    }

    /// What the thing is linked to, and what belongs to it.
    fn add_neighbors(&mut self, kind: &Kind, random: &mut Random) {
        let of = |tag: &[u8; 4]| self.kinds.all.iter().filter(|kind| kind.tag.0 == *tag).collect::<Vec<_>>();
        let (doors, levers, chairs) = (of(b"DOOR"), of(b"ACTI"), of(b"FURN"));
        let pick = |list: &[&'static Kind], random: &mut Random| list[random.below(list.len() as u32) as usize];
        let is_door = kind.tag.0 == *b"DOOR";
        self.add(SEAT, pick(if is_door { &doors } else { &chairs }, random));
        if random.below(2) == 0 {
            call!(self.game, 0x1_4048_1020, fn(Object, Object, Object), self.theirs[&THING], self.theirs[&SEAT], 0);
            self.references.set_linked(self.keys[&THING], None, Some(Link::new(FormId(SEAT))));
        }
        for child in CHILDREN {
            if random.below(3) > 0 {
                continue;
            }
            self.add(child, pick(&levers, random));
            let delay = [0.0, 0.0, 0.5, 1.5][random.below(4) as usize];
            self.add_parent(child, THING, delay, random.below(2) == 0);
        }
        let only_through_others = random.below(8) == 0;
        if only_through_others || random.below(8) == 0 {
            // Two things that use each other never come to an end in the original.
            let parent = [PLAYER, NEIGHBOR][random.below(2) as usize];
            self.add_parent(THING, parent, 0.0, only_through_others);
        }
        let handles: Vec<_> = self.theirs.keys().map(|&id| (id, self.handle_of(id))).collect();
        shared().handles = handles.into_iter().collect();
    }

    /// Lets something be used when something else is.
    pub fn add_parent(&mut self, child: u32, parent: u32, delay: f32, is_only_for_parents: bool) {
        let (list, parent_object) = (self.list(child), self.theirs[&parent]);
        call!(self.game, 0x1_4008_ea30, fn(Object, Object), list, parent_object);
        let data = call!(self.game, 0x1_4008_e820, fn(Object, Object) -> Object, list, parent_object);
        write(data, 4, delay);
        call!(self.game, 0x1_4008_ef60, fn(Object, bool), list, is_only_for_parents);
        call!(self.game, 0x1_4008_f080, fn(Object, Object), self.list(parent), self.theirs[&child]);
        let record = self.parents.entry(child).or_insert_with(|| ActivateParents { flags: 0, parents: Vec::new() });
        record.flags = is_only_for_parents.into();
        let link = Some(Link::new(FormId(parent)));
        record.parents.retain(|&(other, _)| other != link);
        record.parents.push((link, delay));
        self.uses.parents.add(self.keys[&child], FormId(child), record);
    }

    /// Writes what the game itself reads about people.
    fn prepare_people(&mut self, random: &mut Random) {
        let Player { is_child, is_choosing_target, is_sentenced, is_escaping, is_made_to_use, .. } = self.player;
        for id in [PLAYER, NEIGHBOR, COMPANION] {
            let who = self.theirs[&id];
            let user = f4_gameplay::activate::Surroundings::user(
                &self.answers,
                self.references.actor(self.keys[&id]).unwrap(),
            );
            static MINDS: OnceLock<[Object; 3]> = OnceLock::new();
            let minds = MINDS.get_or_init(|| {
                [PLAYER, NEIGHBOR, COMPANION].map(|id| {
                    let mind = zeroed(0x100);
                    write(mind, 0, id);
                    mind
                })
            });
            let mind = minds.iter().copied().find(|&mind| read::<u32>(mind, 0) == id).unwrap();
            write(who, MIND, if user.has_mind { mind } else { 0 });
            const STATE: usize = 0x134;
            write(who, STATE, if user.is_interacting { 0x4_0000_u32 } else { 0 });
            let race = u32::from(id == PLAYER && is_child) << 2 | u32::from(user.cannot_open_doors) << 20;
            write(read::<Object>(who, RACE), 0x1a0, race);
            let position = Vec3::from_array([0.0; 3].map(|_: f32| random.between(-900.0, 900.0)));
            let angle = Vec3 { x: random.between(-1.0, 1.0), y: 0.0, z: random.between(-3.0, 3.0) };
            write(who, POSITION, position.to_array());
            write(who, ANGLE, angle.to_array());
            let ours = self.references.get_mut(self.keys[&id]).unwrap();
            ours.position = position;
            ours.angle = angle;
        }
        let player = self.theirs[&PLAYER];
        write(player, 0xb28, if is_choosing_target { 3_u32 } else { 1 });
        write(player, 0xa30, u32::from(is_sentenced) * 5);
        write(player, 0xdfc, u8::from(is_escaping) << 7);
        write(player, 0xa58, if is_made_to_use { handle(SEAT) } else { no_handle() });
        shared().facts = PlayerFacts {
            cannot_use_anything: self.player.cannot_use_anything,
            has_companion: self.player.commanded.is_some(),
            can_pass_time: self.player.can_pass_time,
            is_asleep: self.player.is_asleep,
            greeting_pause: self.player.greeting_pause,
        };
    }

    /// Gives the thing a random state.
    fn describe(&mut self, random: &mut Random) {
        const DESTROYED: u32 = 1 << 23;
        const INACCESSIBLE: u32 = 1 << 8;
        const HARVESTED: u32 = 1 << 13;
        let (key, theirs, list) = (self.keys[&THING], self.theirs[&THING], self.list(THING));
        for (flag, rarity) in [(DESTROYED, 20), (INACCESSIBLE, 20), (HARVESTED, 5)] {
            if random.below(rarity) == 0 {
                self.references.get_mut(key).unwrap().flags |= flag;
                write(theirs, FLAGS, read::<u32>(theirs, FLAGS) | flag);
            }
        }
        for id in [THING, SEAT] {
            let position = [0.0; 3].map(|_: f32| random.between(-900.0, 900.0));
            let angle = [0.0; 3].map(|_: f32| random.between(-1.5, 1.5));
            write(self.theirs[&id], POSITION, position);
            write(self.theirs[&id], ANGLE, angle);
            let ours = self.references.get_mut(self.keys[&id]).unwrap();
            (ours.position, ours.angle) = (position.into(), angle.into());
        }

        // Whether it does what is usual for it, and whether it is open.
        const OPEN: u8 = 4;
        let actions = u8::from(random.below(8) > 0) | if random.below(2) == 0 { OPEN } else { 0 };
        self.references.get_mut(key).unwrap().actions = actions;
        self.write_actions(THING);

        let limits = [0, 0, 0, 0, 0, Uses::IS_BLOCKED, Uses::IS_IGNORED][random.below(7) as usize];
        if limits != 0 {
            self.uses.limits.insert(key, limits);
            call!(self.game, 0x1_4009_83b0, fn(Object, u32, bool), list, limits, true);
        }
        let is_door = self.kinds.get(read(read::<Object>(theirs, BASE), 0x14)).tag.0 == *b"DOOR";
        if is_door && random.below(3) > 0 {
            self.lead(random);
        }
        if random.below(4) > 0 {
            self.lock(random);
        }
        if random.below(2) == 0 {
            let is_no_crime = random.below(3) == 0;
            let owner = self.kinds.owner;
            call!(self.game, 0x1_4008_6740, fn(Object, Object, bool), list, owner, is_no_crime);
            let who = Who::Base(Link::<Any>::new(FormId(id_of(owner))));
            let ownership = Ownership { owner: Some(Owner { who, is_no_crime }), ..Ownership::default() };
            self.references.extra.ownerships.insert(key, ownership);
            self.answers.owners.insert(THING, "Traders".to_owned());
        }
        if random.below(4) == 0 {
            let count = random.below(5) as i16;
            call!(self.game, 0x1_4008_6fb0, fn(Object, i16), list, count);
            let mut item = Item::default();
            item.set_count(count);
            self.references.extra.items.insert(key, item);
        }
        if random.below(6) == 0 {
            self.set_opener(THING, NEIGHBOR);
        }
        let body = [None, Some(COMPANION), Some(SEAT)][random.below(3) as usize];
        shared().body = body;
        if let Some(body) = body {
            for id in [THING, CHILDREN[0], CHILDREN[1], SEAT] {
                self.answers.bodies.insert(id, self.keys[&body]);
            }
        }
    }

    /// Lets somebody open or close something just now.
    pub fn set_opener(&mut self, id: u32, opener: u32) {
        self.uses.openers.insert(self.keys[&id], self.keys[&opener]);
        call!(self.game, 0x1_4008_f490, fn(Object, &u32), self.list(id), &self.handle_of(opener));
    }

    /// Gives the thing in the game the same actions as ours.
    pub fn write_actions(&self, id: u32) {
        const ACTIONS: usize = 0x18;
        let list = self.list(id);
        // The game makes room for the actions when somebody used it.
        call!(self.game, 0x1_4009_69c0, fn(Object, u32, Object), list, 2, self.theirs[&id]);
        let actions = self.references.get(self.keys[&id]).unwrap().actions;
        write(call!(self.game, 0x1_4004_36a0, fn(Object, u8) -> Object, list, 0xd), ACTIONS, actions);
    }

    /// Lets the thing, which is a door, lead to the other one.
    fn lead(&mut self, random: &mut Random) {
        const SIZE: usize = 0x28;
        /// Where the game keeps the room on the way.
        const WAY: usize = 0;
        let teleport = zeroed(SIZE);
        call!(self.game, 0x1_400d_fe90, fn(Object) -> Object, teleport);
        let flags = random.below(8) as u8;
        write(teleport, 8, self.handle_of(SEAT));
        write(teleport, 0x24, flags);
        let has_way = random.below(3) == 0;
        if has_way {
            write(teleport, WAY, cell_behind());
        }
        call!(self.game, 0x1_4008_63c0, fn(Object, Object) -> Object, self.list(THING), teleport);
        let cell = has_way.then(|| Link::new(FormId(0x0200_0000)));
        let other = Some(Link::new(FormId(SEAT)));
        self.references.set_door(self.keys[&THING], Some(Door { other, flags, cell, ..Door::default() }));
    }

    fn lock(&mut self, random: &mut Random) {
        let level = [0, 25, 50, 75, 100, 251, 252, 253, 254, 255, 255, 255, 255, 255][random.below(14) as usize];
        let flags = u8::from(random.below(5) > 0) | if random.below(3) == 0 { Lock::IS_LEVELED } else { 0 };
        let has_key = random.below(3) > 0;
        let theirs = call!(self.game, 0x1_4047_fd20, fn(Object) -> Object, self.theirs[&THING]);
        write(theirs, 0, level);
        write(theirs, 8, if has_key { self.kinds.get(self.kinds.key).form } else { 0 });
        write(theirs, 0x10, flags);
        let key = has_key.then(|| Link::new(FormId(self.kinds.key)));
        self.references.extra.locks.insert(self.keys[&THING], Lock { level, key, flags, failed_tries: 0 });
    }

    fn forget_changes(&mut self) {
        for &key in self.keys.values() {
            self.references.get_mut(key).unwrap().changes = f4_save::ReferenceChanges::empty();
        }
    }

    /// The rules of ours for this stage.
    pub fn with<R>(
        &mut self,
        requests: &mut Vec<Request>,
        action: impl FnOnce(&mut Activation<'_, Answers>) -> R,
    ) -> R {
        let keyword = |label: usize| Some(Link::new(FormId(self.kinds.labels[label])));
        let labels = Labels {
            ash_pile: keyword(label::ASH_PILE),
            blocks_use: keyword(label::BLOCKS_USE),
            is_no_workbench: keyword(label::NO_WORKBENCH),
            allowed_in_combat: keyword(label::ALLOWED_IN_COMBAT),
            power_armor: keyword(label::POWER_ARMOR),
            not_for_player: keyword(label::NOT_FOR_PLAYER),
            is_no_seat: keyword(label::NO_SEAT),
            is_featured: keyword(label::FEATURED),
            lockpick: Some(Link::new(FormId(self.kinds.lockpick))),
        };
        action(&mut Activation {
            forms: &self.kinds.forms,
            references: &mut self.references,
            uses: &mut self.uses,
            surroundings: &self.answers,
            player: self.player,
            labels,
            lock_levels: self.lock_levels,
            terminals: self.terminals,
            requests,
        })
    }

    /// The state of the thing in both worlds, as far as using it can change it: its flags, what it does when it is used,
    /// whether it is locked, who opens it, and whether a save has to say that it is harvested.
    pub fn states(&self) -> [(u32, u8, Option<bool>, u32, bool); 2] {
        const KEPT: u32 = 1 << 23 | 1 << 13 | 1 << 8;
        const EMPTY: u32 = f4_save::ObjectChanges::EMPTY.bits();
        let (key, theirs, list) = (self.keys[&THING], self.theirs[&THING], self.list(THING));
        let ours = self.references.get(key).unwrap();
        let lock = call!(self.game, 0x1_4047_fee0, fn(Object) -> Object, theirs);
        let mut opener = 0;
        call!(self.game, 0x1_4008_f460, fn(Object, &mut u32) -> Object, list, &mut opener);
        let our_opener = self.uses.openers.get(key).map_or(0, |&opener| self.answers.id(opener));
        let actions = call!(self.game, 0x1_4009_63c0, fn(Object) -> u8, list);
        [
            (
                ours.flags & KEPT,
                ours.actions,
                self.references.lock(key).map(Lock::is_locked),
                our_opener,
                ours.changes.bits() & EMPTY != 0,
            ),
            (
                read::<u32>(theirs, FLAGS) & KEPT,
                actions,
                (lock != 0).then(|| read::<u8>(lock, 0x10) & 1 != 0),
                thing_of(opener),
                changes_of(THING) & EMPTY != 0,
            ),
        ]
    }
}
