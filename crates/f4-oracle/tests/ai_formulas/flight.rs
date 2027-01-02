//! Fighting in the air.

use f4_ai::combat::formulas::{flight::Flight, temper::Restraint};
use f4_oracle::{assert_same, game::Game};
use proptest::test_runner::TestCaseResult;

use crate::{same_random_numbers, scene::Scene};

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let style = &scene.style.flight;
    let flight: Flight = game.settings(settings);
    let mut random = game.random(settings);
    assert_same!(flight.orbit_time(&temper, &mut random), scene.ask(game, 0x1_4123_d340));
    assert_same!(flight.dive_chance(style), scene.ask(game, 0x1_4123_d380));
    assert_same!(flight.hover_chance(style), scene.ask(game, 0x1_4123_d3b0));
    assert_same!(flight.hover_time(style, &mut random), scene.ask(game, 0x1_4123_d3e0));
    assert_same!(flight.strafe_time(style, &mut random), scene.ask(game, 0x1_4123_d420));
    assert_same!(flight.ground_attack_chance(style), scene.ask(game, 0x1_4123_d460));
    assert_same!(flight.ground_attack_time(style, &mut random), scene.ask(game, 0x1_4123_d490));
    assert_same!(flight.perch_attack_chance(style), scene.ask(game, 0x1_4123_d4d0));
    assert_same!(flight.perch_attack_time(style, &mut random), scene.ask(game, 0x1_4123_d500));
    assert_same!(flight.flying_attack_chance(style), scene.ask(game, 0x1_4123_d540));
    same_random_numbers(game, &mut random)
}
