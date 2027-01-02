//! `f4_ui::menus::{workbench, cooking, power_armor}` against the game's own menus. Both have a movie of the same file,
//! which runs in the game's player.

mod armor;
mod border;
mod confirm;
mod cooking;
mod engine;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod flash;
#[path = "../menu_people/functions.rs"]
mod functions;
mod loaded;
#[path = "../menu_people/movies.rs"]
mod movies;
mod pair;
#[path = "../item_cards/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod room;
mod sources;
#[path = "../menu_people/stand_ins.rs"]
mod stand_ins;

use std::{
    ffi::{CStr, CString, c_char},
    ops::Range,
    sync::{Mutex, MutexGuard, PoisonError},
};

/// What the tests of `item_cards` put in the place of other parts of the game, and these tests do not.
mod values {
    use f4_oracle::game::Game;

    pub fn replace_scaleform(_: &mut Game) {}
}
mod moves {
    use f4_oracle::game::Game;

    pub fn prepare(_: &mut Game, _: &super::loaded::Loaded) {}
}
mod menus {
    pub use super::border::prepare;
}
mod lists {
    use std::ffi::c_void;

    pub fn replacements() -> impl Iterator<Item = (usize, *const c_void)> {
        std::iter::empty()
    }
}

/// An object of the game.
type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own or
        // have what the function reads.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
use call;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Which situations a test makes up, a few at a time: as many as usual, or twenty times as many if `F4_ALL_BENCHES` is set.
/// They begin with the number in `F4_FROM`.
fn rounds(usual: u32, at_once: u32) -> impl Iterator<Item = Range<u32>> {
    let count = if std::env::var_os("F4_ALL_BENCHES").is_some() { usual * 20 } else { usual };
    let first = first_round();
    (first..first + count).step_by(at_once as usize).map(move |start| start..start + at_once)
}

/// Where a test begins. Only from the beginning, it surely sees all kinds of things happen.
fn first_round() -> u32 {
    std::env::var("F4_FROM").map_or(0, |from| from.parse().unwrap())
}

/// Writes into an object of the game.
fn write<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { f4_oracle::records::GameForm { address: object }.get(offset) }
}

/// An object full of zeros, which is never freed.
fn zeros(size: usize) -> Address {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// A text for the game that is never freed.
fn c_text(text: &str) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

/// A text of the game.
fn text_at(text: *const c_char) -> String {
    // SAFETY: the game gives texts that end with a zero byte.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

/// What happened in the game, in its order.
static THEIRS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(text: impl Into<String>) {
    locked(&THEIRS).push(text.into());
}
