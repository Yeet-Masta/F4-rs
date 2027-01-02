//! The game's side of the made-up world: people, things and forms in its memory, and functions that stand in for those
//! of its own that the functions for conditions ask.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    fmt, process,
    sync::{MutexGuard, Once},
};

use f4_oracle::game::{Game, game};

use super::{
    facts::{self, actor, below, bits, form, forms, kind, kind_of, real, reference, references, whether},
    keys as key,
};

/// Where a form has its type and its number. Whatever else the stand-ins have to recognize has its number there too.
const TYPE: usize = 0x1a;
const NUMBER: usize = 0x14;
/// Where a reference has what only some have. That has its own methods and a lock.
const EXTRA: usize = 0x100;
const EXTRA_LIST: usize = 0x8;
/// Parts of references and forms with a table of functions of their own.
const COUNTED: usize = 0x20;
const KEYWORDS: usize = 0x50;
const VALUES: usize = 0x58;
const MAGIC_TARGET: usize = 0x110;
const MOVEMENT: usize = 0x128;
const PERSON_VALUES: usize = 0x130;
const SPELL_KEYWORDS: usize = 0x80;
/// Where a person has their factions, and where that part begins.
const PERSON_DATA: usize = 0x68;
const FACTION_LIST: usize = 0xb8;
/// Where a faction has its reactions to others.
const REACTIONS: usize = 0x30;

/// The size of an object, which is enough for the player.
const SIZE: usize = 0x1000 / 8;

thread_local! {
    /// All objects by their kind and number. They are never freed.
    static OBJECTS: RefCell<HashMap<(Part, u32, u32), usize>> = RefCell::default();
    /// Which statistic was looked for.
    static WANTED_STATISTIC: Cell<u32> = const { Cell::new(0) };
}

/// What an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    /// A form or a reference.
    Form,
    /// What somebody does now.
    Process,
    Extra,
    Caster,
    CombatGroup,
    Relationship,
    WeaponMods,
    Attack,
    Shot,
    Model,
    Biped,
    Shield,
    Region,
    Marker,
    Warnings,
    CustomPackage,
    Crimes,
    Noticed,
    List,
    Vector,
    Effect,
    EffectSetting,
    Input,
    Global,
    Template,
    Tables,
}

/// The object for these, which has room for anything.
fn object(part: Part, about: u32, other: u32) -> usize {
    OBJECTS.with_borrow_mut(|objects| {
        *objects.entry((part, about, other)).or_insert_with(|| {
            let address = Box::leak(Box::new([0_u64; SIZE])).as_mut_ptr().expose_provenance();
            // SAFETY: the place is in the new object.
            unsafe { write(address, NUMBER, about) };
            address
        })
    })
}

/// The address of a form or a reference. There is none for 0.
pub fn address(number: u32) -> usize {
    if number == 0 { 0 } else { object(Part::Form, number, 0) }
}

/// The number of an object, or 0 for none.
fn number_of(address: usize) -> u32 {
    // SAFETY: the callers have objects from here.
    if address == 0 { 0 } else { unsafe { read(address, NUMBER) } }
}

/// # Safety
///
/// There must be a `T` at this place.
unsafe fn read<T: Copy>(address: usize, place: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + place) as *const T).read_unaligned() }
}

/// # Safety
///
/// There must be room for a `T` at this place, which nothing else uses now.
unsafe fn write<T>(address: usize, place: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + place) as *mut T).write_unaligned(value) };
}

/// Ends the process. A panic could not pass through the code of the game.
fn stop(reason: fmt::Arguments) -> ! {
    eprintln!("{reason}");
    process::abort();
}

// Stand-ins that have the same shape. `KEY` says what is asked. All of them get objects from here.

unsafe extern "win64" fn whether_one<const KEY: usize>(about: usize) -> bool {
    whether(KEY, number_of(about), 0)
}

unsafe extern "win64" fn whether_two<const KEY: usize>(about: usize, other: usize) -> bool {
    whether(KEY, number_of(about), number_of(other))
}

/// For a method of a part that begins at `PART`.
unsafe extern "win64" fn whether_part<const KEY: usize, const PART: usize>(part: usize, other: usize) -> bool {
    whether(KEY, number_of(part - PART), number_of(other))
}

/// For a method of a part, about nothing else.
unsafe extern "win64" fn whether_part_alone<const KEY: usize, const PART: usize>(part: usize) -> bool {
    whether(KEY, number_of(part - PART), 0)
}

unsafe extern "win64" fn whether_number<const KEY: usize>(about: usize, number: u32) -> bool {
    whether(KEY, number_of(about), number)
}

/// For functions of a single part of the game.
unsafe extern "win64" fn whether_any<const KEY: usize>() -> bool {
    whether(KEY, 0, 0)
}

unsafe extern "win64" fn real_one<const KEY: usize>(about: usize) -> f32 {
    real(KEY, number_of(about), 0)
}

unsafe extern "win64" fn real_any<const KEY: usize>() -> f32 {
    real(KEY, 0, 0)
}

unsafe extern "win64" fn real_part<const KEY: usize, const PART: usize>(part: usize, other: usize) -> f32 {
    real(KEY, number_of(part - PART), number_of(other))
}

unsafe extern "win64" fn real_part_alone<const KEY: usize, const PART: usize>(part: usize) -> f32 {
    real(KEY, number_of(part - PART), 0)
}

unsafe extern "win64" fn real_toward<const KEY: usize>(about: usize, other: usize, direction: f32) -> f32 {
    real(KEY, number_of(about), number_of(other) ^ direction.to_bits())
}

unsafe extern "win64" fn below_one<const KEY: usize, const COUNT: u32>(about: usize) -> u32 {
    below(KEY, number_of(about), 0, COUNT)
}

unsafe extern "win64" fn below_two<const KEY: usize, const COUNT: u32>(about: usize, other: usize) -> u32 {
    below(KEY, number_of(about), number_of(other), COUNT)
}

/// A number between -50 and 49.
unsafe extern "win64" fn signed_one<const KEY: usize>(about: usize) -> i32 {
    signed(KEY, number_of(about), 0)
}

unsafe extern "win64" fn signed_two<const KEY: usize>(about: usize, other: usize) -> i32 {
    signed(KEY, number_of(about), number_of(other))
}

pub fn signed(key: usize, about: u32, other: u32) -> i32 {
    below(key, about, other, 100) as i32 - 50
}

/// A bounty. That of no faction is 0.
unsafe extern "win64" fn bounty<const KEY: usize>(player: usize, faction: usize) -> i32 {
    if faction == 0 { 0 } else { signed(KEY, number_of(player), number_of(faction)) }
}

/// Something about two of which the second can be missing. Then it is false.
unsafe extern "win64" fn whether_both<const KEY: usize>(about: usize, other: usize) -> bool {
    other != 0 && whether(KEY, number_of(about), number_of(other))
}

/// Whether somebody is in a faction. Who has no faction that hears of crimes against them is in no faction, and so in
/// one that is missing.
unsafe extern "win64" fn is_in_faction(about: usize, faction: usize) -> bool {
    match (number_of(about), number_of(faction)) {
        (about, 0) => form(key::CRIME_FACTION, about, 0, kind::FACTION) == 0,
        (about, faction) => whether(key::IS_IN_FACTION, about, faction),
    }
}

/// The rank in a perk, which is 0 for no perk.
unsafe extern "win64" fn perk_rank(about: usize, perk: usize) -> u32 {
    if perk == 0 { 0 } else { below(key::PERK_RANK, number_of(about), number_of(perk), 3) }
}

/// The kind of equipment that something is, which is 0 for nothing.
unsafe extern "win64" fn equipment_kind(item: usize) -> i16 {
    if item == 0 { 0 } else { signed(key::EQUIPMENT_KIND, number_of(item), 0) as i16 }
}

/// The package that somebody does. Who does nothing has none.
unsafe extern "win64" fn running_package(about: usize) -> usize {
    let about = number_of(about);
    if has_process(about) { address(form(key::RUNNING_PACKAGE, about, 0, kind::PACKAGE)) } else { 0 }
}

unsafe extern "win64" fn form_one<const KEY: usize, const KIND: u8>(about: usize) -> usize {
    if about == 0 { 0 } else { address(form(KEY, number_of(about), 0, KIND)) }
}

/// Gives the handle of somebody or something, which is their number here. Nobody has none.
unsafe extern "win64" fn handle_one<const KEY: usize>(about: usize, found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = if about == 0 { 0 } else { reference(KEY, number_of(about), 0) } };
    found
}

unsafe extern "win64" fn vector_one<const KEY: usize>(about: usize) -> usize {
    let about = number_of(about);
    let vector = object(Part::Vector, about, KEY as u32);
    // SAFETY: the object has room for it.
    unsafe { write(vector, 0, vector_of(KEY, about)) };
    vector
}

/// Three numbers.
pub fn vector_of(key: usize, about: u32) -> [f32; 3] {
    [0x100, 0x200, 0x300].map(|axis| real(key, about, axis))
}

unsafe extern "win64" fn nothing() -> usize {
    0
}

unsafe extern "win64" fn unexpected() {
    stop(format_args!("the game called a method that has no stand-in"));
}

// Stand-ins with a shape of their own.

unsafe extern "win64" fn find_by_handle(handle: *const u32, found: *mut usize) {
    // SAFETY: the game passes a handle, which is a number here, and room for a pointer.
    unsafe { *found = address(*handle) };
}

unsafe extern "win64" fn own_handle(about: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *handle = number_of(about) };
    handle
}

/// The magic that somebody is the target of belongs to an actor, and to nothing else.
unsafe extern "win64" fn magic_target(about: usize) -> usize {
    if facts::is_actor(number_of(about)) { about + MAGIC_TARGET } else { 0 }
}

unsafe extern "win64" fn caster(about: usize, source: u32) -> usize {
    const SPELL: usize = 0x28;
    let about = number_of(about);
    let caster = object(Part::Caster, about, source);
    // SAFETY: the object has room for it.
    unsafe { write(caster, SPELL, address(form(key::CASTER, about, source, kind::SPELL))) };
    caster
}

unsafe extern "win64" fn is_magic(about: usize) -> bool {
    matches!(kind_of(number_of(about)), kind::SPELL | kind::ENCHANTMENT)
}

unsafe extern "win64" fn model(about: usize) -> usize {
    const MIDDLE: usize = 0xb8;
    let about = number_of(about);
    let model = object(Part::Model, about, 0);
    // SAFETY: the object has room for it.
    unsafe { write(model, MIDDLE, real(key::MODEL, about, 1)) };
    if whether(key::MODEL, about, 0) { model } else { 0 }
}

unsafe extern "win64" fn seen_point(about: usize, point: *mut [f32; 3], place: u32) -> *mut [f32; 3] {
    // SAFETY: the game passes room for a point.
    unsafe { *point = [0.0, 0.0, real(key::SEEN_POINT, number_of(about), place)] };
    point
}

unsafe extern "win64" fn biped(about: usize) -> usize {
    /// Who holds on to it, and where the pointer to it is.
    const HOLDERS: usize = 0;
    const POINTER: usize = 0x20;
    let biped = object(Part::Biped, number_of(about), 0);
    // SAFETY: the object has room for both.
    unsafe {
        write(biped, HOLDERS, 100_u32);
        write(biped, POINTER, biped);
    }
    biped + POINTER
}

unsafe extern "win64" fn shield(biped: usize) -> usize {
    const ITEM: usize = 0x30;
    let about = number_of(biped);
    let shield = object(Part::Shield, about, 0);
    // SAFETY: the object has room for it.
    unsafe { write(shield, ITEM, usize::from(whether(key::SHIELD, about, 1))) };
    if whether(key::SHIELD, about, 0) { shield } else { 0 }
}

unsafe extern "win64" fn combat_group(about: usize) -> usize {
    // SAFETY: an actor has it there.
    unsafe { read(about, key::COMBAT_GROUP) }
}

unsafe extern "win64" fn angular_speed(state: usize, speed: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the game passes room for it.
    unsafe { *speed = [1.0, 1.0, turning(number_of(state - MOVEMENT))] };
    speed
}

/// How fast somebody turns. Some are so slow that it is close to what still counts.
pub fn turning(about: u32) -> f32 {
    let speed = real(key::TURNING, about, 0);
    if whether(key::TURNING, about, 1) { speed / 4000.0 } else { speed }
}

unsafe extern "win64" fn rest(state: usize) -> u32 {
    below(key::REST, number_of(state - MOVEMENT), 0, 9)
}

unsafe extern "win64" fn is_in_state(state: usize, wanted: u32) -> bool {
    const SWIMS: u32 = 0x400;
    wanted == SWIMS && whether(key::IS_SWIMMING, number_of(state - MOVEMENT), 0)
}

/// The mods of a weapon that somebody has, or of one in the world.
fn weapon_mods(key: usize, about: u32) -> usize {
    const HOLDERS: usize = 0x8;
    if !whether(key, about, 1) {
        return 0;
    }
    let mods = object(Part::WeaponMods, about, key as u32);
    // SAFETY: the object has room for all of them.
    unsafe {
        write(mods, 0, tables().mods);
        write(mods, HOLDERS, 1000_u32);
        write(mods, key::INSTANCE_FLAGS, bits(key, about, 2));
        write(mods, key::INSTANCE_SKILL, address(form(key, about, 3, kind::ACTOR_VALUE)));
    }
    mods
}

unsafe extern "win64" fn mods_in_world(extra: usize) -> usize {
    weapon_mods(key::INSTANCE, number_of(extra))
}

unsafe extern "win64" fn current_weapon(about: usize, found: *mut [usize; 2], place: u32) -> *mut [usize; 2] {
    let about = number_of(about);
    let weapon = form(key::CURRENT_WEAPON, about, place, kind::WEAPON);
    // SAFETY: the game passes room for a weapon and its mods.
    unsafe { *found = [address(weapon), if weapon == 0 { 0 } else { weapon_mods(key::CURRENT_WEAPON, about) }] };
    found
}

/// The number of the place of the weapon that somebody uses. It can be that of none.
pub fn weapon_place(about: u32) -> u32 {
    below(key::WEAPON_PLACE, about, 0, 4).wrapping_sub(1)
}

unsafe extern "win64" fn place_of_weapon(about: usize, place: *mut u32, _: usize) -> *mut u32 {
    // SAFETY: the game passes room for a number.
    unsafe { *place = weapon_place(number_of(about)) };
    place
}

unsafe extern "win64" fn attack_stage(about: usize, place: u32) -> u32 {
    attack_stage_of(number_of(about), place)
}

/// The stage of an attack with the weapon in a place. There is none with the number 7.
pub fn attack_stage_of(about: u32, place: u32) -> u32 {
    match below(key::ATTACK_STAGE, about, place, 18) {
        7 => 6,
        stage => stage,
    }
}

unsafe extern "win64" fn main_item(process: usize, found: *mut [usize; 2], slot: usize) -> *mut [usize; 2] {
    assert_same_slot(slot);
    // SAFETY: the game passes room for a thing and its mods.
    unsafe { *found = [address(equipped_item(number_of(process))), 0] };
    found
}

/// What somebody has in the main place.
pub fn equipped_item(about: u32) -> u32 {
    let kind = if whether(key::MAIN_ITEM, about, 1) { kind::WEAPON } else { kind::SPELL };
    form(key::MAIN_ITEM, about, 0, kind)
}

const MAIN_SLOT: usize = 0x77;

unsafe extern "win64" fn main_slot(_: usize) -> usize {
    MAIN_SLOT
}

fn assert_same_slot(slot: usize) {
    if slot != MAIN_SLOT {
        stop(format_args!("the game asks for what is in another place"));
    }
}

/// Gives where somebody has the pointer to their attack.
unsafe extern "win64" fn attack(about: usize) -> usize {
    const KIND: usize = 0x38;
    const POINTER: usize = 0x40;
    let about = number_of(about);
    let attack = object(Part::Attack, about, 0);
    // SAFETY: the object has room for both.
    unsafe {
        write(attack, KIND, address(form(key::ATTACK, about, 1, kind::KEYWORD)));
        write(attack, POINTER, if whether(key::ATTACK, about, 0) { attack } else { 0 });
    }
    attack + POINTER
}

/// Two people without a relationship have none of these, and the same pair always has the same.
fn relationship(key: usize, one: u32, other: u32) -> usize {
    const FIRST: usize = 0x20;
    const LEVEL: usize = 0x38;
    if below(key, one, other, 4) == 0 {
        return 0;
    }
    let first = [one, other, 0][below(key, one, other, 3) as usize];
    let number = bits(key, one, other) >> 1;
    let relationship = object(Part::Relationship, number, 0);
    // SAFETY: the object has room for both.
    unsafe {
        write(relationship, FIRST, address(first));
        write(relationship, LEVEL, relationship_level(number) | 1 << 31);
    }
    relationship
}

unsafe extern "win64" fn relationship_between(one: usize, other: usize) -> usize {
    relationship(key::RELATIONSHIP, number_of(one), number_of(other))
}

unsafe extern "win64" fn relationship_of<const KEY: usize>(person: usize) -> usize {
    relationship(KEY, number_of(person), 0)
}

/// How well two people like each other, by the number of their relationship.
pub fn relationship_level(relationship: u32) -> u32 {
    below(key::RELATIONSHIP, relationship, 0, 9)
}

/// What our side has to know of a relationship: its number and the first of the two.
pub fn relationship_data(key: usize, one: u32, other: u32) -> Option<(u32, u32)> {
    let number = bits(key, one, other) >> 1;
    (below(key, one, other, 4) != 0).then(|| (number, [one, other, 0][below(key, one, other, 3) as usize]))
}

unsafe extern "win64" fn rank_of_base(data: usize, faction: usize, is_player: bool) -> i8 {
    rank(key::RANK_OF_BASE, number_of(data - PERSON_DATA), number_of(faction), is_player)
}

unsafe extern "win64" fn rank_now(about: usize, faction: usize, is_player: bool) -> i32 {
    rank(key::RANK, number_of(about), number_of(faction), is_player).into()
}

/// A rank between -2 and 3.
pub fn rank(key: usize, about: u32, faction: u32, is_player: bool) -> i8 {
    below(key, about ^ u32::from(is_player) << 30, faction, 6) as i8 - 2
}

unsafe extern "win64" fn reaction_of_faction(reactions: usize, other: usize) -> u32 {
    below(key::REACTION_OF_FACTION, number_of(reactions - REACTIONS), number_of(other), 4)
}

unsafe extern "win64" fn wants_to_help(_: usize, about: usize, other: usize) -> bool {
    whether(key::WANTS_TO_HELP, number_of(about), number_of(other))
}

unsafe extern "win64" fn suffered_crime(_: usize, victim: usize, criminal: usize, by: usize, kind: i32) -> bool {
    if by != victim {
        stop(format_args!("a crime against somebody else"));
    }
    whether(key::SUFFERED_CRIME, number_of(victim), number_of(criminal) << 8 ^ kind as u32)
}

/// Who is near the player and hostile.
pub fn hostiles() -> Vec<u32> {
    let count = below(key::HOSTILES, 0, 0, 4);
    (1..=count).map(|index| 1 + below(key::HOSTILES, index, 0, 3)).collect()
}

unsafe extern "win64" fn find_hostiles(_: usize, found: usize) -> bool {
    const DATA: usize = 0x8;
    const COUNT: usize = 0x18;
    let hostiles = hostiles();
    let list = object(Part::List, 1, 0);
    // SAFETY: the game passes an empty list, and the object has room for all of them.
    unsafe {
        hostiles.iter().enumerate().for_each(|(index, &number)| write(list, index * 4, number));
        write(found, DATA, if hostiles.is_empty() { 0 } else { list });
        write(found, COUNT, hostiles.len() as u32);
    }
    !hostiles.is_empty()
}

unsafe extern "win64" fn look(about: usize, found: *mut [i16; 2], target: usize, _: u32) -> *mut [i16; 2] {
    // SAFETY: the game passes room for two levels.
    unsafe { *found = levels(key::LOOK, number_of(about), number_of(target)) };
    found
}

/// How much somebody sees and hears.
pub fn levels(key: usize, about: u32, target: u32) -> [i16; 2] {
    [1, 2].map(|sense| below(key, about, target ^ sense << 8, 7) as i16 - 4)
}

unsafe extern "win64" fn noticed(about: usize, target: usize) -> usize {
    const LEVELS: usize = 0x4c;
    let (about, target) = (number_of(about), number_of(target));
    let noticed = object(Part::Noticed, about, target);
    // SAFETY: the object has room for it.
    unsafe { write(noticed, LEVELS, levels(key::NOTICED, about, target)) };
    if whether(key::NOTICED, about, target) { noticed } else { 0 }
}

unsafe extern "win64" fn uses_of_spell(target: usize, spell: usize) -> f32 {
    real(key::USES_OF_SPELL, number_of(target - MAGIC_TARGET), number_of(spell))
}

unsafe extern "win64" fn costliest_effect(spell: usize, _: u32, _: bool) -> usize {
    const SETTING: usize = 0x10;
    const SKILL: usize = 0x80;
    let spell = number_of(spell);
    let [effect, setting] = [Part::Effect, Part::EffectSetting].map(|part| object(part, spell, 0));
    // SAFETY: the objects have room for these.
    unsafe {
        write(effect, SETTING, setting);
        write(setting, SKILL, address(form(key::SKILL_EFFECT, spell, 0, kind::ACTOR_VALUE)));
    }
    effect
}

unsafe extern "win64" fn slot_of(base: usize, mods: usize) -> usize {
    address(form(key::SLOT, number_of(base), number_of(mods), kind::SLOT))
}

unsafe extern "win64" fn place_in_list(list: usize, form: usize) -> i32 {
    if whether(key::PLACE_IN_LIST, number_of(list), number_of(form)) { 2 } else { -1 }
}

/// How many weapons and other things somebody has equipped, and which.
pub fn equipment(about: u32) -> Vec<u32> {
    let count = below(key::EQUIPMENT, about, 0, 4);
    let kind = |index| [kind::WEAPON, kind::SPELL, kind::WEAPON][below(key::EQUIPMENT, about, index, 3) as usize];
    (1..=count).map(|index| facts::numbered(kind(index), below(key::EQUIPMENT, about, index + 8, 3))).collect()
}

/// Whether somebody has a light, which is among their equipment too.
pub fn holds_light(about: u32) -> bool {
    below(key::EQUIPMENT, about, 99, 3) == 0
}

unsafe extern "win64" fn equipment_list(process: usize) -> usize {
    const COUNT: usize = 0x10;
    const ITEM_SIZE: usize = 0x28;
    let about = number_of(process);
    let [list, items] = [0, 1].map(|index| object(Part::List, about, 10 + index));
    let light = holds_light(about).then(|| address(facts::numbered(LIGHT, 0)));
    let all: Vec<_> = equipment(about).into_iter().map(address).chain(light).collect();
    // SAFETY: the objects have room for these.
    unsafe {
        all.iter().enumerate().for_each(|(index, &item)| write(items, index * ITEM_SIZE, item));
        write(list, 0, items);
        write(list, COUNT, all.len() as u32);
    }
    list
}

/// The type of a light that one can carry, which nothing else here has.
const LIGHT: u8 = 0x22;

unsafe extern "win64" fn warnings(process: usize) -> usize {
    const COUNT: usize = 0x10;
    let about = number_of(process);
    let warnings = object(Part::Warnings, about, 0);
    // SAFETY: the object has room for it.
    unsafe { write(warnings, COUNT, signed(key::GUARD_WARNINGS, about, 1)) };
    if whether(key::GUARD_WARNINGS, about, 0) { warnings } else { 0 }
}

unsafe extern "win64" fn custom_package(package: usize) -> usize {
    const TEMPLATE: usize = 0x30;
    let about = number_of(package);
    let custom = object(Part::CustomPackage, about, 0);
    // SAFETY: the object has room for it.
    unsafe { write(custom, TEMPLATE, address(form(key::CUSTOM_PACKAGE, about, 1, kind::PACKAGE))) };
    if whether(key::CUSTOM_PACKAGE, about, 0) { custom } else { 0 }
}

unsafe extern "win64" fn crimes_of_player(extra: usize) -> usize {
    let about = number_of(extra);
    let crimes = object(Part::Crimes, about, 0);
    // SAFETY: the object has room for both.
    unsafe {
        write(crimes, 0, usize::from(whether(key::CRIMES_OF_PLAYER, about, 1)));
        write(crimes, 8, usize::from(whether(key::CRIMES_OF_PLAYER, about, 2)));
    }
    if whether(key::CRIMES_OF_PLAYER, about, 0) { crimes } else { 0 }
}

unsafe extern "win64" fn lock_level(lock: usize, about: usize) -> i32 {
    if lock != about {
        stop(format_args!("the lock of something else"));
    }
    signed(key::LOCK_LEVEL, number_of(about), 0)
}

unsafe extern "win64" fn lock(about: usize) -> usize {
    if whether(key::LOCK, number_of(about), 0) { about } else { 0 }
}

unsafe extern "win64" fn deaths(_: usize, person: usize) -> u32 {
    below(key::DEATHS, number_of(person), 0, 40)
}

unsafe extern "win64" fn deaths_at(location: usize, role: usize) -> u32 {
    below(key::DEATHS_AT, number_of(location), number_of(role), 40)
}

unsafe extern "win64" fn location_in_alias(quest: usize, alias: u32) -> usize {
    address(form(key::LOCATION_IN_ALIAS, number_of(quest), alias, kind::LOCATION))
}

unsafe extern "win64" fn voice_of_activator(activator: usize) -> usize {
    address(reference(key::ACTIVATOR_VOICE, number_of(activator), 0))
}

unsafe extern "win64" fn owner(extra: usize) -> usize {
    address(actor(key::OWNER, number_of(extra), 0))
}

unsafe extern "win64" fn is_paired(_: usize, handle: *const u32) -> bool {
    // SAFETY: the game passes a handle.
    whether(key::IS_IN_PAIRED_ANIMATION, unsafe { *handle }, 0)
}

unsafe extern "win64" fn mount(about: usize, found: *mut usize) -> bool {
    let mount = actor(key::MOUNT, number_of(about), 0);
    // SAFETY: the game passes room for a pointer.
    unsafe { *found = address(mount) };
    mount != 0
}

unsafe extern "win64" fn marker<const KEY: usize>(furniture: usize, marker: u32) -> usize {
    const ENTRIES: usize = 0x1c;
    let about = number_of(furniture);
    let place = object(Part::Marker, about, marker);
    // SAFETY: the object has room for it.
    unsafe { write(place, ENTRIES, entries(about, marker)) };
    if whether(KEY, about, marker) { place } else { 0 }
}

pub fn entries(furniture: u32, marker: u32) -> u32 {
    bits(key::MARKER, furniture, marker ^ 0x100) & 0x1f
}

/// The workshops of all settlements. Some are gone.
pub fn workshops() -> Vec<u32> {
    (1..=below(key::WORKSHOPS, 0, 0, 5)).map(|index| reference(key::WORKSHOPS, index, 0)).collect()
}

unsafe extern "win64" fn all_workshops() -> usize {
    const COUNT: usize = 0x10;
    let [list, handles] = [0, 1].map(|index| object(Part::List, 2, 20 + index));
    let workshops = workshops();
    // SAFETY: the objects have room for these.
    unsafe {
        workshops.iter().enumerate().for_each(|(index, &number)| write(handles, index * 4, number));
        write(list, 0, handles);
        write(list, COUNT, workshops.len() as u32);
    }
    list
}

/// The regions that a cell is in.
pub fn regions(cell: u32) -> Vec<u32> {
    (0..below(key::REGIONS, cell, 9, 3)).map(|index| form(key::REGIONS, cell, index, kind::REGION)).collect()
}

unsafe extern "win64" fn region_list(cell: usize, _: bool) -> usize {
    const FIRST: usize = 0x8;
    let about = number_of(cell);
    let regions = regions(about);
    let nodes: Vec<_> = (0..=regions.len() as u32).map(|index| object(Part::Region, about, index)).collect();
    // SAFETY: the objects have room for these. Each has a region and the next one.
    unsafe {
        for (index, &node) in nodes.iter().enumerate() {
            write(node, FIRST, regions.get(index).map_or(0, |&region| address(region)));
            write(node, FIRST + 8, nodes.get(index + 1).map_or(0, |next| next + FIRST));
        }
    }
    if whether(key::REGIONS, about, 10) { nodes[0] } else { 0 }
}

unsafe extern "win64" fn hears_frequency(frequency: f32) -> bool {
    whether(key::HEARS_FREQUENCY, frequency.to_bits(), 0)
}

unsafe extern "win64" fn is_camera_in(_: usize, state: u32) -> bool {
    whether(key::IS_CAMERA_IN, state, 0)
}

unsafe extern "win64" fn camera_state(_: usize, state: u32) -> usize {
    0x1000 + state as usize
}

/// What the camera goes back to, as numbers of its states.
pub fn states_after_vats() -> Vec<u32> {
    (1..=below(key::CAMERA_STATE, 0, 0, 3)).map(|index| below(key::CAMERA_STATE, index, 0, 3)).collect()
}

unsafe extern "win64" fn shot(_: usize, found: *mut usize) -> bool {
    const TARGET: usize = 0x8;
    const LIMB: usize = 0xc;
    let shot = object(Part::Shot, 0, 0);
    let has_shot = whether(key::SHOT, 0, 0);
    // SAFETY: the object has room for both, and the game passes room for a pointer.
    unsafe {
        write(shot, TARGET, reference(key::SHOT, 1, 0));
        write(shot, LIMB, signed(key::SHOT, 2, 0).clamp(-1, 5));
        *found = if has_shot { shot } else { 0 };
    }
    has_shot
}

unsafe extern "win64" fn seen_place(observer: usize, target: usize, _: u32) -> u32 {
    below(key::SEEN_PLACE, number_of(observer), number_of(target), 4)
}

/// The change of movement that somebody wants to have an animation for.
pub fn movement_change(about: u32) -> [u32; 4] {
    [0, 1, 2, 3].map(|part| below(key::MOVEMENT_CHANGE, about, part, 2))
}

unsafe extern "win64" fn wanted_change(process: usize, found: *mut [u32; 4]) -> bool {
    // SAFETY: the game passes room for four numbers.
    unsafe { *found = movement_change(number_of(process)) };
    true
}

unsafe extern "win64" fn visit_statistics(finder: usize) {
    const NAME: usize = 0x8;
    const CHECKSUM: usize = 0x10;
    // SAFETY: the game passes what it looks for, with an empty name. The function makes a text of the game.
    unsafe {
        let checksum: u32 = read(finder, CHECKSUM);
        WANTED_STATISTIC.set(checksum);
        if whether(key::VISIT_STATISTICS, checksum, 0) {
            let make_text: unsafe extern "win64" fn(usize, *const u8) -> usize =
                std::mem::transmute(NEW_TEXT as *const c_void);
            make_text(finder + NAME, c"some statistic".as_ptr().cast());
        }
    }
}

/// The game's function that makes a text.
const NEW_TEXT: usize = 0x1_41b4_1d40;

unsafe extern "win64" fn statistic(_: usize, count: *mut i32) -> bool {
    let wanted = WANTED_STATISTIC.get();
    // SAFETY: the game passes room for a number.
    unsafe { *count = signed(key::STATISTIC, wanted, 1) };
    whether(key::STATISTIC, wanted, 0)
}

unsafe extern "win64" fn are_controls_enabled(_: usize, controls: u32) -> bool {
    whether(key::ARE_CONTROLS_ENABLED, controls, 0)
}

unsafe extern "win64" fn actor_values() -> usize {
    const OWNED_BY_PLAYER: usize = 0x3a0;
    let values = object(Part::Global, 3, 0);
    // SAFETY: the object has room for it.
    unsafe { write(values, OWNED_BY_PLAYER, address(OWNED)) };
    values
}

/// The actor value that says whether a workshop is the player's.
pub const OWNED: u32 = facts::numbered(kind::ACTOR_VALUE, 0);

/// The inputs of the package that the conditions belong to.
#[derive(Clone, Copy, Debug)]
pub enum StageInput {
    Bool(bool),
    Int(i32),
    Float(f32),
    Place,
}

thread_local! {
    static INPUTS: RefCell<Vec<(u8, StageInput)>> = RefCell::default();
}

/// Where the part of an input begins that has its value.
const INPUT: usize = 0x8;

unsafe extern "win64" fn find_input(_: usize, number: u8) -> usize {
    INPUTS.with_borrow(|inputs| {
        inputs
            .iter()
            .find(|(own, _)| *own == number)
            .map_or(0, |(own, _)| object(Part::Input, u32::from(*own) + 1, 0) + INPUT)
    })
}

/// The names of the types of inputs, which the game compares.
const TYPE_NAMES: [usize; 3] = [0x1_45a0_2fb8, 0x1_45a0_2fc0, 0x1_45a0_2fb0];

unsafe extern "win64" fn type_of_input(input: usize) -> usize {
    let number = number_of(input - INPUT) - 1;
    INPUTS.with_borrow(|inputs| match inputs.iter().find(|(own, _)| u32::from(*own) == number) {
        Some((_, StageInput::Bool(_))) => TYPE_NAMES[0],
        Some((_, StageInput::Int(_))) => TYPE_NAMES[1],
        Some((_, StageInput::Float(_))) => TYPE_NAMES[2],
        _ => object(Part::Global, 4, 0),
    })
}

unsafe extern "win64" fn has_value(input: usize, context: *const [usize; 2]) -> bool {
    // SAFETY: the game passes who uses the package, and its quest.
    let [user, quest] = unsafe { *context }.map(number_of);
    whether(key::HAS_VALUE, number_of(input - INPUT), user << 16 ^ quest)
}

unsafe extern "win64" fn is_at(input: usize, context: *const [usize; 3], about: usize) -> bool {
    // SAFETY: the game passes who uses the package, all of its inputs, and its quest.
    let [user, _, quest] = unsafe { *context }.map(number_of);
    whether(key::IS_AT, number_of(input), is_at_key(number_of(about), user, quest))
}

pub fn is_at_key(about: u32, user: u32, quest: u32) -> u32 {
    about << 24 ^ user << 16 ^ quest
}

/// The functions of the game that others stand in for.
fn stand_ins() -> Vec<(usize, *const c_void)> {
    /// Each with its own shape, which says what the key stands for.
    macro_rules! each {
        ($($shape:ident<$($key:ident)|*>)*) => {
            [$($((key::$key, $shape::<{ key::$key }> as *const c_void),)*)*]
        };
    }
    let alike = each! {
        whether_one<CAN_FLY | CAN_FLY_HERE | CONTINUES_FOR_PLAYER | IS_GHOST | IS_RUNNING | IS_BLOCKING | IS_MOVING
            | IS_FLEEING | IGNORES_COMBAT | IS_BRIBED | IS_INTIMIDATED | IS_UNDEAD | IS_DUAL_CASTING | AWAITS_COMMAND
            | CAN_BE_BRIBED | CAN_BE_INTIMIDATED | IS_ARRESTING | IS_POWER_ATTACKING | IS_MELEE_ATTACKING
            | IS_IN_POWER_ARMOR | WAS_USED_BY_PLAYER | IS_CASTING | IS_ATTACKING | IS_ESSENTIAL | SKIPS_BEHAVIOR
            | IS_BLEEDING_TO_DEATH | HAS_FINISHED_IDLE | IS_GREETING | IS_ARRESTED | TURNS_QUICKLY | IS_POWERED
            | HAS_OWNER | IS_ENEMY_OF_FACTION | HAS_FAMILY | IS_FAMILY | IS_MADE_BY_GAME>
        whether_two<ATTACKS_ON_SIGHT | IS_HOSTILE_TO | ATTACKS_TO_KILL | CARRIES_PLAYER | SHARE_POWER
            | HAS_SPELL | HAS_EFFECT_WITH | WEARS | IS_LIMB_VISIBLE>
        whether_number<HAS_LOST_LIMB | IS_ACTION_RECENT>
        whether_any<IS_RADIO_ON>
        real_one<DIRECTION | LIGHT | HEALTH_LEFT | DIED_AT | STAGGER_DIRECTION | STAGGER_STRENGTH | CONDITION
            | LIGHT_FOR_CONSOLE>
        real_any<CURRENT_FREQUENCY | HOURS_PASSED>
        real_toward<FREE_AREA | VISIBLE_PART>
        signed_one<LAST_HIT_LIMB | NOTICED_ACTION | LAST_ACTION>
        signed_two<UNNOTICED_THEFT | NOTICED_THEFT>
        handle_one<CHOSEN_FURNITURE | OCCUPIED_FURNITURE | SPEAKER | LISTENER>
        vector_one<PATH_OFFSET | PATH_TURN | VELOCITY | WANTED_VELOCITY>
        relationship_of<BEST_RELATIONSHIP | WORST_RELATIONSHIP>
        marker<MARKER>
    };
    alike.into_iter().chain(finders()).chain(others()).collect()
}

/// Stand-ins for functions that find somebody or something, or a number.
fn finders() -> Vec<(usize, *const c_void)> {
    vec![
        // All of these find what a handle means.
        (0x1_4000_ac90, find_by_handle as _),
        (0x1_4000_ab60, find_by_handle as _),
        (0x1_4002_3870, find_by_handle as _),
        (key::HANDLE, own_handle as _),
        (key::ACTOR_HANDLE, own_handle as _),
        (key::HAS_INTERACTION, whether_part_alone::<{ key::HAS_INTERACTION }, EXTRA_LIST> as _),
        (key::HAS_EFFECT, whether_part::<{ key::HAS_EFFECT }, MAGIC_TARGET> as _),
        (key::IS_TARGET_OF, whether_part::<{ key::IS_TARGET_OF }, MAGIC_TARGET> as _),
        (key::HAS_DISEASE, whether_part_alone::<{ key::HAS_DISEASE }, MAGIC_TARGET> as _),
        (key::PART_LEFT, real_part::<{ key::PART_LEFT }, 0> as _),
        (key::STRENGTH, real_part::<{ key::STRENGTH }, 0> as _),
        (key::DISTANCE, real_part::<{ key::DISTANCE }, 0> as _),
        (key::LEVEL, below_one::<{ key::LEVEL }, 60> as _),
        (key::LEVEL_OF_OBJECT, below_one::<{ key::LEVEL_OF_OBJECT }, 60> as _),
        (key::CALCULATED_ZONE_LEVEL, below_one::<{ key::CALCULATED_ZONE_LEVEL }, 60> as _),
        (key::COMBAT_STATE, below_one::<{ key::COMBAT_STATE }, 3> as _),
        (key::SEX, below_one::<{ key::SEX }, 2> as _),
        (key::GOLD, below_one::<{ key::GOLD }, 40> as _),
        (key::CHOSEN_MARKER, below_one::<{ key::CHOSEN_MARKER }, 3> as _),
        (key::OCCUPIED_MARKER, below_one::<{ key::OCCUPIED_MARKER }, 3> as _),
        (key::FIGHT_REACTION, below_two::<{ key::FIGHT_REACTION }, 4> as _),
        (key::PERK_RANK, perk_rank as _),
        (key::QUEUED_TARGETS, below_one::<{ key::QUEUED_TARGETS }, 9> as _),
        (key::LAST_IDLE, form_one::<{ key::LAST_IDLE }, { kind::IDLE }> as _),
        (key::LAST_CRIPPLED, form_one::<{ key::LAST_CRIPPLED }, { kind::ACTOR_VALUE }> as _),
        (key::CRIME_FACTION, form_one::<{ key::CRIME_FACTION }, { kind::FACTION }> as _),
        (key::PACKAGE, form_one::<{ key::PACKAGE }, { kind::PACKAGE }> as _),
        (key::PACKAGE_BEFORE, form_one::<{ key::PACKAGE_BEFORE }, { kind::PACKAGE }> as _),
        (key::RUNNING_PACKAGE, running_package as _),
        (key::ZONE, form_one::<{ key::ZONE }, { kind::ZONE }> as _),
        (key::LOCATION, form_one::<{ key::LOCATION }, { kind::LOCATION }> as _),
    ]
}

/// Stand-ins with a shape of their own.
fn others() -> Vec<(usize, *const c_void)> {
    vec![
        (key::SHIELD, shield as _),
        (key::CARES_ABOUT_CRIMES, whether_both::<{ key::CARES_ABOUT_CRIMES }> as _),
        (key::FIGHTS, whether_both::<{ key::FIGHTS }> as _),
        (key::EQUIPMENT_KIND, equipment_kind as _),
        (key::IS_SWIMMING, is_in_state as _),
        (key::INSTANCE, mods_in_world as _),
        (key::CURRENT_WEAPON, current_weapon as _),
        (key::WEAPON_PLACE, place_of_weapon as _),
        (key::ATTACK_STAGE, attack_stage as _),
        (key::MAIN_ITEM, main_item as _),
        (key::MAIN_SLOT, main_slot as _),
        (key::ATTACK, attack as _),
        (key::RELATIONSHIP, relationship_between as _),
        (key::RANK_OF_BASE, rank_of_base as _),
        (key::RANK, rank_now as _),
        (key::REACTION_OF_FACTION, reaction_of_faction as _),
        (key::WANTS_TO_HELP, wants_to_help as _),
        (key::SUFFERED_CRIME, suffered_crime as _),
        (key::HOSTILES, find_hostiles as _),
        (key::LOOK, look as _),
        (key::NOTICED, noticed as _),
        (key::USES_OF_SPELL, uses_of_spell as _),
        (key::SKILL_EFFECT, costliest_effect as _),
        (key::SLOT, slot_of as _),
        (key::PLACE_IN_LIST, place_in_list as _),
        (key::EQUIPMENT, equipment_list as _),
        (key::EQUIPMENT_LOCK, nothing as _),
        (key::GUARD_WARNINGS, warnings as _),
        (key::CUSTOM_PACKAGE, custom_package as _),
        (key::CRIMES_OF_PLAYER, crimes_of_player as _),
        (key::LOCK_LEVEL, lock_level as _),
        (key::LOCK, lock as _),
        (key::DEATHS, deaths as _),
        (key::DEATHS_AT, deaths_at as _),
        (key::LOCATION_IN_ALIAS, location_in_alias as _),
        (key::ACTIVATOR_VOICE, voice_of_activator as _),
        (key::OWNER, owner as _),
        (key::IS_IN_PAIRED_ANIMATION, is_paired as _),
        (key::MOUNT, mount as _),
        (key::WORKSHOPS, all_workshops as _),
        (key::REGIONS, region_list as _),
        (key::HEARS_FREQUENCY, hears_frequency as _),
        (key::IS_CAMERA_IN, is_camera_in as _),
        (key::CAMERA_STATE, camera_state as _),
        (key::SHOT, shot as _),
        (key::SEEN_PLACE, seen_place as _),
        (key::MOVEMENT_CHANGE, wanted_change as _),
        (key::INPUT, find_input as _),
        (key::VISIT_STATISTICS, visit_statistics as _),
        (key::STATISTIC, statistic as _),
        (key::ARE_CONTROLS_ENABLED, are_controls_enabled as _),
        (key::RELEASE_SHOT, nothing as _),
        // The only instance of all actor values.
        (0x1_4006_b1f0, actor_values as _),
        // Writes into the console.
        (0x1_4126_2e90, nothing as _),
        // Frees the memory of a list for a moment, which is ours here.
        (0x1_41b1_14b0, nothing as _),
    ]
}

/// The table of functions of a class. Methods that nobody expects end the test.
fn table(name: u32, methods: &[(usize, *const c_void)]) -> usize {
    let table = object(Part::Tables, name, 0);
    // SAFETY: the object has room for that many functions.
    unsafe {
        (0..SIZE).for_each(|index| write(table, index * 8, unexpected as *const c_void));
        methods.iter().for_each(|&(place, method)| write(table, place, method));
    }
    table
}

/// The tables of all classes here.
#[derive(Clone, Copy, Debug)]
struct Tables {
    form: usize,
    counted: usize,
    keywords: usize,
    spell_keywords: usize,
    values: usize,
    person_values: usize,
    movement: usize,
    mods: usize,
    place: usize,
    input: usize,
}

fn tables() -> Tables {
    const SPELL_KIND: usize = 0x338;
    thread_local! {
        static TABLES: Cell<Option<Tables>> = const { Cell::new(None) };
    }
    if let Some(tables) = TABLES.get() {
        return tables;
    }
    let form_methods: [(usize, *const c_void); 24] = [
        (0xd8, whether_one::<{ key::IS_KNOWN }> as _),
        (0xe8, whether_one::<{ key::IS_PLAYABLE }> as _),
        (0x170, whether_one::<{ key::CAN_BE_WORN }> as _),
        (0x180, is_magic as _),
        (0x2e0, form_one::<{ key::SCENE }, { kind::SCENE }> as _),
        (SPELL_KIND, below_one::<{ key::SPELL_KIND }, 8> as _),
        (0x348, below_one::<{ key::CASTING }, 3> as _),
        (0x3e0, caster as _),
        (0x3e8, magic_target as _),
        (0x3f0, whether_one::<{ key::IS_CHILD }> as _),
        (0x460, model as _),
        (0x470, whether_one::<{ key::IS_SEEN_FROM_BEHIND }> as _),
        (0x510, biped as _),
        (0x600, whether_one::<{ key::IS_DEAD }> as _),
        (0x6c8, bounty::<{ key::BOUNTY }> as _),
        (0x708, whether_one::<{ key::FEEDS }> as _),
        (0x790, combat_group as _),
        (0x7f0, whether_one::<{ key::IS_IN_COMBAT }> as _),
        (0x830, whether_one::<{ key::WAS_ATTACKED }> as _),
        (0x850, is_in_faction as _),
        (0x898, seen_point as _),
        (0x8e8, handle_one::<{ key::LAST_MOUNT }> as _),
        (0x9a0, bounty::<{ key::VIOLENT_BOUNTY }> as _),
        (0x9a8, bounty::<{ key::NONVIOLENT_BOUNTY }> as _),
    ];
    let tables = Tables {
        form: table(1, &form_methods),
        counted: table(2, &[(0x8, nothing as _)]),
        keywords: table(3, &[(0x8, whether_part::<{ key::HAS_KEYWORD }, KEYWORDS> as _)]),
        spell_keywords: table(4, &[(0x8, whether_part::<{ key::HAS_KEYWORD }, SPELL_KEYWORDS> as _)]),
        values: table(
            5,
            &[
                (0x8, real_part::<{ key::VALUE }, VALUES> as _),
                (0x10, real_part::<{ key::PERMANENT_VALUE }, VALUES> as _),
                (0x18, real_part::<{ key::BASE_VALUE }, VALUES> as _),
            ],
        ),
        person_values: table(6, &[(0x10, real_part::<{ key::PERMANENT_VALUE }, PERSON_VALUES> as _)]),
        movement: table(
            7,
            &[(0x28, real_part_alone::<{ key::SPEED }, MOVEMENT> as _), (0x40, angular_speed as _), (0x120, rest as _)],
        ),
        mods: table(8, &[(0, nothing as _)]),
        place: table(9, &[(0x18, is_at as _)]),
        input: table(10, &[(0x28, has_value as _), (0x58, type_of_input as _)]),
    };
    TABLES.set(Some(tables));
    tables
}

/// The base of somebody or something.
pub fn base_of(number: u32) -> u32 {
    const KINDS: [u8; 8] = [
        kind::WEAPON,
        kind::WEAPON,
        kind::FURNITURE,
        kind::TERMINAL,
        kind::TALKING_ACTIVATOR,
        kind::SPELL,
        kind::ENCHANTMENT,
        kind::PERSON,
    ];
    let kind = if facts::is_actor(number) {
        kind::PERSON
    } else {
        KINDS[below(key::BASE, number, 1, KINDS.len() as u32) as usize]
    };
    facts::numbered(kind, below(key::BASE, number, 0, 3))
}

/// Whom somebody fights together with others. Some are gone.
pub fn combat_targets(number: u32) -> Vec<u32> {
    (1..=below(key::COMBAT_GROUP, number, 1, 4)).map(|index| actor(key::COMBAT_GROUP, number, 1 + index)).collect()
}

/// The factions of a person by their base, as the game has them. Some are missing.
pub fn factions_of(person: u32) -> Vec<u32> {
    (1..=below(key::PERSON_FACTIONS, person, 0, 4))
        .map(|index| form(key::PERSON_FACTIONS, person, index, kind::FACTION))
        .collect()
}

/// Writes all fields of somebody or something that the functions look at.
fn fill_reference(number: u32) {
    const HOLDERS: usize = 0x28;
    let (address, tables) = (address(number), tables());
    let field = |place| bits(place, number, 0);
    let extra = object(Part::Extra, number, 0);
    let process = object(Part::Process, number, 0);
    // SAFETY: an object has room for all fields of the player, who has the most.
    unsafe {
        write(address, 0, tables.form);
        write(address, TYPE, kind_of(number));
        write(address, key::FLAGS, field(key::FLAGS));
        write(address, COUNTED, tables.counted);
        write(address, HOLDERS, 0x300_u32);
        write(address, KEYWORDS, tables.keywords);
        write(address, VALUES, tables.values);
        write(address, MOVEMENT, tables.movement);
        write(address, key::HEIGHT, real(key::HEIGHT, number, 0));
        write(address, key::BASE, self::address(base_of(number)));
        write(address, EXTRA, extra);
        write(address, key::STATE, state(number));
        write(address, key::OTHER_STATE, other_state(number));
        for place in [key::ACTOR_FLAGS, key::MORE_FLAGS, key::LAST_FLAGS] {
            write(address, place, field(place));
        }
        write(address, key::PROCESS, if has_process(number) { process } else { 0 });
        write(process, key::IDLE_FLAGS, field(key::IDLE_FLAGS));
        write(process, key::IS_FAR, u8::from(is_far(number)));
        write(address, key::SPEAKS_TO, reference(key::SPEAKS_TO, number, 0));
        write(address, key::COMBAT_TARGET, actor(key::COMBAT_TARGET, number, 0));
        for source in 0..4 {
            let spell = form(key::CHOSEN_SPELLS, number, source, kind::SPELL);
            write(address, key::CHOSEN_SPELLS + source as usize * 8, self::address(spell));
        }
        write(address, key::COMBAT_GROUP, fill_combat_group(number));
    }
}

/// Gives the group that somebody fights in, or 0 if they have none.
fn fill_combat_group(number: u32) -> usize {
    const TARGETS: usize = 0x8;
    const TARGET_COUNT: usize = 0x18;
    const MEMBERS: usize = 0x30;
    const TARGET_SIZE: usize = 0xd0;
    let [group, list] = [0, 1].map(|index| object(Part::CombatGroup, number, index));
    let targets = combat_targets(number);
    // SAFETY: the objects have room for up to four targets.
    unsafe {
        targets.iter().enumerate().for_each(|(index, &target)| write(list, index * TARGET_SIZE, target));
        write(group, TARGETS, list);
        write(group, TARGET_COUNT, targets.len() as u32);
        write(group, MEMBERS, below(key::COMBAT_GROUP, number, 9, 9));
    }
    if whether(key::COMBAT_GROUP, number, 0) { group } else { 0 }
}

/// Whether somebody does something now.
pub fn has_process(number: u32) -> bool {
    below(key::PROCESS, number, 0, 5) != 0
}

/// Whether somebody is too far from the player to do everything.
pub fn is_far(number: u32) -> bool {
    below(key::IS_FAR, number, 0, 4) == 0
}

/// The life, fall and flight of somebody, with only numbers that the game knows.
pub fn state(number: u32) -> u32 {
    let part = |index, count| below(key::STATE, number, index, count);
    part(0, 9) << 17 | part(1, 9) << 21 | part(2, 7) << 14
}

/// What somebody does with their weapon, how they stand, and so on, also with only known numbers.
pub fn other_state(number: u32) -> u32 {
    let part = |index, count| below(key::OTHER_STATE, number, index, count);
    let flags = bits(key::OTHER_STATE, number, 99) & 0b11_0001_0000;
    part(0, 6) << 1 | flags | part(1, 6) << 11 | part(2, 9) << 14 | part(3, 4) << 18 | recoil(number) << 6
}

/// Two bits that say how somebody recoils.
fn recoil(number: u32) -> u32 {
    below(key::OTHER_STATE, number, 50, 6) % 4
}

fn fill_player() {
    let (player, address) = (facts::PLAYER, address(facts::PLAYER));
    // SAFETY: an object has room for all fields of the player.
    unsafe {
        write(address, key::CELL, self::address(players_cell()));
        write(address, key::CARRIED, reference(key::CARRIED, player, 0));
        write(address, key::SUGGESTED_CLASS, self::address(form(key::SUGGESTED_CLASS, player, 0, kind::CLASS)));
        write(address, key::COMPANIONS, below(key::COMPANIONS, player, 0, 9));
        write(address, key::IS_MURDERER, whether(key::IS_MURDERER, player, 0));
        write(address, key::ANSWER, below(key::ANSWER, player, 0, 5));
        for place in [key::IS_TRANSPORTED, key::IS_ASLEEP, key::IS_POSITIONED] {
            write(address, place, bits(place, player, 0) as u8);
        }
    }
}

/// The race of a person. Everybody has one.
pub fn race_of(person: u32) -> u32 {
    facts::numbered(kind::RACE, below(key::RACE, person, 0, 3))
}

/// The cell that the player is in, if they are in one.
pub fn players_cell() -> u32 {
    form(key::CELL, facts::PLAYER, 0, CELL)
}

const CELL: u8 = 0xb0;

/// Writes all fields of a form that the functions look at.
fn fill_form(number: u32) {
    let (address, tables, kind) = (address(number), tables(), kind_of(number));
    let field = |place| bits(place, number, 0);
    let link = |place, kind| self::address(form(place, number, 0, kind));
    // SAFETY: an object has room for all fields of any form.
    unsafe {
        write(address, 0, tables.form);
        write(address, TYPE, kind);
        match kind {
            kind::PERSON => {
                let list = object(Part::List, number, 30);
                let factions = factions_of(number);
                factions
                    .iter()
                    .enumerate()
                    .for_each(|(index, &faction)| write(list, index * 16, self::address(faction)));
                write(address, FACTION_LIST, list);
                write(address, key::PERSON_FACTIONS, factions.len() as u32);
                write(address, PERSON_VALUES, tables.person_values);
                write(address, key::RACE, self::address(race_of(number)));
                write(address, key::CLASS, link(key::CLASS, kind::CLASS));
            }
            kind::SPELL | kind::ENCHANTMENT => {
                write(address, SPELL_KEYWORDS, tables.spell_keywords);
                write(address, key::SPELL_PERK, link(key::SPELL_PERK, kind::PERK));
            }
            kind::FACTION => write(address, key::FACTION_FLAGS, field(key::FACTION_FLAGS)),
            kind::PACKAGE => {
                write(address, key::PACKAGE_KIND, package_kind(number) as u8);
                write(address, key::WARNINGS, signed(key::WARNINGS, number, 0));
            }
            kind::WEAPON => {
                write(address, key::WEAPON_FLAGS, field(key::WEAPON_FLAGS));
                write(address, key::WEAPON_SKILL, link(key::WEAPON_SKILL, kind::ACTOR_VALUE));
                write(address, key::WEAPON_KIND, weapon_kind(number));
            }
            kind::QUEST => {
                write(address, key::QUEST_FLAGS, field(key::QUEST_FLAGS) as u8);
                write(address, key::QUEST_STARTS, usize::from(below(key::QUEST_STARTS, number, 0, 4) == 0));
            }
            kind::ZONE => write(address, key::ZONE_LEVEL, below(key::ZONE_LEVEL, number, 0, 60) as u16 / 2 % 20),
            kind::SCENE => write(address, key::SCENE_FLAGS, field(key::SCENE_FLAGS)),
            kind::LIST => {
                const FORMS: usize = 0x20;
                let list = object(Part::List, number, 31);
                let items = items_of(number);
                items.iter().enumerate().for_each(|(index, &item)| write(list, index * 8, self::address(item)));
                write(address, FORMS, list);
                write(address, key::LIST_COUNT, items.len() as u32);
            }
            _ => {}
        }
    }
}

/// The level of a zone, which is worked out if the zone has none.
pub fn zone_level(zone: u32) -> u32 {
    match below(key::ZONE_LEVEL, zone, 0, 60) / 2 % 20 {
        0 => below(key::CALCULATED_ZONE_LEVEL, zone, 0, 60),
        level => level,
    }
}

/// A kind of package, where those with warnings are more often than others.
pub fn package_kind(package: u32) -> i8 {
    const GUARD: i8 = 14;
    const ALARM: i8 = 21;
    const TRESPASS: i8 = 23;
    match below(key::PACKAGE_KIND, package, 1, 8) {
        0 => GUARD,
        1 => ALARM,
        2 => TRESPASS,
        _ => below(key::PACKAGE_KIND, package, 0, 45) as i8,
    }
}

pub fn weapon_kind(weapon: u32) -> u8 {
    below(key::WEAPON_KIND, weapon, 0, 12) as u8
}

/// What is in a list of forms.
pub fn items_of(list: u32) -> Vec<u32> {
    (0..below(key::LIST_COUNT, list, 9, 4)).map(|index| weapon_at(list, index)).collect()
}

fn weapon_at(list: u32, index: u32) -> u32 {
    facts::numbered(kind::WEAPON, below(key::LIST_COUNT, list, index, 3))
}

/// Writes what the game has only once.
fn fill_globals(game: &Game) {
    const PLAYER: usize = 0x1_45aa_4388;
    const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    const VATS_MODE: usize = 0x40;
    const MENU_SPEAKER: usize = 0x14;
    const COUNTS_OF_ACTORS: usize = 0x20;
    const FREQUENCY: usize = 0x1ac;
    /// Where the camera has the states that it goes back to: a list whose few items stand in it.
    const CAMERA_LIST_KIND: usize = 0x68;
    const CAMERA_STATES: usize = 0x70;
    const CAMERA_STATE_COUNT: usize = 0xd8;

    let part = |index| object(Part::Global, 0, index);
    let [vats, camera, topics, lists, pip_boy] = [1, 2, 3, 4, 5].map(part);
    // SAFETY: the globals hold pointers, and the objects have room for the fields.
    unsafe {
        *game.global::<usize>(PLAYER) = address(facts::PLAYER);
        *game.global::<u32>(PLAYER_HANDLE) = facts::PLAYER;
        for (place, part) in [key::VATS, key::CAMERA, key::TOPICS, key::ACTOR_LISTS, key::PIP_BOY]
            .into_iter()
            .zip([vats, camera, topics, lists, pip_boy])
        {
            *game.global::<usize>(place) = part;
        }
        write(vats, VATS_MODE, vats_mode());
        write(topics, MENU_SPEAKER, reference(key::TOPICS, 0, 0));
        write(lists, COUNTS_OF_ACTORS, [1, 2].map(|index| below(key::ACTOR_LISTS, index, 0, 50)));
        write(pip_boy, FREQUENCY, chosen_frequency().unwrap_or(f32::MAX));
        write(camera, CAMERA_LIST_KIND, 1_u32 << 31);
        let states = states_after_vats();
        states
            .iter()
            .enumerate()
            .for_each(|(index, &state)| write(camera, CAMERA_STATES + index * 8, 0x1000 + state as usize));
        write(camera, CAMERA_STATE_COUNT, states.len() as u32);
    }
}

pub fn vats_mode() -> u32 {
    below(key::VATS, 0, 0, 5)
}

pub fn chosen_frequency() -> Option<f32> {
    whether(key::PIP_BOY, 0, 0).then(|| real(key::PIP_BOY, 1, 0))
}

/// The game in the made-up world.
///
/// Other functions stand there for the rest of the process, so all tests here take the game from this one.
pub fn made_up_game() -> MutexGuard<'static, Game> {
    static ONCE: Once = Once::new();
    let mut game = game();
    ONCE.call_once(|| {
        for (address, function) in stand_ins() {
            // SAFETY: the functions here have the signatures of those that they stand in for.
            unsafe { game.replace(address, function) };
        }
    });
    game
}

/// Who else conditions are about, by their numbers, which are 0 for nobody.
#[derive(Clone, Copy, Debug, Default)]
pub struct StageScope {
    pub quest: u32,
    pub actor: u32,
    /// Whether they belong to a package.
    pub has_inputs: bool,
}

/// Goes to another world, and writes everything of it into the memory of the game.
pub fn change_world(game: &Game, number: u32, scope: StageScope, inputs: &[(u8, StageInput)]) {
    facts::set_world(number);
    references().for_each(fill_reference);
    fill_player();
    let kinds = [
        kind::KEYWORD,
        kind::CLASS,
        kind::FACTION,
        kind::RACE,
        kind::SPELL,
        kind::TALKING_ACTIVATOR,
        kind::FURNITURE,
        kind::WEAPON,
        kind::PERSON,
        kind::TERMINAL,
        kind::REGION,
        kind::PACKAGE,
        kind::LIST,
        kind::ENCHANTMENT,
        kind::ACTOR_VALUE,
        kind::EFFECT,
        kind::PERK,
        kind::IDLE,
        kind::SLOT,
        kind::ROLE,
        kind::LOCATION,
        kind::QUEST,
        kind::ZONE,
        kind::SCENE,
        CELL,
        LIGHT,
    ];
    kinds.into_iter().flat_map(forms).for_each(fill_form);
    fill_globals(game);
    fill_scope(game, scope, inputs);
}

/// Writes where conditions are asked, which the game has in variables of the thread.
fn fill_scope(game: &Game, scope: StageScope, inputs: &[(u8, StageInput)]) {
    const QUEST: usize = 0x850;
    const INPUTS_OF_PACKAGE: usize = 0x870;
    const ACTOR: usize = 0x880;
    const BOOL: usize = 0x10;
    const VALUE: usize = 0x18;

    let tables = tables();
    INPUTS.set(inputs.to_vec());
    // SAFETY: the variables hold pointers, and the objects have room for the fields.
    unsafe {
        *game.thread_local::<usize>(QUEST) = address(scope.quest);
        *game.thread_local::<usize>(ACTOR) = address(scope.actor);
        *game.thread_local::<usize>(INPUTS_OF_PACKAGE) = if scope.has_inputs { object(Part::List, 0, 40) } else { 0 };
        *game.thread_local::<usize>(key::VICTIM) = address(form(key::VICTIM, 0, 0, kind::PERSON));
        for &(number, value) in inputs {
            let input = object(Part::Input, u32::from(number) + 1, 0);
            write(input, 0, tables.place);
            write(input, INPUT, tables.input);
            match value {
                // The other bits mean something else.
                StageInput::Bool(value) => write(input, BOOL, 0b101 | u8::from(value) << 1),
                StageInput::Int(value) => write(input, VALUE, value),
                StageInput::Float(value) => write(input, VALUE, value),
                StageInput::Place => {}
            }
        }
    }
}

/// What a function is asked, as it is in the memory of the game.
#[derive(Clone, Copy, Debug)]
pub struct StageQuestion {
    pub subject: u32,
    pub parameters: [usize; 2],
}

/// Two functions remember whom they were asked about last, and answer the same without looking. This makes them forget.
fn forget_last_answers(game: &Game) {
    const ABOUT_FACTION: usize = 0x1_459d_9ce8;
    const ABOUT_RACE: usize = 0x1_459d_9d18;
    for place in [ABOUT_FACTION, ABOUT_RACE] {
        // SAFETY: both are pointers that the functions only compare.
        unsafe { *game.global::<usize>(place) = 1 };
    }
}

/// Asks the game's function at this address, as if it was never asked before.
pub fn ask(game: &Game, function: usize, question: StageQuestion) -> Option<f32> {
    forget_last_answers(game);
    ask_again(game, function, question)
}

/// Asks the game's function at this address.
pub fn ask_again(game: &Game, function: usize, question: StageQuestion) -> Option<f32> {
    /// Where the template is that the game has chosen for something.
    const TEMPLATE: usize = 6;
    type Condition = unsafe extern "win64" fn(*const [usize; 16], usize, usize, *mut f32) -> bool;

    let mut about = [0; 16];
    about[0] = address(question.subject);
    let template = object(Part::Template, 0, 0);
    // SAFETY: the object has room for the level.
    unsafe { write(template, key::TEMPLATE_LEVEL, below(key::TEMPLATE_LEVEL, 0, 1, 90) as u8) };
    about[TEMPLATE] = if whether(key::TEMPLATE_LEVEL, 0, 0) { template } else { 0 };
    let [first, second] = question.parameters;
    // The game sets this before it asks. Some functions leave it so.
    let mut answer = 0.0;
    // SAFETY: the signature of all functions for conditions. Everything that they look at is made up here.
    let has_answer = unsafe { game.function::<Condition>(function)(&about, first, second, &mut answer) };
    has_answer.then_some(answer)
}
