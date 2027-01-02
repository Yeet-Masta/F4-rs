//! How magic looks, against the game.

#[path = "magic_looks/leads.rs"]
mod leads;
#[path = "magic_looks/others.rs"]
mod others;
#[path = "magic_looks/places.rs"]
mod places;
#[path = "magic_looks/saves.rs"]
mod saves;
#[path = "magic_looks/steps.rs"]
mod steps;

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{Mutex, MutexGuard},
};

use f4_oracle::{game::Game, shading::Memory};

/// Lets the game call our functions instead of its own. All tests here share them, so each stands for one function of
/// the game in the same way for all.
///
/// # Safety
///
/// As for [`Game::replace`].
unsafe fn replace_all(game: &mut Game, functions: &[(usize, *const c_void)]) {
    for &(address, function) in functions {
        // SAFETY: the caller vouches for it.
        unsafe { game.replace(address, function) };
    }
}

/// Stands for functions whose work is not there, and whose answer nothing uses or is 0.
unsafe extern "win64" fn nothing() -> usize {
    0
}

/// Somebody or something of the game, as far as effects ask them: `TESObjectREFR`, and `Actor` by its kind of form.
/// The answers of its functions are behind what the class has.
struct Person(Box<Memory>);

impl Person {
    const KIND: usize = 0x1a;
    const PLACE: usize = 0xd0;
    const BASE: usize = 0xe0;
    const MODEL: usize = 0x2000;
    const IS_THIRD_PERSON: usize = 0x2008;
    const IS_DEAD: usize = 0x200c;
    /// The kind of form of an actor in the world.
    const ACTOR: u8 = 0x41;

    fn new() -> Self {
        let mut functions = vec![nothing as *const () as usize; 0x200];
        functions[0x458 / 8] = Self::model as *const () as usize;
        functions[0x460 / 8] = Self::model as *const () as usize;
        functions[0x470 / 8] = Self::is_third_person as *const () as usize;
        functions[0x600 / 8] = Self::is_dead as *const () as usize;
        let mut person = Memory::new();
        person.set(0, Box::leak(functions.into_boxed_slice()).as_ptr());
        // Something else has it as well, so that it is never deleted.
        person.set(0x28, 1u32);
        person.set(0x20, person.get::<usize>(0));
        Self(person)
    }

    unsafe extern "win64" fn model(person: usize) -> usize {
        at(person, Self::MODEL)
    }

    unsafe extern "win64" fn is_third_person(person: usize) -> bool {
        at(person, Self::IS_THIRD_PERSON)
    }

    unsafe extern "win64" fn is_dead(person: usize) -> bool {
        at(person, Self::IS_DEAD)
    }
}

/// Those whom the game finds by a handle, which is their place here and one more.
static PEOPLE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Stands for finding somebody by their handle.
unsafe extern "win64" fn find_person(handle: *const u32, result: *mut usize) -> usize {
    // SAFETY: the game gives the handle and a place for the person, who has the number of users here.
    unsafe {
        let place = (*handle as usize).wrapping_sub(1);
        let person = PEOPLE.lock().unwrap().get(place).copied().unwrap_or(0);
        *result = person;
        if person != 0 {
            *((person + 0x28) as *mut u32) += 1;
        }
    }
    result as usize
}

/// Stands for making a handle.
unsafe extern "win64" fn handle_of(result: *mut u32, person: usize) -> *mut u32 {
    let place = PEOPLE.lock().unwrap().iter().position(|&other| other == person);
    // SAFETY: the game gives a place for it.
    unsafe { *result = place.map_or(0, |place| place as u32 + 1) };
    result
}

/// The forms that the game finds by their number.
static FORMS: Mutex<BTreeMap<u32, usize>> = Mutex::new(BTreeMap::new());

/// Stands for `TESForm::GetFormByNumericID`.
unsafe extern "win64" fn form_with_number(number: u32) -> usize {
    FORMS.lock().unwrap().get(&number).copied().unwrap_or(0)
}

/// The game, whose handles and numbers of forms are ours.
fn game() -> MutexGuard<'static, Game> {
    let mut game = f4_oracle::game::game();
    let functions: [(usize, *const c_void); 6] = [
        (0x1_4000_ab60, find_person as _),
        (0x1_4000_ac90, find_person as _),
        (0x1_4002_3870, find_person as _),
        (0x1_4000_a8a0, handle_of as _),
        (0x1_4015_2c90, form_with_number as _),
        // `TESForm::AddCompileIndex`: numbers of the first plugin are those of the running game.
        (0x1_4015_49f0, nothing as _),
    ];
    // SAFETY: these have the signatures of the functions that they stand for, or arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    game
}

/// A field of an object of the game.
fn at<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the tests only ask for fields that the class has.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}
