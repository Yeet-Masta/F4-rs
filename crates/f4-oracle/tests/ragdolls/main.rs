//! Ragdolls: the game's own driver beside ours, with the same bodies, poses and orders.

#[path = "../graph_bones/around.rs"]
mod around;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../bodies/original.rs"]
mod original;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../joints/samples.rs"]
mod samples;
#[expect(dead_code, reason = "it can do more than these tests need")]
#[path = "../joints/twins.rs"]
mod twins;

mod drive;
mod ease;
mod falls;
mod files;
mod graphs;
mod people;
