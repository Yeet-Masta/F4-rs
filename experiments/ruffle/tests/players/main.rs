//! The menus of the game and of mods do the same in Ruffle as in the game's own player.

mod clips;
mod conversations;
mod extender;
mod fallui;
mod menus;
mod mods;
mod mouse;
mod movies;
mod pictures;
mod scripts;
mod talking;
mod trials;

use f4_oracle::player::Message;
use ruffle_experiment::{both::Both, compare};

/// How long a movie runs before it is looked at, in frames of the game: a second.
const FRAMES: u32 = 30;

/// Where Ruffle shows something else, if the reason is not known.
fn surprises(both: &mut Both) -> Vec<String> {
    let differences = both.shown().1;
    differences.iter().filter(|difference| difference.reason().is_none()).map(ToString::to_string).collect()
}

/// The calls since the last time that only one of the players made, the game's first.
fn lone_calls(both: &mut Both) -> [Vec<String>; 2] {
    let [game, ruffle] = both.take_calls();
    compare::calls(&game, &ruffle).map(|calls| calls.iter().map(|call| format!("{call:?}")).collect())
}

/// How many errors of scripts there were since the last time, in both players. The game's has no texts for them.
fn errors(both: &mut Both) -> [usize; 2] {
    let is_error = |message: &&Message| matches!(message, Message::Error(_));
    both.take_messages().map(|messages| messages.iter().filter(is_error).count())
}
