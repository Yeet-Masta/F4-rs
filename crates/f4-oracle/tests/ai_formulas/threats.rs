//! Getting out of the way, and looking for somebody who is gone.

use f4_ai::combat::formulas::threats::{Evasion, SearchStart, TargetUpdate};
use f4_oracle::{assert_same, game::Game};
use proptest::test_runner::TestCaseResult;

use crate::scene::Scene;

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let style = &scene.style.general;
    let evasion: Evasion = game.settings(settings);
    assert_same!(evasion.avoid_chance(style), scene.ask(game, 0x1_4123_f0e0));
    assert_same!(evasion.dodge_chance(style), scene.ask(game, 0x1_4123_f110));
    assert_same!(evasion.evade_chance(style), scene.ask(game, 0x1_4123_f140));

    let squared = scene.fighter.answers.distance_squared;
    let update: TargetUpdate = game.settings(settings);
    assert_same!(update.interval(squared), scene.ask(game, 0x1_4123_f090));
    let search: SearchStart = game.settings(settings);
    assert_same!(search.wait(squared), scene.ask(game, 0x1_4123_f170));
    Ok(())
}
