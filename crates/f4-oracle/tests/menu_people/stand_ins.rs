//! Functions of a test in the place of those of the game.

use std::ffi::c_void;

use f4_oracle::game::Game;

/// Puts functions of a test into the place of those of the game, for as long as `action` runs. Each has the address of
/// the game's own, and the same signature, or reads nothing of what it gets.
pub fn with_stand_ins<R>(game: &mut Game, functions: &[(usize, *const c_void)], action: impl FnOnce(&Game) -> R) -> R {
    fn replace(game: &mut Game, rest: &[(usize, *const c_void)], action: &mut dyn FnMut(&Game)) {
        let Some(((address, function), rest)) = rest.split_first() else { return action(game) };
        let again: *mut Game = game;
        // SAFETY: the tests vouch for the signatures. The outer borrow only waits for the inner one.
        unsafe { game.with_replaced(*address, *function, |_| replace(&mut *again, rest, action)) };
    }
    let mut action = Some(action);
    let mut result = None;
    replace(game, functions, &mut |game| result = action.take().map(|action| action(game)));
    result.expect("`replace` calls it once")
}
