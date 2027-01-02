//! `f4_navigation::follow` against the game: where somebody is on a path, and what they do there.

mod answers;
mod cells;
mod facing;
mod flyer;
mod listeners;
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

/// Whether tests try all that they can, which takes minutes. The variable `F4_ALL_FOLLOWERS` says so.
fn is_full_run() -> bool {
    std::env::var_os("F4_ALL_FOLLOWERS").is_some()
}

/// Settings of a test that tries this many inputs, or `all` in a full run.
fn cases(usual: u32, all: u32) -> proptest::test_runner::Config {
    original::many(if is_full_run() { all } else { usual })
}
