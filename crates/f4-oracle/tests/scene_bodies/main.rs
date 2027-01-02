//! The collision of meshes: the game loads meshes of the owner with their objects and bodies, and lets them follow each
//! other, joins them and takes them apart. Ours have to be at the same places with the same weights then.

mod commands;
#[expect(dead_code, reason = "the tests of bodies use the rest")]
#[path = "../bodies/original.rs"]
mod havok;
mod original;
mod parts;
#[expect(dead_code, reason = "the tests of shapes use the rest")]
#[path = "../havok/original.rs"]
mod questions;
mod saves;
mod shapes;
mod sides;
