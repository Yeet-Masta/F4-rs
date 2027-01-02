//! `f4_ai::movement::travel` against the game: somebody who goes somewhere.

mod flights;
mod news;
#[expect(dead_code, reason = "the tests of helpers use more of it")]
#[path = "../movement_agents/original.rs"]
mod original;
mod requests;
mod stage;
mod strings;
