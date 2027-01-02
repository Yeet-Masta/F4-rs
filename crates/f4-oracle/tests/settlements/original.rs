//! The game's side: references whose values and keywords the tests choose.

use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_formats::plugin::Tag;
use f4_forms::{FormId, FormType, activator::Activator, effect::Spline, keyword::Keyword, placed::PlacedObject};
use f4_oracle::{
    game::{Game, game, text},
    records::GameForm,
};

/// A reference, a form or another object of the game.
pub type Object = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(crate) use call;

/// Actor values, by where the game's table of them has each.
pub mod value {
    pub const GENERATED: usize = 0x340;
    pub const RADIUS: usize = 0x348;
    pub const REQUIRED: usize = 0x350;
    pub const SHARES_WHEN_SNAPPED: usize = 0x3f8;
    pub const TAKES_WIRES: usize = 0x400;
    pub const FOOD: usize = 0x358;
    pub const WATER: usize = 0x360;
    pub const SAFETY: usize = 0x368;
    pub const BED: usize = 0x370;
    pub const GATE: usize = 0x408;
    pub const GATE_OUTPUT: usize = 0x410;
}

/// Where the game has the forms that it knows by name.
pub mod known {
    pub const USES_POWER: usize = 0x1_458d_f800;
    pub const USES_POWER_VALUE: usize = 0x1_458d_f838;
    pub const TAKES_WIRES: usize = 0x1_458d_f8e0;
    pub const ITEM: usize = 0x1_458d_ff40;
    pub const WORK_OBJECT: usize = 0x1_459d_72a8;
    pub const IS_RESOURCE: usize = 0x1_458e_0058;
    pub const MISSING_FOOD: usize = 0x1_458e_04b8;
    pub const MISSING_WATER: usize = 0x1_458e_04f0;
    pub const MISSING_SAFETY: usize = 0x1_458e_0528;
    pub const POPULATION: usize = 0x1_459d_c670;
    pub const ROBOTS: usize = 0x1_459d_c6a8;
    pub const HAPPINESS: usize = 0x1_459d_c6e0;
    pub const HAPPINESS_TARGET: usize = 0x1_459d_c750;
    /// The actor values of jobs from the fourth on, in the order of the original.
    pub const JOBS: [usize; 7] =
        [0x1_458e_05d0, 0x1_458e_0608, 0x1_458e_0640, 0x1_458e_0678, 0x1_458e_06b0, 0x1_458e_06e8, 0x1_458e_0720];
    /// The settlements whose resources have to be added up again.
    pub const WAITING: usize = 0x1_458e_0778;
    pub const PROVISIONER: usize = 0x1_458e_0598;
    pub const WORKSHOP: usize = 0x1_458d_fde8;
}

/// An actor value of one thing. What it is now is the sum.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Value {
    pub base: f32,
    pub damage: f32,
    /// What else changes it.
    pub rest: f32,
}

impl Value {
    pub fn now(&self) -> f32 {
        self.base + self.rest + self.damage
    }
}

/// What the stand-ins know and were told.
#[derive(Default)]
pub struct World {
    pub forms: HashMap<u32, Object>,
    /// By the thing, and the address of the actor value.
    pub values: HashMap<(Object, Object), Value>,
    pub keywords: HashSet<(Object, Object)>,
    pub open: HashSet<Object>,
    pub broken: HashSet<Object>,
    pub sizes: HashMap<Object, f32>,
    /// What the world of physics finds near something that gives power.
    pub near: HashMap<Object, Vec<Object>>,
    /// Things that got power or lost it, and whether they have it now.
    pub told: Vec<(Object, bool)>,
    /// Events for the animations of things.
    pub events: Vec<(Object, String)>,
    /// Actors that cannot move.
    pub machines: HashSet<Object>,
    pub dead: HashSet<Object>,
    /// Who works at a thing, by its list of extra data.
    pub owners: HashMap<Object, Object>,
    /// Bases of furniture that one can sleep on.
    pub beds: HashSet<Object>,
    pub workbench: Object,
    /// How much there is to eat and to drink in the workbench.
    pub stored: [u32; 2],
    /// The base of all switches.
    pub switch: Object,
}

pub fn world() -> MutexGuard<'static, World> {
    static WORLD: OnceLock<Mutex<World>> = OnceLock::new();
    WORLD.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a reference has its base, its list of extra data, its keywords, its values and its animations.
const BASE: usize = 0xe0;
const EXTRA: usize = 0x100;
const KEYWORDS: usize = 0x50;
const VALUES: usize = 0x58;
const ANIMATIONS: usize = 0x48;
const ID: usize = 0x14;
pub const POSITION: usize = 0xd0;

/// Writes into an object of the game.
pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// The items of an array of the game.
pub fn array<T: Copy>(object: Object, offset: usize) -> Vec<T> {
    // SAFETY: the tests only name places of arrays with items of this type.
    unsafe { GameForm { address: object }.array(offset) }
}

/// Memory of the game that is never freed.
pub fn room(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

extern "win64" fn find_form(id: u32) -> Object {
    world().forms.get(&id).copied().unwrap_or(0)
}

/// The actor value of the thing with this owner of actor values.
fn change_value<R>(owner: Object, value: Object, action: impl FnOnce(&mut Value) -> R) -> R {
    action(world().values.entry((owner - VALUES, value)).or_default())
}

/// Damage is one of three things that change actor values.
fn assert_damage(kind: u32) {
    const DAMAGE: u32 = 2;
    assert_eq!(kind, DAMAGE);
}

extern "win64" fn current_value(owner: Object, value: Object) -> f32 {
    change_value(owner, value, |value| value.now())
}

extern "win64" fn base_value(owner: Object, value: Object) -> f32 {
    change_value(owner, value, |value| value.base)
}

extern "win64" fn set_base(owner: Object, value: Object, number: f32) {
    change_value(owner, value, |value| value.base = number);
}

extern "win64" fn change_base(owner: Object, value: Object, number: f32) {
    change_value(owner, value, |value| value.base += number);
}

extern "win64" fn change_damage(owner: Object, kind: u32, value: Object, number: f32) {
    assert_damage(kind);
    change_value(owner, value, |value| value.damage += number);
}

extern "win64" fn damage(owner: Object, kind: u32, value: Object) -> f32 {
    assert_damage(kind);
    change_value(owner, value, |value| value.damage)
}

extern "win64" fn restore_value(owner: Object, value: Object, number: f32) {
    change_value(owner, value, |value| value.damage = (value.damage + number).min(0.0));
}

extern "win64" fn set_value(owner: Object, value: Object, number: f32) {
    change_value(owner, value, |value| value.rest = number - value.base - value.damage);
}

extern "win64" fn has_keyword(owner: Object, keyword: Object, _: Object) -> bool {
    world().keywords.contains(&(owner - KEYWORDS, keyword))
}

extern "win64" fn notify(owner: Object, event: Object) -> bool {
    /// The text of a shared string.
    const TEXT: usize = 0x1_401b_2e10;
    // SAFETY: the test that runs holds the game, which called this. The signature is that of the original.
    let text_of: unsafe extern "win64" fn(Object) -> *const u8 = unsafe { std::mem::transmute(TEXT) };
    // SAFETY: the game passes a shared string.
    let event = unsafe { text(text_of(event)) };
    world().events.push((owner - ANIMATIONS, event));
    true
}

extern "win64" fn is_switch(base: Object) -> bool {
    base == world().switch
}

extern "win64" fn open_state(thing: Object) -> i32 {
    const OPEN: i32 = 1;
    const CLOSED: i32 = 3;
    if world().open.contains(&thing) { OPEN } else { CLOSED }
}

extern "win64" fn needs_repair(thing: Object) -> bool {
    world().broken.contains(&thing)
}

extern "win64" fn size_of_model(thing: Object) -> f32 {
    world().sizes.get(&thing).copied().unwrap_or(0.0)
}

extern "win64" fn update_power(thing: Object, is_off: bool) {
    world().told.push((thing, !is_off));
}

extern "win64" fn nothing() {}

/// The object with all forms that the game knows by name. Nobody here looks for more in it than one keyword.
extern "win64" fn default_objects() -> Object {
    static OBJECTS: OnceLock<Object> = OnceLock::new();
    *OBJECTS.get_or_init(|| room(0xe00))
}

extern "win64" fn is_machine(thing: Object) -> bool {
    world().machines.contains(&thing)
}

extern "win64" fn is_dead(thing: Object, _: bool) -> bool {
    world().dead.contains(&thing)
}

extern "win64" fn worker(extra: Object) -> Object {
    world().owners.get(&extra).copied().unwrap_or(0)
}

extern "win64" fn is_bed(base: Object) -> bool {
    world().beds.contains(&base)
}

/// Gives the workbench as the only place where things are stored.
extern "win64" fn find_containers(containers: Object, _: bool) {
    /// Adds a reference to such a list, which then counts as one that holds on to it.
    const ADD: usize = 0x1_4021_ecb0;
    let workbench = world().workbench;
    // SAFETY: the test that runs holds the game, which called this. The signature is that of the original.
    let add: unsafe extern "win64" fn(Object, &Object) -> u32 = unsafe { std::mem::transmute(ADD) };
    // SAFETY: the list is the one that the game wants to have filled.
    unsafe { add(containers, &workbench) };
}

extern "win64" fn has_container(thing: Object) -> Object {
    thing
}

/// Counts what is stored: the second argument leads to where the game wants both numbers.
extern "win64" fn count_stored(_: Object, counting: Object) {
    let counts: Object = read(counting, 8);
    let stored = world().stored;
    for (place, count) in [(8, stored[0]), (0x18, stored[1])] {
        let to: Object = read(counts, place);
        write(to, 0, read::<u32>(to, 0) + count);
    }
}

extern "win64" fn add_change(_: Object, _: u32) -> bool {
    true
}

extern "win64" fn find_near(thing: Object, set: Object) {
    /// Adds something to a sorted set.
    const INSERT: usize = 0x1_4006_74e0;
    let near = world().near.get(&thing).cloned().unwrap_or_default();
    for other in near {
        // SAFETY: the test that runs holds the game, which called this. The signature is that of the original.
        let insert: unsafe extern "win64" fn(Object, &Object, &Object) -> bool = unsafe { std::mem::transmute(INSERT) };
        // SAFETY: the set is the one that the game wants to have filled.
        unsafe { insert(set, &other, &other) };
    }
}

/// The game, which has no saves, scripts and forms but those of this test.
pub fn alone() -> MutexGuard<'static, Game> {
    let mut game = game();
    *world() = World::default();
    // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
    unsafe {
        game.replace(0x1_4015_2950, add_change as *const c_void);
        game.replace(0x1_4015_2c90, find_form as *const c_void);
        game.replace(0x1_4032_8a80, is_switch as *const c_void);
        game.replace(0x1_4014_39b0, open_state as *const c_void);
        game.replace(0x1_4040_8390, size_of_model as *const c_void);
        game.replace(0x1_4020_38f0, update_power as *const c_void);
        game.replace(0x1_4020_4610, nothing as *const c_void);
        game.replace(0x1_4020_1610, find_near as *const c_void);
        game.replace(0x1_4006_b2a0, default_objects as *const c_void);
        game.replace(0x1_40da_75a0, is_machine as *const c_void);
        game.replace(0x1_4008_b090, worker as *const c_void);
        game.replace(0x1_4031_5110, is_bed as *const c_void);
        game.replace(0x1_4020_6e10, find_containers as *const c_void);
        game.replace(0x1_4040_11f0, has_container as *const c_void);
        game.replace(0x1_4022_4820, count_stored as *const c_void);
        game.replace(0x1_40d0_9a20, save_number as *const c_void);
        game.replace(0x1_40d0_9c70, save_number as *const c_void);
        game.replace(0x1_40d0_6e20, load_data as *const c_void);
        game.replace(0x1_40d0_6bc0, load_id as *const c_void);
        game.replace(0x1_40d0_6dc0, load_count as *const c_void);
    }
    static IS_READY: OnceLock<()> = OnceLock::new();
    IS_READY.get_or_init(|| {
        // The game holds on to references by places in a table, which it only prepares when it starts.
        call!(game, 0x1_40d4_d320, fn());
        // It looks there whether a save is being loaded.
        const SAVES: usize = 0x1_45a7_3360;
        write(SAVES, 0, room(0x1000));
        for keyword in [known::USES_POWER, known::TAKES_WIRES, known::ITEM, known::WORKSHOP, known::WORK_OBJECT] {
            write(keyword, 0, game.create_form(Keyword::TAG).unwrap().address);
        }
        let value = game.create_form(Tag(*b"AVIF")).unwrap().address;
        write(known::USES_POWER_VALUE, 0, value);
    });
    world().switch = game.create_form(Activator::TAG).unwrap().address;
    game
}

/// Runs `action` while the game calls a stand-in, which must have the signature of the function at this address.
pub fn with_stand_in(game: &mut Game, address: usize, stand_in: *const c_void, action: impl FnOnce(&Game)) {
    // SAFETY: the stand-ins of these tests have the signatures of the originals.
    unsafe { game.with_replaced(address, stand_in, action) }
}

/// Lets a test choose what is broken, instead of the game.
pub fn with_broken_things(game: &mut Game, action: impl FnOnce(&Game)) {
    with_stand_in(game, 0x1_401f_b730, needs_repair as *const c_void, action);
}

/// The actor value at a place of the game's table.
pub fn actor_value(game: &Game, place: usize) -> Object {
    read(call!(game, 0x1_4006_b1f0, fn() -> Object), place)
}

/// The form that the game knows by name.
pub fn known_form(place: usize) -> Object {
    read(place, 0)
}

/// Puts a copy of a table of virtual functions in the place of the one that an object has, with other functions.
///
/// It may be a copy already, so all copies are equally long.
pub fn change_functions(object: Object, place: usize, functions: &[(usize, *const c_void)]) {
    /// Actors have the most, and no table of the game is at the end of its memory.
    const MOST: usize = 400;
    let count = if place == 0 { MOST } else { 11 };
    let mut table: Vec<usize> = (0..count).map(|slot| read(read(object, place), slot * 8)).collect();
    for &(slot, function) in functions {
        table[slot] = function as usize;
    }
    write(object, place, table.leak().as_ptr().expose_provenance());
}

/// Makes references without anything, in the order of their addresses.
pub fn make_things(game: &Game, count: usize) -> Vec<Object> {
    let mut things: Vec<_> = (0..count).map(|_| game.create_form(PlacedObject::TAG).unwrap().address).collect();
    things.sort_unstable();
    things
}

/// Makes a reference to `base` with this number.
pub fn make_thing(game: &Game, id: FormId, base: Object) -> Object {
    let thing = make_things(game, 1)[0];
    prepare_thing(thing, id, base);
    thing
}

/// Makes a new reference one to `base` with this number.
pub fn prepare_thing(thing: Object, id: FormId, base: Object) {
    /// It is ready for use.
    const IS_INITIALIZED: u32 = 1 << 3;
    /// The game never moves it between those that are there for now and for good.
    const IS_PERSISTENT: u16 = 1 << 6;
    write(thing, 0x10, IS_INITIALIZED);
    write(thing, ID, id.0);
    write(thing, 0x18, read::<u16>(thing, 0x18) | IS_PERSISTENT);
    write(thing, BASE, base);
    let values = [
        (1, current_value as *const c_void),
        (3, base_value as _),
        (4, set_base as _),
        (5, change_base as _),
        (6, change_damage as _),
        (7, damage as _),
        (8, restore_value as _),
        (9, set_value as _),
    ];
    change_functions(thing, VALUES, &values);
    const IS_DEAD: usize = 0x600 / 8;
    change_functions(thing, 0, &[(IS_DEAD, is_dead as _)]);
    change_functions(thing, KEYWORDS, &[(1, has_keyword as _)]);
    change_functions(thing, ANIMATIONS, &[(1, notify as _)]);
    world().forms.insert(id.0, thing);
}

/// Makes the base of wires.
pub fn wire_base(game: &Game) -> Object {
    game.create_form(Spline::TAG).unwrap().address
}

/// The list of extra data of a reference.
pub fn extra(thing: Object) -> Object {
    read(thing, EXTRA)
}

pub fn id_of(thing: Object) -> FormId {
    FormId(read(thing, ID))
}

/// What the game writes into a save and reads from one: whole numbers of four bytes, whatever they mean.
#[derive(Default)]
pub struct Tape {
    pub numbers: Vec<u32>,
    pub place: usize,
}

pub fn tape() -> MutexGuard<'static, Tape> {
    static TAPE: Mutex<Tape> = Mutex::new(Tape { numbers: Vec::new(), place: 0 });
    TAPE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How much fits into the save of a test.
const SAVE_SIZE: u32 = 0x10000;
/// Where the game has the contents of a save that it writes, how much fits, and how much there is.
const CONTENTS: usize = 8;
const ROOM: usize = 0x10;
const LENGTH: usize = 0x14;

/// Something that the game can save to.
pub fn empty_save() -> Object {
    let save = room(0x40);
    write(save, CONTENTS, room(SAVE_SIZE as usize));
    write(save, ROOM, SAVE_SIZE);
    save
}

/// What the game has saved.
pub fn saved_numbers(save: Object) -> Vec<u32> {
    let contents: Object = read(save, CONTENTS);
    (0..read::<u32>(save, LENGTH) as usize).step_by(4).map(|place| read(contents, place)).collect()
}

extern "win64" fn save_number(save: Object, number: u32, _: u32) {
    let length: u32 = read(save, LENGTH);
    write(read(save, CONTENTS), length as usize, number);
    write(save, LENGTH, length + 4);
}

fn next_number() -> u32 {
    let mut tape = tape();
    tape.place += 1;
    tape.numbers[tape.place - 1]
}

extern "win64" fn load_data(_: Object, to: &mut u32, size: u32, _: u32) {
    assert_eq!(size, 4);
    *to = next_number();
}

extern "win64" fn load_id(_: Object, to: &mut u32) {
    *to = next_number();
}

extern "win64" fn load_count(_: Object) -> u32 {
    next_number()
}

extern "win64" fn newest_version(_: Object) -> u8 {
    u8::MAX
}

/// Something that the game can load the numbers on the [`tape`] from.
pub fn loaded_save() -> Object {
    static FUNCTIONS: [extern "win64" fn(Object) -> u8; 2] = [newest_version; 2];
    let save = room(0x40);
    write(save, 0, FUNCTIONS.as_ptr().expose_provenance());
    save
}
