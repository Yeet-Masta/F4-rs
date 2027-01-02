//! Fighting from behind something.

use f4_ai::combat::formulas::{
    cover::{CoverChange, CoverSearch, CoverUse},
    ranges::OptimalRange,
    temper::Restraint,
};
use f4_oracle::{assert_same, game::Game};
use proptest::test_runner::TestCaseResult;

use crate::{ranges::reach, same_random_numbers, scene::Scene};

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let fight = scene.fight.as_ref();
    let mut random = game.random(settings);

    let search: CoverSearch = game.settings(settings);
    assert_same!(search.search_distance(scene.style.cover_distance), scene.ask(game, 0x1_4123_ccd0));
    if let Some(fight) = fight {
        let reach = reach(fight);
        let [_, _, from] = Scene::position(&scene.fighter);
        let place = Scene::position(&scene.target);
        let optimal: OptimalRange = game.settings(settings);
        let optimal = optimal.acceptable(&temper, &reach, place[2] - from);
        let rust = [search.range(optimal, reach.farthest()), search.range_in_use(optimal, reach.max)];
        for (rust, address) in rust.into_iter().zip([0x1_4123_cb40, 0x1_4123_cc10]) {
            let [min, max] = scene.ask_range(game, address, Some(place));
            assert_same!(rust.min, min);
            assert_same!(rust.max, max);
        }
    }

    let cover: CoverUse = game.settings(settings);
    assert_same!(cover.wait(&temper, &mut random), scene.ask(game, 0x1_4123_cd10));
    assert_same!(cover.attack_time(&temper, &mut random), scene.ask(game, 0x1_4123_cd80));
    let loss = fight.map(|_| scene.fighter.answers.loss);
    assert_same!(cover.attack_stop_chance(&temper, loss), scene.ask(game, 0x1_4123_cdf0));
    let since_attacked = fight.map(|fight| fight.since_attacked());
    assert_same!(cover.blind_fire_chance(&temper, since_attacked), scene.ask(game, 0x1_4123_cea0));
    assert_same!(cover.blind_fire_time(&mut random), scene.ask(game, 0x1_4123_cf10));

    let change: CoverChange = game.settings(settings);
    assert_same!(change.stance_chance(), scene.ask(game, 0x1_4123_cf30));
    assert_same!(change.position_chance(), scene.ask(game, 0x1_4123_cf40));
    assert_same!(change.advance_chance(&temper), scene.ask(game, 0x1_4123_cf50));
    assert_same!(change.flank_chance(&temper), scene.ask(game, 0x1_4123_cf80));
    assert_same!(change.cover_chance(), scene.ask(game, 0x1_4123_cfb0));
    assert_same!(change.paired_rush_chance(&temper), scene.ask(game, 0x1_4123_cfc0));
    same_random_numbers(game, &mut random)
}
