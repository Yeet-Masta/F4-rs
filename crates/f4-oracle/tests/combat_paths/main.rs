//! `f4_ai::combat::path` against the game: paths of a fighter, alone and with a partner, and the numbers that saves have
//! for them.

mod both;
#[path = "../combat_weapons/buffers.rs"]
mod buffers;
mod kinds;
mod ours;
mod saves;
mod script;
#[path = "../detection/stage.rs"]
#[expect(dead_code, reason = "paths need less of it than detection")]
mod stage;
mod theirs;
mod walks;
