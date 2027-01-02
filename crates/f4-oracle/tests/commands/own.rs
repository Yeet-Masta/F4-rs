//! The game's side of what commands ask that no condition asks: functions that stand in for its own, and fields.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, c_char, c_void},
};

use f4_formats::plugin::Tag;
use f4_oracle::game::Game;

use super::{
    keys as key,
    knowledge::{CHALLENGES, animations, objective, pressed_button},
};
use crate::conditions_people::{
    facts::{self, actor, below, bits, forms, is_actor, reference, whether},
    stage::{address, base_of},
};

/// Where everything that the stage makes has its number.
const NUMBER: usize = 0x14;

/// The type of forms that change the picture, in the made-up world.
pub const MODIFIER: u8 = 0xd0;

/// What the game calls animations, by the numbers that one types.
const ANIMATIONS: [&CStr; 3] = [c"Idle", c"DynamicIdle", c"SpecialIdle"];

thread_local! {
    /// Objects by what they are and their number. They are never freed.
    static OBJECTS: RefCell<HashMap<(usize, u32), usize>> = RefCell::default();
}

/// An object for these, which has room for anything that is looked at here.
fn object(what: usize, number: u32) -> usize {
    OBJECTS.with_borrow_mut(|objects| {
        *objects.entry((what, number)).or_insert_with(|| {
            let address = Box::leak(Box::new([0_u64; 0x80])).as_mut_ptr().expose_provenance();
            // SAFETY: the place is in the new object.
            unsafe { write(address, NUMBER, number) };
            address
        })
    })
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

/// The number of an object, or 0 for none.
fn number_of(address: usize) -> u32 {
    // SAFETY: all objects of the made-up world have their number there.
    if address == 0 { 0 } else { unsafe { read(address, NUMBER) } }
}

/// The type of what a reference is one of, by the game's own table. Types that only the made-up world has are in none.
pub fn type_of_base(number: u32) -> Option<Tag> {
    const NAMES: usize = 0x1_436d_67d8;
    const SIZE: usize = 0x18;
    const COUNT: usize = 0x9f;
    let kind = usize::from(facts::kind_of(base_of(number)));
    // SAFETY: the table has a pointer to four letters for each type.
    (kind < COUNT).then(|| unsafe { Tag(*read::<*const [u8; 4]>(NAMES, kind * SIZE)) })
}

/// The other reference that a key names for the one at an address.
unsafe extern "win64" fn reference_of<const KEY: usize>(about: usize) -> usize {
    address(reference(KEY, number_of(about), 0))
}

/// The same as a handle, which is a number in the made-up world.
unsafe extern "win64" fn handle_of<const KEY: usize>(about: usize, found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = reference(KEY, number_of(about), 0) };
    found
}

unsafe extern "win64" fn linked(about: usize, label: usize) -> usize {
    address(reference(key::LINK, number_of(about), number_of(label)))
}

unsafe extern "win64" fn owner(extra: usize) -> usize {
    address(actor(key::OWNER, number_of(extra), 0))
}

unsafe extern "win64" fn has_owner(extra: usize) -> bool {
    whether(key::HAS_OWNER, number_of(extra), 0)
}

unsafe extern "win64" fn level(about: usize) -> u16 {
    below(key::LEVEL, number_of(about), 0, 60) as u16
}

unsafe extern "win64" fn is_crime_known(
    _: usize,
    victim: usize,
    criminal: usize,
    witness: usize,
    crime: u32,
    _: usize,
    _: u32,
) -> bool {
    super::knowledge::is_crime_known(crime, [victim, criminal, witness].map(number_of))
}

unsafe extern "win64" fn liking(faction: usize, other: usize) -> i32 {
    below(key::LIKING, number_of(faction), number_of(other), 100) as i32 - 50
}

unsafe extern "win64" fn bribe(about: usize) -> u32 {
    below(key::BRIBE, number_of(about), 0, 500)
}

unsafe extern "win64" fn find_objective(quest: usize, number: u32) -> usize {
    const STATE: usize = 0x1f;
    let Some(state) = objective(number_of(quest), number) else { return 0 };
    let found = object(key::OBJECTIVE, number);
    // SAFETY: the object has room for it.
    unsafe { write(found, STATE, state) };
    found
}

/// Somebody, if what the game looks at is one. The game only casts to actors here.
unsafe extern "win64" fn cast(about: usize) -> usize {
    if is_actor(number_of(about)) { about } else { 0 }
}

unsafe extern "win64" fn itself(about: usize) -> usize {
    about
}

unsafe extern "win64" fn nothing() -> usize {
    0
}

unsafe extern "win64" fn no_name(_: usize) -> *const c_char {
    c"".as_ptr()
}

/// What plays the animations of a model, which has the number of its reference.
unsafe extern "win64" fn player_of_animations(model: usize) -> usize {
    const SEQUENCES: usize = 0x50;
    const COUNT: usize = 0x5a;
    let about = number_of(model);
    let Some(states) = animations(about) else { return 0 };
    let (player, list) = (object(key::ANIMATIONS, about), object(key::ANIMATIONS, 0x1000 | about));
    // SAFETY: the objects have room for these.
    unsafe {
        for (place, &state) in states.iter().enumerate() {
            write(list, place * 8, animation(about, place, state));
        }
        write(player, SEQUENCES, list);
        write(player, COUNT, states.len() as u16);
    }
    player
}

/// An animation in a state.
fn animation(about: u32, place: usize, state: u32) -> usize {
    const STATE: usize = 0x68;
    let animation = object(key::ANIMATION_BY_NAME, about << 8 | place as u32);
    // SAFETY: the object has room for it.
    unsafe { write(animation, STATE, state) };
    animation
}

unsafe extern "win64" fn animation_by_name(player: usize, name: *const usize) -> usize {
    /// Where the letters of a shared text begin.
    const LETTERS: usize = 0x18;
    // SAFETY: the game passes one of its shared texts.
    let name = unsafe { CStr::from_ptr((*name + LETTERS) as *const c_char) };
    let about = number_of(player);
    let place = ANIMATIONS.iter().position(|known| known.to_bytes().eq_ignore_ascii_case(name.to_bytes()));
    let states = animations(about).unwrap_or_default();
    place.map_or(0, |place| animation(about, place, states[place]))
}

/// What changes the picture has the form for it in an object that it gives.
unsafe extern "win64" fn form_of_change(change: usize) -> usize {
    change
}

/// Puts the functions here in the place of the game's. Those of the other stage are there already.
pub fn prepare(game: &mut Game) {
    let functions: [(usize, *const c_void); 16] = [
        (key::LINK, linked as _),
        (key::USER, reference_of::<{ key::USER }> as _),
        (key::ENABLE_PARENT, handle_of::<{ key::ENABLE_PARENT }> as _),
        (key::PACKAGE_TARGET, handle_of::<{ key::PACKAGE_TARGET }> as _),
        (key::OWNER, owner as _),
        (key::HAS_OWNER, has_owner as _),
        (key::LEVEL, level as _),
        (key::CRIME, is_crime_known as _),
        (key::LIKING, liking as _),
        (key::BRIBE, bribe as _),
        (key::OBJECTIVE, find_objective as _),
        (key::ANIMATIONS, player_of_animations as _),
        (key::ANIMATION_BY_NAME, animation_by_name as _),
        (key::CAST, cast as _),
        (key::NAME_OF_BASE, no_name as _),
        // The name of a form, for lines that the console prints.
        (0x1_4015_99b0, no_name as _),
    ];
    for (address, function) in functions {
        // SAFETY: the functions here have the signatures of those that they stand in for.
        unsafe { game.replace(address, function) };
    }
}

/// Writes the fields that only commands look at. The world was changed by the other stage before.
pub fn fill(game: &Game) {
    const LENGTH_OF_NAME: usize = 0x1c8;
    const AS_NODE: usize = 0x20;
    /// Where the world has what changes the picture: a list whose first item stands in it.
    const WORLD: usize = 0x1_45aa_4288;
    const CHANGES: usize = 0xa0;
    const FORM_OF_CHANGE: usize = 0x158;
    const PRESSED: usize = 0x1_436f_0bc9;
    const ASKER: usize = 0x1_459d_9f40;
    /// What has a table of functions, and what is that.
    const TABLE: usize = 2;
    const CHANGE: usize = 3;

    /// The settings for the four challenges, each with its value behind its table of functions.
    const CHALLENGES_OF_GAME: usize = 0x1_436d_2928;
    const VALUE: usize = 0x8;

    // SAFETY: the objects have room for all of this, and the globals have these types.
    unsafe {
        let settings: [usize; 4] = *game.global(CHALLENGES_OF_GAME);
        settings.into_iter().zip(CHALLENGES).for_each(|(setting, value)| write(setting, VALUE, value));
        let table: usize = read(address(1), 0);
        write(table, LENGTH_OF_NAME, nothing as *const c_void);
        write(table, AS_NODE, itself as *const c_void);
        for number in facts::references() {
            let state: u32 = read(address(number), key::STATE);
            write(address(number), key::STATE, state & !(3 << 29) | bits(key::STATE, number, 77) & 3 << 29);
        }
        let player = address(facts::PLAYER);
        let seconds = below(key::SECONDS_OF_SLEEP, 0, 0, 9) * 3600 + below(key::SECONDS_OF_SLEEP, 1, 0, 3);
        write(player, key::SECONDS_OF_SLEEP, seconds);

        let methods = object(TABLE, 0);
        write(methods, FORM_OF_CHANGE - 0x100, form_of_change as *const c_void);
        let world = object(TABLE, 1);
        let mut item = world + CHANGES;
        // An item without anything comes first.
        write(item, 0, 0_usize);
        for modifier in forms(MODIFIER).filter(|&modifier| whether(key::MODIFIER, modifier, 0)) {
            let (change, next) = (object(CHANGE, modifier), object(CHANGE, modifier << 8));
            write(change, 0, methods - 0x100);
            write(change, 8, 100_u32);
            write(change, key::MODIFIER, address(modifier));
            write(next, 0, change);
            write(item, 8, next);
            item = next;
        }
        write(item, 8, 0_usize);
        *game.global::<usize>(WORLD) = world;

        let (asker, button) = pressed_button().map_or((0, -1), |(asker, button)| (asker, button as i8));
        *game.global::<i8>(PRESSED) = button;
        *game.global::<u32>(ASKER) = asker;
    }
}

/// Does something while the model of each thing is the thing itself, and so has its number. Questions of conditions have
/// other models.
pub fn with_own_models<R>(action: impl FnOnce() -> R) -> R {
    const MODEL: usize = 0x460;
    // SAFETY: all things have one table, and only this thread uses it.
    unsafe {
        let table: usize = read(address(1), 0);
        let model: usize = read(table, MODEL);
        write(table, MODEL, itself as *const c_void);
        let result = action();
        write(table, MODEL, model);
        result
    }
}
