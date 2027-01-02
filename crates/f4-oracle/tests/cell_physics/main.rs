//! The world of a cell: the game makes one of its own, a `bhkWorld`, and lets it go on for frames of any length. Ours has to
//! do as many steps, tell the same in the same order, and carry things to the same places.

mod frames;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod havok;
mod stage;
