//! The world of a cell: the game makes one of its own, a `bhkWorld`, and lets it go on for frames of any length. Ours has to
//! do as many steps, tell the same in the same order, and carry things to the same places.

mod bodies;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/both.rs"]
mod both;
mod carried;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/files.rs"]
mod files;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../solver/floors.rs"]
mod floors;
mod frames;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
mod picks;
mod rules;
#[path = "../contacts/sides.rs"]
mod sides;
mod stage;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/theirs.rs"]
mod theirs;
mod things;
#[path = "../contacts/triangles.rs"]
mod triangles;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../solver/worlds.rs"]
mod worlds;
