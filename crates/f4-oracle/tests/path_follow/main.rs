//! `f4_navigation::follow` against the game: where somebody is on a path, and what they do there.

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

/// Settings of a test that tries this many inputs, or `all` if the variable `F4_ALL_FOLLOWERS` is set.
fn cases(usual: u32, all: u32) -> proptest::test_runner::Config {
    original::many(if std::env::var_os("F4_ALL_FOLLOWERS").is_some() { all } else { usual })
}
