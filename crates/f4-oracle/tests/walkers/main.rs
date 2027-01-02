//! Somebody who walks: the game's own Havok and our engine push the same walkers through the same worlds.

mod bodies;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/both.rs"]
mod both;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/files.rs"]
mod files;
mod footing;
mod measure;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
mod original_walker;
mod scenes;
mod shapes;
#[path = "../contacts/sides.rs"]
mod sides;
mod steering;
mod surfaces;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/theirs.rs"]
mod theirs;
#[path = "../contacts/triangles.rs"]
mod triangles;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../solver/worlds.rs"]
mod worlds;
