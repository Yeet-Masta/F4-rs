//! Building with the menu: what the player looks at, wires from picture to picture, and what the wishes of the menu
//! change about the thing in the player's hands.
//!
//! The menu itself is in `tests/menu_build`. Real meshes of the owner stand in the game's physics and in ours, as in
//! `tests/settlement_placing`.

mod hands;
#[expect(dead_code, reason = "the tests of bodies use the rest")]
#[path = "../bodies/original.rs"]
mod havok;
mod looking;
#[expect(dead_code, reason = "the tests of settlements use the rest")]
#[path = "../settlements/original.rs"]
mod original;
mod place;
#[expect(dead_code, reason = "the tests of meshes use the rest")]
#[path = "../scene_bodies/original.rs"]
mod scenes;
#[expect(dead_code, reason = "the tests of placing use the rest")]
#[path = "../settlement_placing/stage.rs"]
mod stage;
mod wires;
#[expect(dead_code, reason = "the tests of placing use the rest")]
#[path = "../settlement_placing/world.rs"]
mod world;
