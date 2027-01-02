//! Belts, motors, areas that notice who comes in, traps, impacts, and the edge of what is loaded: the game's own functions
//! and ours get the same bodies, and have to do the same with them.

#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/both.rs"]
mod both;
mod edge;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/files.rs"]
mod files;
mod impacts;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
#[path = "../contacts/sides.rs"]
mod sides;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../cell_physics/stage.rs"]
mod stage;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../contacts/theirs.rs"]
mod theirs;
mod things;
#[path = "../contacts/triangles.rs"]
mod triangles;
mod visits;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../solver/worlds.rs"]
mod worlds;

/// Meshes that the game has loaded with their objects and bodies.
#[path = "../scene_bodies"]
mod scene {
    #[expect(dead_code, reason = "it can do more than these tests need")]
    #[path = "../bodies/original.rs"]
    pub mod havok;
    #[expect(dead_code, reason = "it can do more than these tests need")]
    pub mod original;
}
