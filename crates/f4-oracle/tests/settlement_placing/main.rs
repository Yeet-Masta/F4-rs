//! Building: real parts of buildings and other things of the owner go to the same places as in the game, on a made-up
//! ground.
//!
//! The game's own functions ask its own physics engine, and ours ask [`f4_physics::Engine`] about the same bodies.
//! Stand-ins answer what has nothing to do with places: actor values, forms, sounds and colors.

mod deals;
mod falls;
mod frames;
mod grounds;
mod groups;
#[expect(dead_code, reason = "the tests of bodies use the rest")]
#[path = "../bodies/original.rs"]
mod havok;
mod items;
mod joins;
#[expect(dead_code, reason = "the tests of settlements use the rest")]
#[path = "../settlements/original.rs"]
mod original;
#[expect(dead_code, reason = "the tests of meshes use the rest")]
#[path = "../scene_bodies/original.rs"]
mod scenes;
mod stage;
mod world;
