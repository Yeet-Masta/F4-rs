//! Temper, and the numbers that lie between others.

use f4_ai::combat::formulas::{lean, mix, stretch, stretch_bent, temper::Restraint};
use f4_oracle::{assert_same, game::Game};
use proptest::test_runner::TestCaseResult;

use crate::scene::{Dice, Scene};

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let restraint: Restraint = game.settings(settings);
    let general = &scene.style.general;
    assert_same!(restraint.part_left(general, scene.shared_target()), scene.ask(game, 0x1_4123_b8e0));
    if scene.target_is_player && scene.attackers > 1 && general.group_offensive < 1.0 {
        assert_same!(restraint.view_cone(), scene.target.answers.cone.get());
    }

    let temper = scene.temper(&restraint);
    assert_same!(temper.offensive, scene.ask(game, 0x1_4123_b6f0));
    assert_same!(temper.defensive, scene.ask(game, 0x1_4123_b710));
    assert_same!(temper.natural_lead(), scene.ask(game, 0x1_4123_b730));
    assert_same!(temper.natural_caution(), scene.ask(game, 0x1_4123_b770));
    assert_same!(temper.boldness(), scene.ask(game, 0x1_4123_b7b0));
    assert_same!(temper.lead(), scene.ask(game, 0x1_4123_b800));
    assert_same!(temper.caution(), scene.ask(game, 0x1_4123_b870));
    numbers_between(game, settings)
}

fn numbers_between(game: &Game, seed: u32) -> TestCaseResult {
    let mut dice = Dice::new(seed);
    let [a, b, c, d, e, f, value] = std::array::from_fn(|_| dice.number());
    // SAFETY: the signatures of five functions that only use their arguments.
    unsafe {
        type Three = unsafe extern "win64" fn(f32, f32, f32) -> f32;
        assert_same!(mix(a, b, value), game.function::<Three>(0x1_4123_ba30)(value, a, b));
        assert_same!(mix(a, b, value), game.function::<Three>(0x1_4123_bb50)(a, b, value));
        type Four = unsafe extern "win64" fn(f32, f32, f32, f32) -> f32;
        assert_same!(lean(value, [a, b, c]), game.function::<Four>(0x1_4123_ba90)(value, a, b, c));
        type Five = unsafe extern "win64" fn(f32, f32, f32, f32, f32) -> f32;
        assert_same!(stretch(value, [a, b], [c, d]), game.function::<Five>(0x1_4123_ba50)(value, a, b, c, d));
        type Seven = unsafe extern "win64" fn(f32, f32, f32, f32, f32, f32, f32) -> f32;
        let original = game.function::<Seven>(0x1_4123_bad0)(value, a, b, c, d, e, f);
        assert_same!(stretch_bent(value, [a, b, c], [d, e, f]), original);
    }
    Ok(())
}
