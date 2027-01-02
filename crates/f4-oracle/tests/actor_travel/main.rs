//! `f4_ai::movement::travel` against the game: somebody who goes somewhere.

mod flights;
mod journeys;
mod leaps;
#[expect(dead_code, reason = "the tests of races use more of it")]
#[path = "../races/loaded.rs"]
mod loaded;
#[path = "../races/made_up.rs"]
mod made_up;
mod meshes;
mod news;
#[expect(dead_code, unused_macros, unused_imports, reason = "the tests of helpers use more of it")]
#[path = "../movement_agents/original.rs"]
mod original;
mod places;
mod requests;
mod stage;
mod strings;
