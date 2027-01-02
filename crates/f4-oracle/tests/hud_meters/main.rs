//! What the meters of the HUD show, against the models of the game's own HUD: whose health, how much radiation and how it
//! sounds, ammunition, effects, and health that comes back. That the meters themselves look the same is compared in `hud_frame`.

mod ammo;
mod effects;
mod exposure;
mod healing;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod target;
#[path = "../hud_frame/world.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod world;

use proptest::{
    prelude::*,
    test_runner::{TestCaseError, TestRunner},
};

/// Runs a test over so many made-up inputs. `F4_CASES` asks for another number.
fn run<S: Strategy>(cases: u32, strategy: &S, test: impl Fn(S::Value) -> Result<(), TestCaseError>) {
    let cases = std::env::var("F4_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(cases);
    let mut runner = TestRunner::new(ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() });
    runner.run(strategy, test).unwrap_or_else(|failure| panic!("{failure}"));
}
