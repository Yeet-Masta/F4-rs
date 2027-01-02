//! `f4_ui::pipboy` against the game's own Pip-Boy, for quests, settlements, stations and statistics.
//!
//! What these pages ask of the rest of the game is made up, and answered the same for both. Scaleform is replaced with a
//! list of values, which comes from the tests of cards for items.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_oracle::game::{Game, game};

mod engine;
mod log;
mod movies;
mod quests;
mod radio;
mod trees;
mod workshops;

#[expect(dead_code, reason = "the tests of cards use more of it")]
#[path = "../item_cards/values.rs"]
mod values;

/// An object of the game.
type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {{
        let game: &f4_oracle::game::Game = $game;
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own or
        // have what the function reads.
        unsafe { game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    }};
}
use call;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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

/// Text that ends with a zero, which is never freed.
fn leaked_text(text: &str) -> Address {
    let bytes: Vec<u8> = text.bytes().chain([0]).collect();
    bytes.leak().as_ptr().expose_provenance()
}

/// Makes a reference with this number, which has nothing else, and gives the handle that the game has for it.
fn make_reference(game: &Game, id: u32) -> (Address, u32) {
    const ID: usize = 0x14;
    const COUNT: usize = 0x28;
    static IS_PREPARED: OnceLock<()> = OnceLock::new();
    IS_PREPARED.get_or_init(|| {
        // The list of handles, which the game only prepares when it starts.
        call!(game, 0x1_40d4_d320, fn());
    });
    let reference = zeros(0x200);
    write(reference, ID, id);
    // The test holds it, so the game never lets it go.
    write(reference, COUNT, 1_u32);
    let mut handle = 0_u32;
    call!(game, 0x1_4000_a8a0, fn(&mut u32, Address) -> Address, &mut handle, reference);
    assert_ne!(handle, 0);
    (reference, handle)
}

extern "win64" fn nothing() -> usize {
    0
}

/// Runs a test with the game, which has these functions in the place of its own, and the values of a movie.
fn with_game(functions: &[(usize, *const c_void)], test: impl FnOnce(&Game)) {
    fn replace(game: &mut Game, rest: &[(usize, *const c_void)], test: Box<dyn FnOnce(&Game) + '_>) {
        let Some(((address, function), rest)) = rest.split_first() else { return test(game) };
        let game: *mut Game = game;
        // SAFETY: the signatures fit, or nothing is read of them. Only the start of other functions is replaced meanwhile,
        // through the same game, which nobody else has.
        unsafe { (*game).with_replaced(*address, *function, |_| replace(&mut *game, rest, test)) }
    }
    let mut game = game();
    values::replace_scaleform(&mut game);
    replace(&mut game, &[functions, &trees::replacements()].concat(), Box::new(test));
}

/// How many series of a test there are: these, or twenty times as many if `F4_ALL_PAGES` is set.
fn series(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_PAGES").is_some() { usual * 20 } else { usual }
}
