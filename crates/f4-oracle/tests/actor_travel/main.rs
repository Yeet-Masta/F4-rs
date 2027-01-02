//! `f4_ai::movement::travel` against the game: somebody who goes somewhere.

mod flights;
mod leaps;
mod news;
#[expect(dead_code, unused_macros, unused_imports, reason = "the tests of helpers use more of it")]
#[path = "../movement_agents/original.rs"]
mod original;
mod places;
mod requests;
mod stage;
mod strings;
