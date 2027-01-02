//! `f4_gameplay::triggers` against the game: made-up people are animated in both, and do the same.

mod census;
mod files;
mod game_side;
mod handlers;
mod memory;
mod props;
mod stage;
#[path = "../clips/original.rs"]
#[expect(dead_code, reason = "the tests of clips use more of it")]
mod streams;

/// Calls a function of the game.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the function has this signature.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
use call;
