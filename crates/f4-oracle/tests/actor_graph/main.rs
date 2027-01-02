//! Whose graph runs, compared with the game's own functions: which graphs somebody gets, how one takes the place of
//! another, and what they are told in each frame.

mod channels;
mod exchanges;
#[expect(dead_code, reason = "the tests of clips use more of it")]
#[path = "../clips/original.rs"]
mod original;
#[expect(dead_code, reason = "the tests of clips use more of it")]
#[path = "../clips/world.rs"]
mod world;
