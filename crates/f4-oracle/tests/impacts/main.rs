//! Impacts, decals and effects that last for a time, against the game.

mod blows;
mod choice;
mod forms;
mod marks;
mod skin;
mod sounds;
mod spray;
mod steps;
mod temporary;

use std::ffi::c_void;

use f4_oracle::game::Game;

/// Lets the game call our functions instead of its own. All tests here share them, so each stands for one function of
/// the game in the same way for all.
///
/// # Safety
///
/// As for [`Game::replace`].
unsafe fn replace_all(game: &mut Game, functions: &[(usize, *const c_void)]) {
    for &(address, function) in functions {
        // SAFETY: the caller vouches for it.
        unsafe { game.replace(address, function) };
    }
}
