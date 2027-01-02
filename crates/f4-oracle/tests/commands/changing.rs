//! The same made-up world here and in the game, and commands that change it.

mod asks;
mod forms;
mod original;
mod things;

use f4_core::random::Random;
use f4_oracle::game::Game;

use super::asking::{Asked, COMMANDS};

/// One of some values.
fn any<T: Copy>(random: &mut Random, values: &[T]) -> T {
    values[random.below(values.len() as u32) as usize]
}

/// The command with this name, as the table of the game has it.
fn command(game: &Game, name: &str) -> Asked {
    Asked::read(game, COMMANDS.named(name).unwrap_or_else(|| panic!("there is no command {name}")))
}
