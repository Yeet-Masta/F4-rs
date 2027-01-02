//! `f4_navigation::follow` against the game: where somebody is on a path, and what they do there.

mod flyer;
#[expect(dead_code, reason = "the tests of walking use the rest")]
#[path = "../walk_speeds/original.rs"]
mod original;
mod saves;
mod seen;
mod solution;
#[expect(dead_code, reason = "the tests of walking use the rest")]
#[path = "../walk_speeds/stage.rs"]
mod stage;
mod track;
mod traveler;
mod walker;
mod world;
