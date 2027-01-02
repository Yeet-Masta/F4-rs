//! What every form has: numbers, flags, names, keywords and the parts that it shares with forms of other types.
//!
//! The game makes the forms, and its own `Load` reads the owner's records into them. Then its functions are asked the same
//! as ours. What belongs to saves
//! and to the list of plugins is replaced.

mod flags;
mod keywords;
mod lists;
mod numbers;
mod objects;
mod samples;
mod shared;
mod sources;
mod worn;

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

/// An object of the game.
type Object = usize;

/// Where all forms have these.
const FLAGS: usize = 0x10;
const ID: usize = 0x14;
const GAME_FLAGS: usize = 0x18;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with the machine code, and the objects are the game's own or large enough.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
use call;

/// Writes into an object of the game.
fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// Memory for an object of the game, full of zeros. It is never freed, as the game may keep its address.
fn memory(size: usize) -> Object {
    Box::leak(vec![0_u64; size.div_ceil(8)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// The game, in which what belongs to saves and plugins is replaced. All tests of this program want the same.
fn alone() -> MutexGuard<'static, Game> {
    let mut game = game();
    locked(&TOLD).clear();
    // SAFETY: the signatures are those of the originals.
    unsafe {
        game.replace(0x1_4015_2950, add_change as *const c_void);
        for (address, stand_in) in numbers::STAND_INS
            .into_iter()
            .chain(flags::STAND_INS)
            .chain(objects::STAND_INS)
            .chain(keywords::STAND_INS)
            .chain(lists::STAND_INS)
        {
            game.replace(address, stand_in);
        }
    }
    game
}

/// What the game's functions said has to be saved: a form, and what changed about it.
static TOLD: Mutex<Vec<(Object, u32)>> = Mutex::new(Vec::new());

/// Stands in for what notes that a form has to be saved.
extern "win64" fn add_change(form: Object, changes: u32) -> bool {
    locked(&TOLD).push((form, changes));
    true
}

fn locked<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
