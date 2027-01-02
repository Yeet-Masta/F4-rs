//! The trees of somebody who fights, and how they are walked, against the game.

mod built;
mod functions;
mod made;
mod original;
mod ours;
mod walk;

use f4_oracle::game::Game;

/// Gives the game the function of the C++ library that tells the name of a class. Any name does, as long as no two
/// classes have the same: the game only compares them.
fn name_classes(game: &Game) {
    /// Where the game has the address of `type_info::name`.
    const NAME: usize = 0x1_42c1_7ef0;
    /// How far the name that the compiler gave is from the start of the description.
    const DECORATED: usize = 0x10;

    extern "win64" fn name(class: usize) -> usize {
        class + DECORATED
    }

    // SAFETY: a place for the address of a function with this signature, that nobody else uses in these tests.
    unsafe { *game.global::<extern "win64" fn(usize) -> usize>(NAME) = name };
}
