//! What touches what: a world of the game's own Havok and one of ours have the same bodies, which the test moves in both,
//! and find the same contacts.

mod both;
mod files;
mod flat;
mod known;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
mod sides;
mod steps;
mod theirs;
mod triangles;
mod triggers;
