//! How actors move: the game's own controllers and ours get the same wishes in the same worlds.

#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/both.rs"]
mod both;
mod course;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/files.rs"]
mod files;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
mod original_controller;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../walkers/original_walker.rs"]
mod original_walker;
#[path = "../contacts/sides.rs"]
mod sides;
mod steps;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/theirs.rs"]
mod theirs;
#[path = "../contacts/triangles.rs"]
mod triangles;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../solver/worlds.rs"]
mod worlds;
