//! `f4_gameplay::wounds` against the game: made-up people are thrown over, stagger, make way and bleed in both.

mod bleeding;
mod bumps;
mod changes;
mod falls;
#[path = "../impacts/forms.rs"]
#[expect(dead_code, reason = "the tests of impacts use more of it")]
mod forms;
mod game_side;
mod limbs_off;
mod plain;
mod sights;
mod stage;
mod staggers;

/// Lets the game call these functions instead of its own, for as long as the process runs.
///
/// # Safety
///
/// Each has to have the signature of the one that it stands for.
unsafe fn replace_all(game: &mut f4_oracle::game::Game, functions: &[(usize, *const std::ffi::c_void)]) {
    for (address, function) in functions {
        // SAFETY: as the caller says.
        unsafe { game.replace(*address, *function) };
    }
}
