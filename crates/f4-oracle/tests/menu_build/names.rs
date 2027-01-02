//! Names that forms have here, by number. Some have none, and some have the same.

use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char},
    sync::Mutex,
};

use f4_forms::FormId;

use crate::{
    border::{Address, call, get, lock},
    settlement::mix,
};

static TITLES: Mutex<Option<HashMap<u32, CString>>> = Mutex::new(None);

/// The name of a form.
pub fn title(id: FormId) -> &'static str {
    const WORDS: [&str; 8] = ["Wall", "wall", "", "Roof", "Ünïcode", "", "Chair", "Small Chair"];
    let mut titles = lock(&TITLES);
    let title = titles.get_or_insert_default().entry(id.0).or_insert_with(|| {
        let number = mix(id.0, 1);
        let word = WORDS[number as usize % WORDS.len()];
        let title = if word.is_empty() { String::new() } else { format!("{word} {}", number / 7 % 50) };
        CString::new(title).unwrap()
    });
    // SAFETY: nothing ever takes a title out of the map or changes it, and moving a `CString` leaves its text in place.
    unsafe { CStr::from_ptr(title.as_ptr()) }.to_str().unwrap()
}

/// `TESFullName::GetFullName`
pub extern "win64" fn title_in_game(form: Address) -> *const c_char {
    title(FormId(get(form, 0x14))).as_ptr().cast()
}

/// Gives a perk of the game its name, which the menu takes from there.
pub fn name_perk(perk: Address, id: FormId) {
    const NAME: usize = 0x28;
    /// Gives a `BSFixedStringCS` another text.
    const ASSIGN: usize = 0x1_41b4_27f0;
    call!(ASSIGN, (Address, *const c_char) -> Address, perk + NAME, title(id).as_ptr().cast());
}
