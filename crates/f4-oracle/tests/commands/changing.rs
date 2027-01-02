//! The same made-up world here and in the game, and commands that change it.

mod asks;
mod forms;
mod original;
mod things;

use f4_core::random::Random;

/// One of some values.
fn any<T: Copy>(random: &mut Random, values: &[T]) -> T {
    values[random.below(values.len() as u32) as usize]
}
