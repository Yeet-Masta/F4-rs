//! Whose graph runs, compared with the game's own functions: which graphs somebody gets, how one takes the place of
//! another, and what they are told in each frame.

mod channels;
mod everybody;
mod exchanges;
mod files;
#[expect(dead_code, reason = "the tests of clips use more of it")]
#[path = "../clips/original.rs"]
mod original;
mod parts;
mod sets;
mod starts;
#[expect(dead_code, reason = "the tests of clips use more of it")]
#[path = "../clips/world.rs"]
mod world;

use std::ffi::c_void;

use f4_oracle::game::Game;

/// Functions of the game that stand-ins have taken the place of. They get it back at the end, as other tests need them.
struct Replaced(Vec<(usize, [u8; Self::JUMP])>);

impl Replaced {
    /// How many bytes [`Game::replace`] changes.
    const JUMP: usize = 12;

    /// Replaces functions by their addresses.
    ///
    /// # Safety
    ///
    /// As for [`Game::replace`], for each of them.
    unsafe fn new(game: &mut Game, functions: &[(usize, *const c_void)]) -> Self {
        // SAFETY: the caller vouches for the functions, whose code can be read.
        let replace = |&(address, function): &(usize, *const c_void)| unsafe {
            let code = *game.global::<[u8; Self::JUMP]>(address);
            game.replace(address, function);
            (address, code)
        };
        Self(functions.iter().map(replace).collect())
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for &(address, code) in &self.0 {
            // SAFETY: this is the code that was there. The image can be written, and nothing runs in it now.
            unsafe { (address as *mut [u8; Self::JUMP]).write(code) };
        }
    }
}
