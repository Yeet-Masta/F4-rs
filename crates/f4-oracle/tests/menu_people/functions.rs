//! The functions that the game gives a movie, with the numbers by which its menu knows them.

use std::{
    ffi::{CStr, c_char},
    sync::Mutex,
};

use f4_oracle::game::Game;

use super::{Address, locked, stand_ins::with_stand_ins, zeros};

static FUNCTIONS: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());

/// `SWFToCodeFunctionHandler::MapCodeMethodToASFunction`
unsafe extern "win64" fn note_function(_: Address, name: *const c_char, number: u64) {
    // SAFETY: the game gives a name.
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
    locked(&FUNCTIONS).push((name.to_owned(), number as usize));
}

/// Asks the game for the functions of a menu, whose `MapCodeObjectFunctions` is at an address.
pub fn functions_of(game: &mut Game, address: usize) -> Vec<(String, usize)> {
    locked(&FUNCTIONS).clear();
    with_stand_ins(game, &[(0x1_4211_0390, note_function as _)], |game| {
        // SAFETY: the signature of the original, which only hands itself on.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(address)(zeros(0x440)) };
    });
    std::mem::take(&mut locked(&FUNCTIONS))
}
