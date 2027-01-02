//! Coming to rest, waking, and what some surfaces do: a world of the game's own Havok and one of ours go on together.

#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/both.rs"]
mod both;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/files.rs"]
mod files;
#[path = "../solver/floors.rs"]
mod floors;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
mod piles;
#[path = "../contacts/sides.rs"]
mod sides;
mod stillness;
mod surfaces;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/theirs.rs"]
mod theirs;
#[path = "../contacts/triangles.rs"]
mod triangles;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../solver/worlds.rs"]
mod worlds;
