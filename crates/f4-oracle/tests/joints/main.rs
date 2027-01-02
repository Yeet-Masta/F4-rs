//! Joints: a world of the game's own Havok and one of ours have the same bodies and joints, and go on together.

#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;

mod long;
mod made;
mod samples;
mod steps;
mod twins;
