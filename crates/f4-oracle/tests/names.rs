//! `f4_core::name` and `f4_core::text` against the game.

use std::{collections::HashMap, ffi::CString, sync::Mutex};

use f4_core::{
    name::Name,
    text::{is_whitespace, trim, trim_end},
};
use f4_oracle::game::{self, Game, game};
use proptest::prelude::*;

/// The game's entry for a name, which it keeps as nothing lets go of it.
fn name_in_game(game: &Game, text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut entry = 0;
    // SAFETY: the signature of the constructor of `BSFixedString`, which is one pointer.
    unsafe { game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x141b41d40)(&mut entry, text.as_ptr()) };
    entry
}

fn spelling_in_game(game: &Game, entry: usize) -> String {
    // SAFETY: the signature of `BSFixedString::QString`; the entry is one that the game gave.
    unsafe { game::text(game.function::<unsafe extern "win64" fn(&usize) -> *const u8>(0x141b41fe0)(&entry)) }
}

proptest! {
    /// Few different letters, so that names often differ in case alone. The first words keep them
    /// apart from names that the game makes when it starts.
    #[test]
    #[ignore = "needs the game's executable"]
    fn names_match(names in prop::collection::vec("[abAB_\u{e0}\u{c0}]{0,4}", 1..40)) {
        let game = game();
        let mut entries: HashMap<Name, usize> = HashMap::new();
        let mut spellings: HashMap<usize, Name> = HashMap::new();
        for text in names {
            let text = format!("only in this test {text}");
            let name = Name::new(&text);
            let entry = name_in_game(&game, &text);
            prop_assert_eq!(*entries.entry(name).or_insert(entry), entry);
            prop_assert_eq!(*spellings.entry(entry).or_insert(name), name);
            prop_assert_eq!(&*name, spelling_in_game(&game, entry));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn trimming_matches(text in "[ \t\r\n\u{b}\u{c}ab]{0,12}") {
        let game = game();
        let c_text = CString::new(text.clone()).unwrap();
        let (mut start, mut end) = (0usize, 0usize);
        // SAFETY: the signatures of the functions of `BSStringUtilities`. Two of them write to the
        // text, so each gets its own.
        unsafe {
            type Change = unsafe extern "win64" fn(*mut u8) -> *const u8;
            let mut own = c_text.clone().into_bytes_with_nul();
            prop_assert_eq!(trim_end(&text), game::text(game.function::<Change>(0x141b13c20)(own.as_mut_ptr())));
            let mut own = c_text.clone().into_bytes_with_nul();
            prop_assert_eq!(trim(&text), game::text(game.function::<Change>(0x141b13c80)(own.as_mut_ptr())));

            let is_blank: unsafe extern "win64" fn(*const i8) -> bool = game.function(0x141b13b80);
            prop_assert_eq!(trim(&text).is_empty(), is_blank(c_text.as_ptr()));

            let bounds: unsafe extern "win64" fn(*const i8, &mut usize, &mut usize) -> bool = game.function(0x141b13cf0);
            let found = bounds(c_text.as_ptr(), &mut start, &mut end);
            prop_assert_eq!(trim(&text), if found { &text[start..=end] } else { "" });
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn white_space_matches() {
    let game = game();
    // SAFETY: the signature of `BSStringUtilities::IsWhitespace`.
    let original: unsafe extern "win64" fn(u8) -> bool = unsafe { game.function(0x141b13b50) };
    for letter in 0..=127 {
        // SAFETY: as above.
        assert_eq!(is_whitespace(char::from(letter)), unsafe { original(letter) }, "{letter}");
    }
}

/// What `BSStringPool::Iterate` gives.
static NAMES_IN_GAME: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// # Safety
///
/// It needs a text.
unsafe extern "win64" fn take_name(_: usize, _bucket: u32, text: *const u8) {
    // SAFETY: the game gives a text.
    NAMES_IN_GAME.lock().unwrap().push(unsafe { game::text(text) });
}

extern "win64" fn leave_name() {}

#[test]
#[ignore = "needs the game's executable"]
fn all_names_are_listed() {
    const LIST: usize = 0x1_41b4_1a90;
    let game = game();
    let texts = ["Listed one", "listed TWO", "LISTED one", "Listed three"];
    for text in texts {
        Name::new(text);
        name_in_game(&game, text);
    }
    // For wide texts, for narrow ones, and what ends it.
    let functions =
        [leave_name as *const () as usize, take_name as *const () as usize, leave_name as *const () as usize];
    let listener = functions.as_ptr();
    // SAFETY: the signature of `Iterate`. An object begins with the address of its functions.
    unsafe { game.function::<unsafe extern "win64" fn(*const *const usize)>(LIST)(&raw const listener) };
    let is_ours = |name: &str| name.to_ascii_lowercase().starts_with("listed ");
    let mut theirs: Vec<_> = NAMES_IN_GAME.lock().unwrap().drain(..).filter(|name| is_ours(name)).collect();
    theirs.sort_unstable();
    let ours: Vec<_> = Name::all().into_iter().filter(|name| is_ours(name)).map(|name| name.to_string()).collect();
    assert_eq!(ours, theirs);
    assert_eq!(ours, ["Listed one", "Listed three", "listed TWO"]);
}
