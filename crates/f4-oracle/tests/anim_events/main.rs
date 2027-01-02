//! Which clip comes after an event, which animations of two people belong together, and where the ways into all furniture
//! lead: `f4_animation::library::events`, `library::partners` and `idles::files` against the game.
//!
//! The files are those of the owner, and made-up ones in every version that the game reads. With the variable
//! `F4_ALL_CLIPS`, every one is compared and not only some.

#[path = "../idles/original.rs"]
#[expect(dead_code, reason = "the tests of idles use more of it")]
mod original;
#[path = "../clips/original.rs"]
#[expect(dead_code, reason = "the tests of clips use more of it")]
mod streams;

#[path = "../idles/plugins.rs"]
#[expect(dead_code, reason = "the tests of idles use more of it")]
mod plugins;
#[path = "../clips/world.rs"]
#[expect(dead_code, reason = "the tests of clips use more of it")]
mod world;

mod courses;
mod events;
mod files;
mod partners;
mod stage;
mod together;
mod ways;
