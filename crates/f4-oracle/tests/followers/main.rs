//! Companies: who follows whom, and how they walk, wait and come along, against the game.
//!
//! The game keeps its own lists and its own people, and goes through the same steps as ours. What both ask others comes
//! from the same made-up world.

mod along;
mod crimes;
mod going;
mod in_sight;
mod landing;
mod lists;
#[expect(dead_code, reason = "the tests of packages that the game makes need more of it")]
#[path = "../made_packages/stage.rs"]
mod stage;
#[expect(dead_code, reason = "the tests of packages that the game makes need more of it")]
#[path = "../made_packages/stubs.rs"]
mod stubs;
mod teammates;
mod travel;
