//! How fast people and creatures are, how large, where they look and how they fall, compared with the game's own
//! functions.
//!
//! The functions run with a made-up actor. What they ask others about somebody comes from one [`original::World`], from
//! which the port gets the same.

mod angles;
mod courses;
mod eyes;
mod falls;
mod going;
mod heights;
#[expect(dead_code, reason = "the tests of races use more of it")]
#[path = "../races/loaded.rs"]
mod loaded;
#[path = "../races/made_up.rs"]
mod made_up;
mod original;
mod paces;
mod places;
mod speeds;
mod sprints;
