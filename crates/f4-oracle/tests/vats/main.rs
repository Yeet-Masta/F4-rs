//! `f4_gameplay::vats` against the game.

use std::{ffi::c_void, sync::MutexGuard};

use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};

mod aiming;
mod chance;
mod critical;
mod hunts;
mod layout;
mod menu;
mod original;
mod owned;
mod perks;
mod playback;
mod rules;
mod world;

/// Objects of the game that stay as long as the test runs.
fn kept() -> &'static mut Memory {
    Box::leak(Memory::new())
}

/// A table of virtual functions of which most must not be called.
fn functions(own: &[(usize, *const c_void)]) -> usize {
    extern "win64" fn unexpected() {
        let here = 0usize;
        // SAFETY: what is above on the stack was written by the callers.
        let stack = unsafe { std::slice::from_raw_parts(&raw const here, 64) };
        let callers: Vec<_> = stack.iter().filter(|value| (0x1_4000_1000..0x1_42c0_0000).contains(*value)).collect();
        eprintln!("the game called a virtual function that its stand-in does not have, from one of {callers:x?}");
        std::process::abort();
    }
    let mut functions = [unexpected as *const c_void; 0x140];
    for &(offset, function) in own {
        functions[offset / 8] = function;
    }
    Box::leak(Box::new(functions)).as_ptr().addr()
}

/// Runs `action` while the game calls other functions instead of its own.
///
/// # Safety
///
/// As for [`Game::with_replaced`].
unsafe fn with_all<R>(game: &mut Game, functions: &[(usize, *const c_void)], action: impl FnOnce(&Game) -> R) -> R {
    /// More bytes than are replaced.
    const START: usize = 16;

    /// Puts the start of each function back, also if `action` panics.
    struct Originals(Vec<(*mut [u8; START], [u8; START])>);

    impl Drop for Originals {
        fn drop(&mut self) {
            for &(address, start) in self.0.iter().rev() {
                // SAFETY: the image is writable, and no other thread runs its code.
                unsafe { address.write(start) };
            }
        }
    }

    let mut originals = Originals(Vec::new());
    for &(address, function) in functions {
        let start = game.global::<[u8; START]>(address);
        // SAFETY: the caller vouches for both functions.
        unsafe {
            originals.0.push((start, start.read()));
            game.replace(address, function);
        }
    }
    action(game)
}

/// Where the game has the player. Some of its code finds them in one place, some in the other.
const PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];

/// Lets the game have this player.
fn set_player(game: &Game, player: &Memory) {
    for place in PLAYER {
        // SAFETY: the game has pointers there.
        unsafe { *game.global::<usize>(place) = player.address() };
    }
}

/// The game for one test.
fn prepared() -> MutexGuard<'static, Game> {
    game()
}
