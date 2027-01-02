//! `f4_ui::pipboy` against the game's own Pip-Boy, for what it shows of the player.
//!
//! The game reads the owner's plugins, and has things and effects from them. Everything else about the player is made up
//! in [`person`], for both. Scaleform is replaced with a list of values, as in the tests of cards for items, from which the
//! files for that and for the player's things are taken.

use std::sync::{Mutex, MutexGuard, PoisonError};

mod care;
mod news;
mod perks;
mod person;
mod strength;
mod trees;

#[expect(dead_code, reason = "the tests of cards use more of it")]
#[path = "../item_cards/loaded.rs"]
mod loaded;
#[expect(dead_code, reason = "the tests of cards use more of it")]
#[path = "../item_cards/player.rs"]
mod player;
#[expect(dead_code, reason = "the tests of cards use more of it")]
#[path = "../item_cards/values.rs"]
mod values;

/// What `player` wants of other tests of cards, which are not here.
mod lists {
    use std::ffi::c_void;

    pub fn replacements() -> [(usize, *const c_void); 0] {
        []
    }
}

/// See [`lists`].
mod moves {
    use f4_oracle::game::Game;

    pub fn prepare(_: &mut Game, _: &super::loaded::Loaded) {}
}

/// See [`lists`].
mod menus {
    use f4_oracle::game::Game;

    pub fn prepare(_: &mut Game) {}
}

/// An object of the game.
type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own or
        // have what the function reads.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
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
