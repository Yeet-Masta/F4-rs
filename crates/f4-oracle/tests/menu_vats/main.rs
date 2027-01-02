//! `f4_ui::menus::vats` against the game's own `VATSMenu`. Both have a movie of the same file, which runs in the game's
//! player, and the same made-up world behind them.

mod choosing;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod flash;
#[path = "../menu_people/movies.rs"]
mod movies;
mod opening;
mod ours;
#[path = "../vats/owned.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod owned;
mod pair;
mod perks;
#[path = "../menu_people/stand_ins.rs"]
mod stand_ins;
mod theirs;
mod world;

use f4_oracle::shading::Memory;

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

/// Objects of the game that stay as long as the test runs.
fn kept() -> &'static mut Memory {
    Box::leak(Memory::new())
}

/// How many situations a test makes up: these, or twenty times as many if `F4_ALL_VATS` is set.
fn rounds(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_VATS").is_some() { usual * 20 } else { usual }
}
