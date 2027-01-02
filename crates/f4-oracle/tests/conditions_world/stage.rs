//! The game's side of what the made-up world has beyond that of `conditions_people`: more fields, and functions that
//! stand in for more of the game's.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, sync::Once};

use f4_oracle::game::Game;

use super::{
    keys as key, kinds,
    scripts::{self, name_of_text},
};
use crate::conditions_people::{
    facts::{self, actor, below, bits, form, real, reference, whether},
    keys as people,
    stage::{self, address},
};

/// Where a form has its number, its type and its table of functions.
const NUMBER: usize = 0x14;
const TYPE: usize = 0x1a;
/// Where a part of something begins that has its own table of functions.
const GRAPHS: usize = 0x48;
const MOVEMENT: usize = 0x128;
const PLACE_KEYWORDS: usize = 0x38;
const BODY_PARTS: usize = 0x1e0;
const EFFECT_KEYWORDS: usize = 0x48;
/// Where somebody has what they do now.
const PROCESS: usize = 0x300;

/// The size of an object, which is enough for the player.
const SIZE: usize = 0x1000 / 8;

thread_local! {
    /// All objects that only this test has, by what they are and their number. They are never freed.
    static OBJECTS: RefCell<HashMap<(usize, u32), usize>> = RefCell::default();
}

/// The object for these, which has room for anything. What it is says a key.
pub fn object(what: usize, number: u32) -> usize {
    OBJECTS.with_borrow_mut(|objects| {
        *objects.entry((what, number)).or_insert_with(|| {
            let address = Box::leak(Box::new([0_u64; SIZE])).as_mut_ptr().expose_provenance();
            // SAFETY: the place is in the new object.
            unsafe { write(address, NUMBER, number) };
            address
        })
    })
}

/// The object for these if there is one, or else 0.
fn object_if(exists: bool, what: usize, number: u32) -> usize {
    if exists { object(what, number) } else { 0 }
}

/// The number of a form or another object, or 0 for none.
pub fn number_of(address: usize) -> u32 {
    // SAFETY: the callers have objects from here or from the other stage, which have their number there too.
    if address == 0 { 0 } else { unsafe { read(address, NUMBER) } }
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

// Facts that are more than one look.

pub fn signed(key: usize, about: u32, other: u32) -> i32 {
    below(key, about, other, 100) as i32 - 50
}

/// A number that is often one of the first few.
pub fn small(key: usize, about: u32, other: u32) -> i32 {
    below(key, about, other, 6) as i32 - 1
}

/// Three numbers.
pub fn vector(key: usize, about: u32) -> [f32; 3] {
    [0x100, 0x200, 0x300].map(|axis| real(key, about, axis))
}

/// An angle in radians, a few turns to both sides at most.
pub fn angle(key: usize, about: u32) -> f32 {
    real(key, about, 0) / 10.0
}

/// How long the camera has shown a conversation, if it does.
pub fn dialogue_seconds() -> Option<f32> {
    whether(people::IS_CAMERA_IN, DIALOGUE, 0).then(|| real(key::DIALOGUE_SECONDS, 0, 0))
}

/// The number of the camera's state in a conversation.
const DIALOGUE: u32 = 0xc;

/// What two people are to each other. Some are nothing, but still have a relationship.
pub fn association(one: u32, other: u32) -> Option<u32> {
    (below(key::RELATIONSHIP, one, other, 4) != 0)
        .then(|| form(key::RELATIONSHIP, one, other ^ 0x100, kinds::ASSOCIATION))
}

/// The steps of a package, by the number of its list and their place in it.
pub fn step(package: u32, actor: u32) -> u32 {
    steps(below(key::STEPS, package, 0, STEP_LISTS))[below(key::STEP, actor, 0, STEPS_IN_LIST) as usize]
}

const STEP_LISTS: u32 = 4;
const STEPS_IN_LIST: u32 = 20;

/// A list of steps. All that exist are in one of them, and one more.
fn steps(list: u32) -> [u32; STEPS_IN_LIST as usize] {
    std::array::from_fn(|index| (list * STEPS_IN_LIST + index as u32) % 57)
}

/// The fields of a shot in V.A.T.S.
#[derive(Clone, Copy, Debug)]
pub struct StageShot {
    pub action: i32,
    pub target: u32,
    pub limb: i32,
    pub weapon: u32,
    pub effect: u32,
    pub hit: u32,
    /// Bits for what the dice, the stranger and so on do, in two bytes.
    pub bits: [u8; 2],
}

pub fn shot() -> Option<StageShot> {
    whether(key::SHOT, 0, 0).then(|| StageShot {
        action: below(key::SHOT, 1, 0, 3) as i32 + 2,
        target: reference(key::SHOT, 2, 0),
        limb: small(key::SHOT, 3, 0),
        weapon: form(key::SHOT, 4, 0, kinds::WEAPON),
        effect: form(key::SHOT, 5, 0, kinds::SPELL),
        hit: bits(key::SHOT, 6, 0),
        bits: [bits(key::SHOT, 7, 0) as u8, bits(key::SHOT, 8, 0) as u8],
    })
}

/// The flags of a projectile, of which one says how it flies.
pub fn projectile_flags(projectile: u32) -> u32 {
    1 << (16 + below(key::PROJECTILE, projectile, 1, 7)) | bits(key::PROJECTILE, projectile, 2) & 0x3fff
}

/// What flies from a spell.
pub fn projectile_of_spell(spell: u32, with_both_hands: bool) -> u32 {
    if below(key::MAIN_EFFECT, spell, 0, 6) == 0 {
        return 0;
    }
    form(key::PROJECTILE_OF_EFFECT, spell, with_both_hands.into(), kinds::PROJECTILE)
}

/// The number of a kind of weapon, which is a gun more often than others.
pub fn kind_of_weapon(weapon: u32) -> u8 {
    stage::weapon_kind(weapon)
}

// Stand-ins that have the same shape. `KEY` says what is asked. All of them get objects.

unsafe extern "win64" fn whether_one<const KEY: usize>(about: usize) -> bool {
    whether(KEY, number_of(about), 0)
}

unsafe extern "win64" fn whether_two<const KEY: usize>(about: usize, other: usize) -> bool {
    whether(KEY, number_of(about), number_of(other))
}

/// For a method of a part of something that begins at `PART`.
unsafe extern "win64" fn whether_part<const KEY: usize, const PART: usize>(part: usize, other: usize) -> bool {
    whether(KEY, number_of(part - PART), number_of(other))
}

unsafe extern "win64" fn whether_number<const KEY: usize>(about: usize, number: u32) -> bool {
    whether(KEY, number_of(about), number)
}

/// For functions that only ask about the player, or about nobody.
unsafe extern "win64" fn whether_any<const KEY: usize>() -> bool {
    whether(KEY, 0, 0)
}

/// For functions with the player first, whom they do not look at here.
unsafe extern "win64" fn real_for_player<const KEY: usize>(_: usize, about: usize) -> f32 {
    real(KEY, number_of(about), 0)
}

unsafe extern "win64" fn real_one<const KEY: usize>(about: usize) -> f32 {
    real(KEY, number_of(about), 0)
}

unsafe extern "win64" fn real_two<const KEY: usize>(about: usize, other: usize) -> f32 {
    real(KEY, number_of(about), number_of(other))
}

unsafe extern "win64" fn angle_one<const KEY: usize>(about: usize) -> f32 {
    angle(KEY, number_of(about))
}

unsafe extern "win64" fn signed_one<const KEY: usize>(about: usize) -> i32 {
    signed(KEY, number_of(about), 0)
}

unsafe extern "win64" fn small_one<const KEY: usize>(about: usize) -> i32 {
    small(KEY, number_of(about), 0)
}

unsafe extern "win64" fn below_one<const KEY: usize, const COUNT: u32>(about: usize) -> u32 {
    below(KEY, number_of(about), 0, COUNT)
}

/// Any number, also those for which the highest bit is set.
unsafe extern "win64" fn bits_one<const KEY: usize>(about: usize) -> u32 {
    bits(KEY, number_of(about), 0)
}

/// For functions with the player first.
unsafe extern "win64" fn bits_for_player<const KEY: usize>(_: usize, about: usize) -> u32 {
    bits(KEY, number_of(about), 0)
}

unsafe extern "win64" fn form_one<const KEY: usize, const KIND: u8>(about: usize) -> usize {
    if about == 0 { 0 } else { address(form(KEY, number_of(about), 0, KIND)) }
}

unsafe extern "win64" fn form_two<const KEY: usize, const KIND: u8>(about: usize, other: usize) -> usize {
    address(form(KEY, number_of(about), number_of(other), KIND))
}

/// Gives an object that only says that it is there.
unsafe extern "win64" fn something<const KEY: usize>(about: usize) -> usize {
    let about = number_of(about);
    object_if(whether(KEY, about, 0), KEY, about)
}

unsafe extern "win64" fn reference_by<const KEY: usize>(about: usize, other: usize) -> usize {
    address(reference(KEY, number_of(about), number_of(other)))
}

/// Gives a handle, which is a number here.
unsafe extern "win64" fn handle_of<const KEY: usize>(about: usize, found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = reference(KEY, number_of(about), 0) };
    found
}

unsafe extern "win64" fn vector_one<const KEY: usize>(about: usize, found: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the game passes room for a vector.
    unsafe { *found = vector(KEY, number_of(about)) };
    found
}

unsafe extern "win64" fn nothing() -> usize {
    0
}

// Stand-ins with a shape of their own.

unsafe extern "win64" fn is_object(about: usize) -> bool {
    kinds::is_object(number_of(about))
}

unsafe extern "win64" fn is_reference(about: usize) -> bool {
    (1..0x100).contains(&number_of(about))
}

unsafe extern "win64" fn time_span(span: u32, hour: f32) -> bool {
    whether(key::TIME_SPAN, span, hour.to_bits())
}

/// How far two are from each other, by what counts as near.
pub fn distance(key: usize, from: u32, to: u32, counts_disabled: bool, counts_other_spaces: bool) -> f32 {
    let reach = u32::from(counts_disabled) << 8 | u32::from(counts_other_spaces) << 9;
    if to == 0 { f32::MAX } else { real(key, from, to ^ reach).abs() }
}

unsafe extern "win64" fn distance_between(from: usize, to: usize, disabled: bool, spaces: bool) -> f32 {
    // Without anybody to begin with, the original reads from nowhere. Ours says 0.
    if from == 0 { 0.0 } else { distance(key::DISTANCE, number_of(from), number_of(to), disabled, spaces) }
}

unsafe extern "win64" fn distance_squared(from: usize, to: usize, disabled: bool, spaces: bool, _: bool) -> f32 {
    distance(key::DISTANCE_SQUARED, number_of(from), number_of(to), disabled, spaces)
}

/// The casting of a spell, and the first angle of something in the world, are at the same place in their tables.
unsafe extern "win64" fn casting_or_first_angle(about: usize, found: *mut [f32; 3]) -> usize {
    let about = number_of(about);
    if (1..0x100).contains(&about) {
        // SAFETY: the game passes room for a vector.
        unsafe { *found = vector(key::FIRST_ANGLE, about) };
        found.expose_provenance()
    } else {
        below(people::CASTING, about, 0, 3) as usize
    }
}

unsafe extern "win64" fn player_sees(_: usize, target: usize, _: *mut bool) -> bool {
    whether(key::PLAYER_SEES, number_of(target), 0)
}

unsafe extern "win64" fn is_listed(list: usize, form: usize) -> i32 {
    let wanted = number_of(form);
    kinds::listed(number_of(list)).iter().position(|&form| form == wanted).map_or(-1, |place| place as i32)
}

unsafe extern "win64" fn container(holder: usize) -> usize {
    let holder = number_of(holder);
    object_if(can_hold_items(holder), key::CONTAINER, holder)
}

pub fn can_hold_items(holder: u32) -> bool {
    holder != 0 && (facts::is_actor(holder) || whether(key::CONTAINER, holder, 0))
}

/// Where a stack says how many there are.
const STACK_COUNT: usize = 0x20;

unsafe extern "win64" fn count_in_stacks(item: *const [usize; 2]) -> u32 {
    // SAFETY: an item has its form and its stack, which is an object from here.
    unsafe { read((*item)[1], STACK_COUNT) }
}

unsafe extern "win64" fn is_stack_worn(item: *const [usize; 2], _: u32) -> bool {
    // SAFETY: as above.
    let stack = number_of(unsafe { (*item)[1] });
    kinds::is_worn(stack >> 8, (stack & 0xff) as usize)
}

/// The item that the game fills again and again.
unsafe extern "win64" fn scratch_item() -> usize {
    let item = object(key::SCRATCH_ITEM, 0);
    // SAFETY: the object has room for both.
    unsafe { write(item, 8, object(key::SCRATCH_ITEM, 1)) };
    item
}

unsafe extern "win64" fn components(holder: usize, count: *mut u32, component: usize, _: bool) {
    // SAFETY: the game passes room for a number.
    unsafe { *count = bits(key::COMPONENTS, number_of(holder), number_of(component)) };
}

/// What is no keyword is not counted.
unsafe extern "win64" fn count_labeled(holder: usize, keyword: usize, kind: u8, is_worn: bool) -> u32 {
    let among = match (kind, is_worn) {
        (0, false) => 0,
        (kinds::ARMOR, true) => 0x1000,
        _ => stop("the game counts other items"),
    };
    if keyword == 0 { 0 } else { bits(key::COUNT_LABELED, number_of(holder), number_of(keyword) ^ among << 8) }
}

/// Ends the process. A panic could not pass through the code of the game.
pub fn stop(reason: &str) -> ! {
    eprintln!("{reason}");
    std::process::abort();
}

/// How many items somebody has, all counted.
unsafe extern "win64" fn count_of_item(holder: usize, item: usize) -> u32 {
    let item = number_of(item);
    items(number_of(holder)).into_iter().filter(|&(own, _)| own == item).map(|(_, count)| count).sum()
}

/// What something has, as far as anybody looked. Of what only the base knows, there is at least one each.
pub fn items(holder: u32) -> Vec<(u32, u32)> {
    let least = u32::from(!kinds::has_inventory(holder));
    kinds::contents(holder).into_iter().map(|(item, count)| (item, count.max(least))).collect()
}

unsafe extern "win64" fn form_by_number(number: u32) -> usize {
    address(number)
}

unsafe extern "win64" fn stage_done(quest: usize, stage: u16) -> bool {
    whether(key::IS_STAGE_DONE, number_of(quest), stage.into())
}

unsafe extern "win64" fn sky() -> usize {
    object(key::SKY, 0)
}

unsafe extern "win64" fn random(count: u32) -> u32 {
    below(key::RANDOM, 0, 0, count)
}

/// The spine of somebody, if their model has one.
unsafe extern "win64" fn spine(about: usize, model: usize, _: usize) -> usize {
    let about = number_of(about);
    if number_of(model) != about {
        stop("the spine of somebody else");
    }
    object_if(whether(key::SPINE, about, 0), key::SPINE, about)
}

unsafe extern "win64" fn model(about: usize) -> usize {
    object(key::MODEL, number_of(about))
}

/// The model with flames and flags, if it is there.
unsafe extern "win64" fn inner_model(about: usize) -> usize {
    const SELF: usize = 0x20;
    unsafe extern "win64" fn itself(about: usize) -> usize {
        about
    }
    let about = number_of(about);
    let (model, table) = (object(people::MODEL, about), object(people::MODEL, u32::MAX));
    // SAFETY: the objects have room for both.
    unsafe {
        write(table, SELF, itself as *const c_void);
        write(model, 0, table);
    }
    if whether(people::MODEL, about, 0) { model } else { 0 }
}

unsafe extern "win64" fn model_flags(model: usize) -> usize {
    const FLAGS: usize = 0x18;
    if model == 0 {
        return 0;
    }
    let about = number_of(model);
    let flags = object(key::MODEL_FLAGS, about);
    // SAFETY: the object has room for it.
    unsafe { write(flags, FLAGS, bits(key::MODEL_FLAGS, about, 1)) };
    object_if(whether(key::MODEL_FLAGS, about, 0), key::MODEL_FLAGS, about)
}

/// The package of somebody, with the number of its list of steps.
unsafe extern "win64" fn package_now(about: usize) -> usize {
    const LIST: usize = 0xc0;
    let package = form(key::PACKAGE_NOW, number_of(about), 0, kinds::PACKAGE);
    if package == 0 {
        return 0;
    }
    // SAFETY: the object has room for it.
    unsafe { write(address(package), LIST, below(key::STEPS, package, 0, STEP_LISTS)) };
    address(package)
}

/// Whether something is somebody's. Who asks how says, as the game does, whether what is nobody's counts.
unsafe extern "win64" fn may_take(item: usize, who: usize, by_faction: bool, needs_owner: bool) -> bool {
    if !by_faction {
        stop("the game does not look at factions");
    }
    whether(key::MAY_TAKE, number_of(item), number_of(who) ^ u32::from(needs_owner) << 8)
}

/// Water with a table of functions.
unsafe extern "win64" fn water_of_cell(cell: usize) -> usize {
    const IS_DANGEROUS: usize = 0x100;
    let cell = number_of(cell);
    let (water, table) = (object(key::WATER_OF_CELL, cell), object(key::WATER_OF_CELL, u32::MAX));
    // SAFETY: the objects have room for both.
    unsafe {
        write(table, IS_DANGEROUS, whether_one::<{ key::IS_WATER_DANGEROUS }> as *const c_void);
        write(water, 0, table);
    }
    object_if(whether(key::WATER_OF_CELL, cell, 0), key::WATER_OF_CELL, cell)
}

unsafe extern "win64" fn last_hit(about: usize) -> usize {
    const FLAGS: usize = 0xc4;
    const LIMB: usize = 0xd0;
    let about = number_of(about);
    let hit = object(key::LAST_HIT, about);
    // SAFETY: the object has room for both.
    unsafe {
        write(hit, FLAGS, bits(key::LAST_HIT, about, 1));
        write(hit, LIMB, signed(key::LAST_HIT, about, 2));
    }
    object_if(whether(key::LAST_HIT, about, 0), key::LAST_HIT, about)
}

unsafe extern "win64" fn lost_limbs(extra: usize) -> usize {
    const CAUSE: usize = 0x38;
    let about = number_of(extra);
    let limbs = object(key::LOST_LIMBS, about);
    // SAFETY: the object has room for it.
    unsafe { write(limbs, CAUSE, address(form(key::LOST_LIMBS, about, 0, kinds::WEAPON))) };
    limbs
}

/// A package of a guard more often than others.
unsafe extern "win64" fn interruption(process: usize) -> usize {
    const KIND: usize = 0x24;
    let about = number_of(process);
    let package = object(key::INTERRUPTION, about);
    // SAFETY: the object has room for it.
    unsafe { write(package, KIND, interrupting_kind(about) as u8) };
    object_if(whether(key::INTERRUPTION, about, 0), key::INTERRUPTION, about)
}

pub fn interrupting_kind(about: u32) -> i8 {
    const GUARD: i8 = 14;
    if whether(key::INTERRUPTION, about, 1) { GUARD } else { below(key::INTERRUPTION, about, 2, 20) as i8 }
}

unsafe extern "win64" fn can_be_carried(kind: u8) -> bool {
    whether(key::CAN_BE_CARRIED, kind.into(), 0)
}

unsafe extern "win64" fn place_has_role(place: usize, role: usize, _: u32) -> bool {
    whether(key::PLACE_HAS_ROLE, number_of(place), number_of(role))
}

/// The zone of a place, with its flags.
unsafe extern "win64" fn zone_of_location(place: usize, _: bool) -> usize {
    const FLAGS: usize = 0x32;
    let place = number_of(place);
    let zone = object(key::ZONE_OF_LOCATION, place);
    // SAFETY: the object has room for it.
    unsafe { write(zone, FLAGS, bits(key::ZONE_OF_LOCATION, place, 1) as u8) };
    object_if(whether(key::ZONE_OF_LOCATION, place, 0), key::ZONE_OF_LOCATION, place)
}

/// Whether one place is in another.
pub fn is_inside(place: u32, other: u32) -> bool {
    place == other || below(key::IS_AT, place, other, 3) == 0
}

/// The location of something now, or at the beginning.
pub fn place_of(about: u32, at_first: bool) -> u32 {
    form(if at_first { key::FIRST_LOCATION } else { people::LOCATION }, about, 0, kinds::LOCATION)
}

unsafe extern "win64" fn is_at(place: usize, about: usize, at_first: bool) -> bool {
    let place_now = place_of(number_of(about), at_first);
    place_now != 0 && is_inside(place_now, number_of(place))
}

unsafe extern "win64" fn is_in_alias(quest: usize, alias: u32, handle: *const u32) -> bool {
    // SAFETY: the game passes a handle, which is a number here.
    whether(key::IS_IN_ALIAS, number_of(quest), alias << 8 ^ unsafe { *handle })
}

unsafe extern "win64" fn alias(quest: usize, found: *mut u32, alias: u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = reference(key::ALIAS, number_of(quest), alias) };
    found
}

unsafe extern "win64" fn event(event: usize, what: u32, member: u32, form: usize) -> u32 {
    if event == 0 || what >= 4 { 0 } else { bits(key::EVENT, what << 16 | member, number_of(form)) }
}

unsafe extern "win64" fn part_of_action(scene: usize, action: u32) -> f32 {
    real(key::PART_OF_ACTION, number_of(scene), action)
}

unsafe extern "win64" fn alive(place: usize, role: usize, flag: u32, has_it: bool, _: usize, ignores: bool) -> u32 {
    /// The flag of somebody who is dead. Those who have it not are asked for.
    const DEAD: u32 = 0;
    if flag != DEAD || has_it || !ignores {
        stop("the game counts others than those who live");
    }
    bits(key::ALIVE, number_of(place), number_of(role))
}

unsafe extern "win64" fn relationship(one: usize, other: usize) -> usize {
    const ASSOCIATION: usize = 0x30;
    let (one, other) = (number_of(one), number_of(other));
    let Some(association) = association(one, other) else { return 0 };
    let relationship = object(key::RELATIONSHIP, one << 16 ^ other);
    // SAFETY: the object has room for it.
    unsafe { write(relationship, ASSOCIATION, address(association)) };
    relationship
}

/// Says whether a guard warns about something in a list, in the visitor that the game made for it.
unsafe extern "win64" fn visit_steps(process: usize, _: usize, _: usize, visitor: usize) -> bool {
    const LIST: usize = 0x8;
    const FOUND: usize = 0x10;
    // SAFETY: the visitor has the list and room for the answer.
    unsafe {
        let list: usize = read(visitor, LIST);
        write(visitor, FOUND, whether(key::WARNS, number_of(process), number_of(list)));
    }
    true
}

unsafe extern "win64" fn worth_of_level(level: u32) -> i32 {
    signed(key::WORTH_OF_LEVEL, level, 0)
}

unsafe extern "win64" fn commanded(_: usize) -> usize {
    address(actor(key::COMMANDED, 0, 0))
}

/// The line with which the player last tried to persuade somebody, which has its topic.
unsafe extern "win64" fn persuasion(_: usize) -> usize {
    const TOPIC: usize = 0x20;
    let line = object(key::PERSUASION, 0);
    // SAFETY: the object has room for it.
    unsafe { write(line, TOPIC, object(key::SUCCESS_OF_TOPIC, 0)) };
    object_if(whether(key::PERSUASION, 0, 0), key::PERSUASION, 0)
}

unsafe extern "win64" fn place_of_weapon(about: usize, place: *mut u32, _: usize) -> *mut u32 {
    // SAFETY: the game passes room for a number.
    unsafe { *place = number_of(about) };
    place
}

unsafe extern "win64" fn loaded_ammo(about: usize, place: u32) -> u32 {
    if place != number_of(about) {
        stop("the ammunition of another weapon");
    }
    bits(key::LOADED_AMMO, place, 0)
}

/// A line with a topic, which belongs to a quest.
unsafe extern "win64" fn rumor(_: usize, _: u32, _: u32, _: usize, teller: usize) -> usize {
    const TOPIC: usize = 0x20;
    const QUEST: usize = 0x40;
    let teller = number_of(teller);
    let [line, topic] = [key::RUMOR, key::RUMOR + 1].map(|what| object(what, teller));
    let (has_topic, quest) = rumor_data(teller);
    // SAFETY: the objects have room for these.
    unsafe {
        write(topic, QUEST, address(quest));
        write(line, TOPIC, if has_topic { topic } else { 0 });
    }
    object_if(whether(key::RUMOR, teller, 0), key::RUMOR, teller)
}

/// Whether a rumor has a topic, and the quest of that.
pub fn rumor_data(teller: u32) -> (bool, u32) {
    (below(key::RUMOR, teller, 1, 5) != 0, form(key::RUMOR, teller, 2, kinds::QUEST))
}

unsafe extern "win64" fn refusal(target: usize, actor: usize) -> u32 {
    below(key::REFUSAL, number_of(target), number_of(actor), 9)
}

unsafe extern "win64" fn transmitter(handle: *const u32) -> f32 {
    // SAFETY: the game passes a handle.
    real(key::TRANSMITTER, unsafe { *handle }, 0)
}

unsafe extern "win64" fn carries(who: usize, key: usize, _: u32, _: u32, _: u32, _: *mut i32) -> bool {
    whether(key::CARRIES, number_of(who), number_of(key))
}

unsafe extern "win64" fn robot(found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = actor(key::ROBOT, 0, 0) };
    found
}

/// A lock, with its key and its flags.
unsafe extern "win64" fn lock(about: usize) -> usize {
    const KEY: usize = 0x8;
    const FLAGS: usize = 0x10;
    let about = number_of(about);
    let lock = object(key::LOCK, about);
    // SAFETY: the object has room for both.
    unsafe {
        write(lock, KEY, address(form(key::LOCK_KEY, about, 0, kinds::KEY)));
        write(lock, FLAGS, bits(key::LOCK_FLAGS, about, 0) as u8);
    }
    object_if(has_lock(about), key::LOCK, about)
}

pub fn has_lock(about: u32) -> bool {
    below(key::LOCK, about, 0, 4) != 0
}

unsafe extern "win64" fn projectile_of_weapon(weapon: usize, ammo: usize, _: usize) -> usize {
    if number_of(ammo) == 0 {
        stop("no ammunition");
    }
    address(form(key::PROJECTILE, number_of(weapon), 0, kinds::PROJECTILE))
}

unsafe extern "win64" fn main_effect(spell: usize) -> usize {
    let spell = number_of(spell);
    object_if(below(key::MAIN_EFFECT, spell, 0, 6) != 0, key::MAIN_EFFECT, spell)
}

unsafe extern "win64" fn projectile_of_effect(effect: usize, with_both_hands: bool) -> usize {
    address(projectile_of_spell(number_of(effect), with_both_hands))
}

unsafe extern "win64" fn caster(about: usize, source: u32) -> usize {
    const SPELL: usize = 0x28;
    let about = number_of(about);
    let caster = object(key::CASTER, about << 8 | source);
    // SAFETY: the object has room for it.
    unsafe { write(caster, SPELL, address(form(people::CASTER, about, source, kinds::SPELL))) };
    caster
}

unsafe extern "win64" fn shot_now(_: usize, found: *mut usize) -> bool {
    let Some(shot) = shot() else { return false };
    let object = object(key::SHOT, 1);
    // SAFETY: the object has room for all fields, and the game passes room for a pointer.
    unsafe {
        write(object, 0x4, shot.action);
        write(object, 0x8, shot.target);
        write(object, 0xc, shot.limb);
        write(object, 0x78, address(shot.weapon));
        write(object, 0x88, address(shot.effect));
        write(object, 0xe4, shot.hit);
        write(object, 0x121, shot.bits);
        *found = object;
    }
    true
}

unsafe extern "win64" fn graph_integer(graphs: usize, name: *const usize, found: *mut i32) -> bool {
    let (about, name) = (number_of(graphs - GRAPHS), name_of_text(name));
    // SAFETY: the game passes room for a number.
    unsafe { *found = signed(key::INTEGER_OF_GRAPH, about, name) };
    whether(key::INTEGER_OF_GRAPH, about, name ^ 0x100)
}

unsafe extern "win64" fn graph_number(graphs: usize, name: *const usize, found: *mut f32) -> bool {
    let (about, name) = (number_of(graphs - GRAPHS), name_of_text(name));
    // SAFETY: the game passes room for a number.
    unsafe { *found = real(key::NUMBER_OF_GRAPH, about, name) };
    whether(key::NUMBER_OF_GRAPH, about, name ^ 0x100)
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
        whether_one<HAS_FLAMES | WAS_EATEN | IS_MARKER_VISIBLE | CAN_TRAVEL | WILL_BE_ENABLED | WILL_BE_DISABLED
            | CAN_PRODUCE | IS_ALERT | FACES_UP | IS_LEFT_UP | IS_WAITING | IS_LOCK_BROKEN | IS_OPEN_AT_FIRST
            | OFFERS_SERVICES | HAS_NO_RUMORS | EXPLOSIVE | TRIES_EVENT_CAMERA | IS_ON_LEFT_SIDE | IS_INJURED
            | IS_TURNING | IS_ON_PATH | CHANGED_ITEM | IS_OVERLOADED | IS_STARTING_ACTION | IS_IN_ACTION | IS_WORKSHOP>
        whether_two<SEES | SHOULD_HELP | OWNS_CELL | WEARS_LABELED | HAS_ROLE | IS_IN_SAME_SPACE | HAS_ASSOCIATION
            | IS_SEAT_OCCUPIED | TEMPLATE_KEYWORD>
        whether_number<IS_ACTION_OVER>
        whether_any<IS_RESTING | IS_MENU_OPEN | BUILDS_ROBOT>
        real_one<WORTH_OF_CLOTHES | ACTION_POINTS | HOUR | HEIGHT_OF_USED | WATER_HEIGHT>
        real_two<KEYWORD_VALUE | LOST_PRODUCTION>
        real_for_player<DISTANCE_FOR_BLOW>
        angle_one<BUMP_DIRECTION>
        signed_one<WORTH | KIND_OF_COMMAND>
        small_one<BUMP | DESTRUCTION | CAUSE_OF_DEATH | SUCCESS_OF_TOPIC | SUCCESS_OF_LINE>
        bits_one<COUNT_BUILT>
        bits_for_player<INFAMY | VIOLENT_INFAMY | NONVIOLENT_INFAMY>
        something<MARKER | RUNNING_PACKAGE | COMMAND_PACKAGE | AMMO>
        reference_by<LINK>
        handle_of<HOLDER>
    };
    alike.into_iter().chain(finders()).chain(others()).chain(scripts::stand_ins()).collect()
}

/// Stand-ins for functions that find a form or a number.
fn finders() -> Vec<(usize, *const c_void)> {
    vec![
        (key::ZONE_OF_CELL, form_one::<{ key::ZONE_OF_CELL }, { kinds::ZONE }> as _),
        (key::ZONE_OF_WORLD, form_one::<{ key::ZONE_OF_WORLD }, { kinds::ZONE }> as _),
        (key::WORLDSPACE, form_one::<{ key::WORLDSPACE }, { kinds::WORLDSPACE }> as _),
        (key::CHOSEN_FROM, form_one::<{ key::CHOSEN_FROM }, { kinds::PERSON }> as _),
        (key::VOICE, form_one::<{ key::VOICE }, { kinds::VOICE }> as _),
        (key::OWNER, form_one::<{ key::OWNER }, { kinds::PERSON }> as _),
        (key::OWNER_OF_CELL, form_one::<{ key::OWNER_OF_CELL }, { kinds::PERSON }> as _),
        (key::NEAREST, form_two::<{ key::NEAREST }, { kinds::LOCATION }> as _),
        (key::LINK_OF_EXTRA, reference_by::<{ key::LINK }> as _),
        (key::DAY, below_one::<{ key::DAY }, 7> as _),
        (key::STAGE, below_one::<{ key::STAGE }, 0x1_0000> as _),
        (key::STEP, below_one::<{ key::STEP }, STEPS_IN_LIST> as _),
        (key::HITS_BY_FRIENDS, below_one::<{ key::HITS_BY_FRIENDS }, 9> as _),
        (key::OPENING, below_one::<{ key::OPENING }, 5> as _),
        (key::LANDING, below_one::<{ key::LANDING }, 3> as _),
        (key::WARD, below_one::<{ key::WARD }, 3> as _),
        (key::REGARD, signed_for_player as _),
    ]
}

unsafe extern "win64" fn signed_for_player(_: usize, about: usize) -> i32 {
    signed(key::REGARD, number_of(about), 0)
}

unsafe extern "win64" fn base_of_actor(about: usize) -> usize {
    address(kinds::base_of(number_of(about)))
}

unsafe extern "win64" fn body(about: usize) -> usize {
    const VELOCITY: usize = 0x160;
    let about = number_of(about);
    let body = object(key::BODY, about);
    // SAFETY: the object has room for it.
    unsafe { write(body, VELOCITY, vector(key::BODY, about)) };
    object_if(whether(key::BODY, about, 0), key::BODY, about)
}

/// Stand-ins with a shape of their own.
fn others() -> Vec<(usize, *const c_void)> {
    vec![
        (key::MODEL_FLAGS, model_flags as _),
        (key::BODY, body as _),
        (key::DISTANCE, distance_between as _),
        (key::DISTANCE_SQUARED, distance_squared as _),
        (key::BASE_OF_ACTOR, base_of_actor as _),
        (key::TIME_SPAN, time_span as _),
        (key::PLAYER_SEES, player_sees as _),
        (key::CONTAINER, container as _),
        (key::COUNT_IN_STACKS, count_in_stacks as _),
        (key::SCRATCH_ITEM, scratch_item as _),
        (key::COMPONENTS, components as _),
        (key::COUNT_LABELED, count_labeled as _),
        (key::COUNT_OF_ITEM, count_of_item as _),
        (key::FORM_BY_NUMBER, form_by_number as _),
        (key::IS_STAGE_DONE, stage_done as _),
        (key::SKY, sky as _),
        (key::IS_LISTED, is_listed as _),
        (key::RANDOM, random as _),
        (key::MODEL, model as _),
        (key::SPINE, spine as _),
        (key::PACKAGE_NOW, package_now as _),
        (key::LOCK, lock as _),
        (key::MAY_TAKE, may_take as _),
        (key::WATER_OF_CELL, water_of_cell as _),
        (key::LAST_HIT, last_hit as _),
        (key::LOST_LIMBS, lost_limbs as _),
        (key::INTERRUPTION, interruption as _),
        (key::CAN_BE_CARRIED, can_be_carried as _),
        (key::IS_STACK_WORN, is_stack_worn as _),
        (key::PLACE_HAS_ROLE, place_has_role as _),
        (key::ZONE_OF_LOCATION, zone_of_location as _),
        (key::IS_AT, is_at as _),
        (key::IS_IN_ALIAS, is_in_alias as _),
        (key::ALIAS, alias as _),
        (key::EVENT, event as _),
        (key::PART_OF_ACTION, part_of_action as _),
        (key::ALIVE, alive as _),
        (key::RELATIONSHIP, relationship as _),
        (key::WARNS, visit_steps as _),
        (key::WORTH_OF_LEVEL, worth_of_level as _),
        (key::COMMANDED, commanded as _),
        (key::PERSUASION, persuasion as _),
        (key::PLACE_OF_WEAPON, place_of_weapon as _),
        (key::LOADED_AMMO, loaded_ammo as _),
        (key::RUMOR, rumor as _),
        (key::REFUSAL, refusal as _),
        (key::TRANSMITTER, transmitter as _),
        (key::CARRIES, carries as _),
        (key::ROBOT, robot as _),
        (key::PROJECTILE, projectile_of_weapon as _),
        (key::MAIN_EFFECT, main_effect as _),
        (key::PROJECTILE_OF_EFFECT, projectile_of_effect as _),
        (key::CASTER, caster as _),
        (key::SHOT_NOW, shot_now as _),
        // The lock for reading a list, and the name of a menu.
        (0x1_41b1_0930, nothing as _),
        (0x1_41b1_0bf0, nothing as _),
        (0x1_4204_ca50, nothing as _),
    ]
}

/// The game in the made-up world, with what this test needs of it too.
pub fn made_up_game() -> std::sync::MutexGuard<'static, Game> {
    static ONCE: Once = Once::new();
    let mut game = stage::made_up_game();
    ONCE.call_once(|| {
        for (address, function) in stand_ins() {
            // SAFETY: the functions here have the signatures of those that they stand in for.
            unsafe { game.replace(address, function) };
        }
    });
    game
}

/// Adds methods to a table of functions of the other stage.
fn add_methods(table: usize, methods: &[(usize, *const c_void)]) {
    // SAFETY: the tables are objects with room for that many functions.
    methods.iter().for_each(|&(place, method)| unsafe { write(table, place, method) });
}

/// Writes all that this test needs beyond the fields of the other one. The world was changed there before.
pub fn fill(game: &Game) {
    // SAFETY: everybody has the same table, and so have their movements.
    let (form_table, movement_table) = unsafe { (read(address(1), 0), read(address(1), MOVEMENT)) };
    add_methods(
        form_table,
        &[
            (0x170, is_object as _),
            (0x178, is_reference as _),
            (0x258, something::<{ key::WATER }> as _),
            (0x260, form_one::<{ key::FIRST_LOCATION }, { kinds::LOCATION }> as _),
            (0x270, whether_one::<{ key::IS_TALKING }> as _),
            (0x348, casting_or_first_angle as _),
            (0x350, vector_one::<{ key::FIRST_POSITION }> as _),
            (0x358, below_one::<{ key::DELIVERY }, 5> as _),
            (0x3a8, whether_one::<{ key::IS_POISON }> as _),
            (0x3d8, whether_one::<{ key::NEEDS_BOTH_HANDS }> as _),
            (0x460, inner_model as _),
            (0x468, something::<{ key::HAS_MODEL }> as _),
            (0x638, angle_one::<{ key::HEADING }> as _),
            (0x6f8, whether_one::<{ key::EATS }> as _),
        ],
    );
    add_methods(movement_table, &[(0x48, moving_toward as _), (0xf8, is_sprinting as _)]);
    let mut kinds_to_fill = kinds::OWN.to_vec();
    kinds_to_fill.extend([
        kinds::BOOK,
        kinds::LOCATION,
        kinds::SCENE,
        kinds::QUEST,
        kinds::PERSON,
        kinds::LIST,
        kinds::SPELL,
    ]);
    for number in kinds_to_fill.into_iter().flat_map(facts::forms).chain([kinds::CAPS]) {
        fill_form(number, form_table);
    }
    facts::references().for_each(fill_reference);
    fill_player();
    fill_globals(game);
}

unsafe extern "win64" fn moving_toward(state: usize, found: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the game passes room for a vector.
    unsafe { *found = [1.0, 1.0, angle(key::MOVING_TOWARD, number_of(state - MOVEMENT))] };
    found
}

unsafe extern "win64" fn is_sprinting(state: usize) -> bool {
    whether(key::IS_SPRINTING, number_of(state - MOVEMENT), 0)
}

fn fill_form(number: u32, table: usize) {
    const LIST_FORMS: usize = 0x20;
    const LIST_COUNT: usize = 0x30;
    let (address, kind) = (address(number), facts::kind_of(number));
    let field = |key| bits(key, number, 0);
    // SAFETY: an object has room for all fields of any form.
    unsafe {
        write(address, 0, table);
        write(address, TYPE, kinds::number(kind));
        match kind {
            kinds::GLOBAL => write(address, 0x30, real(key::GLOBAL, number, 0)),
            kinds::PERSON => write(address, 0x70, field(key::PERSON_FLAGS)),
            kinds::CELL => write(address, 0x40, field(key::IS_INTERIOR) as u8),
            kinds::SCENE => write(address, 0x28, field(key::SCENE_FLAGS)),
            kinds::BOOK => write(address, 0x170, field(key::BOOK_FLAGS) as u8),
            kinds::NOTE => write(address, 0x100, field(key::KIND_OF_NOTE) as u8),
            kinds::WEATHER => write(address, 0xa6c, weather_numbers(number)),
            kinds::PROJECTILE => {
                write(address, 0xc0, projectile_flags(number));
                write(address, 0x140, self::address(form(key::PROJECTILE, number, 3, kinds::PROJECTILE)));
            }
            kinds::ARMOR => {
                let parts = object(key::COVERS, u32::MAX);
                write(parts, 0x38, covers as *const c_void);
                write(address, BODY_PARTS, parts);
            }
            kinds::LOCATION => {
                let keywords = object(key::PLACE_HAS_KEYWORD, u32::MAX);
                let has_keyword = whether_part::<{ key::PLACE_HAS_KEYWORD }, PLACE_KEYWORDS>;
                write(keywords, 0x8, has_keyword as *const c_void);
                write(address, PLACE_KEYWORDS, keywords);
                write(address, 0x108, loaded_cells(number));
                write(address, 0x134, u8::from(whether(key::IS_CLEARED, number, 0)));
            }
            kinds::LIST => {
                let (items, listed) = (object(key::LISTED, number), kinds::listed(number));
                listed.iter().enumerate().for_each(|(index, &form)| write(items, index * 8, self::address(form)));
                write(address, LIST_FORMS, items);
                write(address, LIST_COUNT, listed.len() as u32);
            }
            _ => {}
        }
    }
}

/// How many cells of a location are loaded. The game would not mind if there were less than none.
pub fn loaded_cells(place: u32) -> i32 {
    small(key::LOADED_CELLS, place, 0)
}

/// The small numbers of a kind of weather, in the order of its record.
pub fn weather_numbers(weather: u32) -> [u8; 19] {
    std::array::from_fn(|index| bits(key::WEATHER_NUMBERS, weather, index as u32) as u8)
}

unsafe extern "win64" fn covers(part: usize, body_part: u32) -> bool {
    whether(key::COVERS, number_of(part - BODY_PARTS), body_part)
}

fn fill_reference(number: u32) {
    let address = address(number);
    // SAFETY: an object has room for all fields of the player, who has the most.
    unsafe {
        let graphs = object(key::INTEGER_OF_GRAPH, u32::MAX);
        write(graphs, 0x98, graph_number as *const c_void);
        write(graphs, 0xa0, graph_integer as *const c_void);
        write(address, GRAPHS, graphs);
        write(address, 0x10, bits(key::FLAGS, number, 0));
        write(address, 0xb8, self::address(kinds::cell(number)));
        write(address, 0xc0, angles(number));
        write(address, 0xd0, vector(key::POSITION, number));
        write(address, 0xe0, self::address(kinds::base_of(number)));
        write(address, 0xf8, fill_inventory(number));
        write(address, 0x108, bits(key::SCALE, number, 0) as u16);
        write(address, 0x134, stage::other_state(number) | u32::from(whether(key::IS_REANIMATING, number, 0)));
        write(address, 0x2d0, bits(key::IS_IN_WATER, number, 0));
        write(address, 0x378, below(key::CRITICAL_STAGE, number, 0, 4));
        write(address, 0x384, actor(key::KILLER, number, 0));
        write(address, 0x38c, real(key::LINE_SECONDS, number, 0));
        write(address, 0x43c, bits(key::MORE_FLAGS, number, 0));
    }
}

/// How something is turned around each axis.
pub fn angles(number: u32) -> [f32; 3] {
    vector(key::ANGLE, number).map(|angle| angle / 10.0)
}

/// Gives what somebody has, if anybody has looked. Also fills what their base has.
fn fill_inventory(holder: u32) -> usize {
    const ITEMS: usize = 0x58;
    const COUNT: usize = 0x68;
    const LISTED_ITEMS: usize = 0x8;
    const LISTED_COUNT: usize = 0x10;
    let contents = kinds::contents(holder);
    let [inventory, items, listed] = [1, 2, 3].map(|part| object(key::CONTENTS, part << 8 | holder));
    let container = object(key::CONTAINER, holder);
    // SAFETY: the objects have room for these.
    unsafe {
        for (index, &(item, count)) in contents.iter().enumerate() {
            let [stack, entry] = [0, 1].map(|part| object(key::IS_WORN, part << 16 | holder << 8 | index as u32));
            write(stack, STACK_COUNT, count);
            write(items, index * 16, [address(item), stack]);
            write(entry, 0, count);
            write(entry, 8, address(item));
            write(listed, index * 8, entry);
        }
        write(inventory, ITEMS, items);
        write(inventory, COUNT, contents.len() as u32);
        write(container, LISTED_ITEMS, listed);
        write(container, LISTED_COUNT, contents.len() as u32);
    }
    if kinds::has_inventory(holder) { inventory } else { 0 }
}

fn fill_player() {
    let player = address(facts::PLAYER);
    let effect = object(key::MIXED_EFFECT, 0);
    let keywords = object(key::MIXED_EFFECT, u32::MAX);
    let has_keyword = whether_part::<{ key::MIXED_EFFECT }, EFFECT_KEYWORDS>;
    // SAFETY: an object has room for all fields of the player.
    unsafe {
        write(keywords, 0x8, has_keyword as *const c_void);
        write(effect, EFFECT_KEYWORDS, keywords);
        write(player, 0x6c4, reference(key::PLACE_OF_COMMAND, 0, 0));
        write(player, 0xa30, bits(key::DAYS_IN_JAIL, 0, 0));
        write(player, 0xbac, signed(key::STOLEN_SOLD, 0, 0));
        write(player, 0xc10, milliseconds());
        write(player, 0xd18, if whether(key::MIXED_EFFECT, 0, 1) { effect } else { 0 });
        write(player, 0xdff, bits(key::PLAYER_FLAGS, 0, 0) as u8);
        // The clock stands still, so that the time played does not change.
        write(player, 0xe02, 0x20_u8);
    }
}

/// How long the game was played. Sometimes it is a very long time.
pub fn milliseconds() -> u64 {
    let [low, high] = [0, 1].map(|half| u64::from(bits(key::MILLISECONDS, half, 0)));
    // What does not fit into a signed number becomes another one in the original, but nobody plays for so long.
    if whether(key::MILLISECONDS, 2, 0) { (high >> 1) << 32 | low } else { low }
}

/// Writes what the game has only once.
fn fill_globals(game: &Game) {
    const VATS_TIME: usize = 0xc0;
    const CAMERA_STATE: usize = 0x28;
    const WIND: usize = 0x98;
    // SAFETY: the globals hold pointers, numbers and settings, and the objects have room for the fields.
    unsafe {
        let once = |place: usize| {
            let part = object(place, 0);
            *game.global::<usize>(place) = part;
            part
        };
        write(once(key::IS_IN_MENU), 0x1e0, below(key::IS_IN_MENU, 0, 0, 3));
        once(key::CALENDAR);
        once(key::STORYTELLER);
        write(once(key::CAMERA_WATER), 0xb0, u8::from(whether(key::CAMERA_WATER, 0, 0)));
        let wind = object(key::WIND_SPEED, 0);
        write(wind, 0x31c, real(key::WIND_SPEED, 0, 0));
        write(once(key::WORLD), WIND, if below(key::WORLD, 0, 0, 4) == 0 { 0 } else { wind });
        *game.global::<usize>(key::PLAYER_AGAIN) = address(facts::PLAYER);
        *game.global::<f32>(key::FRAME_SECONDS) = real(key::FRAME_SECONDS, 0, 0);
        *game.global::<f32>(key::ACTIVATION_DISTANCE) = real(key::ACTIVATION_DISTANCE, 0, 0);
        *game.global::<bool>(key::TESTS_LEFT_SIDE) = whether(key::TESTS_LEFT_SIDE, 0, 0);
        *game.global::<bool>(key::IS_GORE_DISABLED) = whether(key::IS_GORE_DISABLED, 0, 0);

        let sky = object(key::SKY, 0);
        write(sky, 0x48, address(weather(0)));
        write(sky, 0x50, address(weather(1)));
        write(sky, 0x360, transition());

        write(*game.global::<usize>(people::VATS), VATS_TIME, real(key::VATS_SECONDS, 0, 0));
        let state = object(key::DIALOGUE_SECONDS, 0);
        write(state, 0x10, 1000_u32);
        write(state, 0x20, if dialogue_seconds().is_some() { DIALOGUE } else { 1 });
        write(state, 0x1c0, real(key::DIALOGUE_SECONDS, 0, 0));
        write(*game.global::<usize>(people::CAMERA), CAMERA_STATE, state);

        for list in 0..STEP_LISTS {
            let numbers = object(key::STEPS, list);
            steps(list).iter().enumerate().for_each(|(index, &step)| write(numbers, index * 4, step));
            *game.global::<usize>(key::STEPS + list as usize * 8) = numbers;
        }

        *game.thread_local::<usize>(key::EVENT_OF_SCOPE) =
            if whether(key::EVENT, 0, 0) { object(key::EVENT, 1) } else { 0 };
        *game.thread_local::<bool>(key::IS_ESTIMATING) = whether(key::IS_ESTIMATING, 0, 0);
        let action = object(key::ACTION, 0);
        write(action, 0x24, bits(key::ACTION, 1, 0));
        *game.thread_local::<usize>(key::ACTION_NOW) = if whether(key::ACTION, 0, 0) { action } else { 0 };
    }
    scripts::fill(game);
}

/// The weather now, and the one before.
pub fn weather(which: u32) -> u32 {
    form(key::SKY, which, 0, kinds::WEATHER)
}

/// How much of the weather is there. 0, 1 and the moments when rain begins or ends are more frequent than others.
pub fn transition() -> f32 {
    let near = |which: u32, number: usize| {
        let weather = weather(which);
        f32::from(weather_numbers(weather)[number]) / 255.0 * 0.9995
    };
    match below(key::TRANSITION, 0, 0, 8) {
        0 => 0.0,
        1 => 1.0,
        2 => near(0, 6),
        3 => near(1, 7) + 0.001,
        _ => below(key::TRANSITION, 1, 0, 1024) as f32 / 1024.0,
    }
}

/// The template that the game looks at, if it does.
pub fn has_template() -> bool {
    whether(key::TEMPLATE, 0, 0)
}

/// What a function is asked, as it is in the memory of the game.
#[derive(Clone, Copy, Debug)]
pub struct StageQuestion {
    pub subject: u32,
    pub quest: u32,
    pub parameters: [usize; 2],
}

/// Asks the game's function at this address, as if it was never asked before.
pub fn ask(game: &Game, function: usize, question: StageQuestion) -> Option<f32> {
    /// For whom the game keeps what they are one of, and their voice.
    const KEPT: [usize; 2] = [0x1_459d_9d00, 0x1_459d_9d10];
    for place in KEPT {
        // SAFETY: both are pointers that the functions only compare.
        unsafe { *game.global::<usize>(place) = 1 };
    }
    ask_again(game, function, question)
}

/// Asks the game's function at this address.
pub fn ask_again(game: &Game, function: usize, question: StageQuestion) -> Option<f32> {
    /// What the question has besides its subject.
    const QUEST: usize = 2;
    const TEMPLATE: usize = 6;
    const OTHER_FORMS: usize = 7;
    type Condition = unsafe extern "win64" fn(*const [usize; 16], usize, usize, *mut f32) -> bool;

    let mut about = [0; 16];
    about[0] = address(question.subject);
    about[QUEST] = address(question.quest);
    let template = object(key::TEMPLATE, 1);
    // SAFETY: the object has room for it.
    unsafe { write(template, 0x34, u8::from(whether(key::TEMPLATE, 1, 0))) };
    about[TEMPLATE] = if has_template() { template } else { 0 };
    for (place, &form) in about[OTHER_FORMS..].iter_mut().zip(&kinds::damage_types()) {
        *place = address(form);
    }
    let [first, second] = question.parameters;
    // The game sets this before it asks. Some functions leave it so.
    let mut answer = 0.0;
    // SAFETY: the signature of all functions for conditions. Everything that they look at is made up here.
    let has_answer = unsafe { game.function::<Condition>(function)(&about, first, second, &mut answer) };
    has_answer.then_some(answer)
}

/// The number of something that somebody does now, as far as the game looks at it.
pub fn busy(number: u32) -> Option<u32> {
    // SAFETY: an actor has it there.
    (unsafe { read::<usize>(address(number), PROCESS) } != 0).then_some(number)
}
