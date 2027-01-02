//! Which of the player's things are favorites, and using them: the game's own `FavoritesManager` and ours, with real
//! inventories of the owner's things.
//!
//! The player, their things and the list of the Pip-Boy are those of the tests for the Pip-Boy, which these tests take
//! over.

use std::sync::{Mutex, MutexGuard, PoisonError};

mod keys;
#[path = "../item_cards/loaded.rs"]
mod loaded;
#[path = "../item_cards/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
#[path = "../pipboy_items/stage.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod stage;
#[path = "../item_cards/values.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod values;

/// What the player of the other tests needs of them.
mod lists {
    use std::ffi::c_void;

    /// The functions that are only replaced here. They come last, and so they count.
    pub fn replacements() -> Vec<(usize, *const c_void)> {
        [super::stage::replacements(), super::keys::replacements()].concat()
    }
}

/// See [`lists`].
mod moves {
    use f4_oracle::game::Game;

    use super::loaded::Loaded;

    /// Nothing is moved here.
    pub fn prepare(_: &mut Game, _: &Loaded) {}
}

/// See [`lists`].
mod menus {
    use f4_oracle::game::Game;

    /// There is no other menu here.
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
