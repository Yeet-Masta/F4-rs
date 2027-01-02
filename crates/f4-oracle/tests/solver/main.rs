//! Pushing bodies apart: a world of the game's own Havok and one of ours have the same bodies, and go on together.

#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/both.rs"]
mod both;
mod falls;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/files.rs"]
mod files;
mod floors;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
#[path = "../contacts/sides.rs"]
mod sides;
mod steps;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/theirs.rs"]
mod theirs;
mod told;
#[path = "../contacts/triangles.rs"]
mod triangles;
mod worlds;
