//! Bows, throwing, and moving while shooting.

use f4_ai::combat::formulas::{
    ranged::{BowAttack, CloseShooting, Crouching, RangedMovement, Strafing, Throwing, can_aim_sideways},
    temper::Restraint,
};
use f4_oracle::{assert_same, game::Game};
use proptest::test_runner::TestCaseResult;

use crate::{same_random_numbers, scene::Scene};

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let fight = scene.fight.as_ref();
    let own = &scene.fighter.answers;
    let style = &scene.style.far;
    let mut random = game.random(settings);

    let close: CloseShooting = game.settings(settings);
    let boldness = close.boldness(&temper, fight.map(|fight| fight.soon_distance[0]));
    assert_same!(boldness, scene.ask(game, 0x1_4123_f570));

    let bow: BowAttack = game.settings(settings);
    assert_same!(bow.chance(boldness, fight.map(|fight| fight.since_attack())), scene.ask(game, 0x1_4123_f610));
    let hold_time = bow.hold_time(boldness, own.extents, own.distance_squared, &mut random);
    assert_same!(hold_time, scene.ask(game, 0x1_4123_f6b0));

    let throwing: Throwing = game.settings(settings);
    assert_same!(throwing.chance(&temper), scene.ask(game, 0x1_4124_09d0));
    assert_same!(throwing.grenade_chance(&temper), scene.ask(game, 0x1_4124_0a00));

    let movement: RangedMovement = game.settings(settings);
    assert_same!(movement.wait(style, &mut random), scene.ask(game, 0x1_4124_1270));
    assert_same!(movement.adjust_chance(style), scene.ask(game, 0x1_4124_1460));
    assert_same!(movement.adjust_delay(style), scene.ask(game, 0x1_4124_1490));

    let strafing: Strafing = game.settings(settings);
    assert_same!(strafing.distance(own.radius, &mut random), scene.ask(game, 0x1_4124_12e0));
    let can_strafe = own.can_strafe || own.aim_angles.is_some_and(can_aim_sideways);
    let chance = strafing.chance(style, can_strafe, scene.target.answers.sees_point);
    assert_same!(chance, scene.ask(game, 0x1_4124_1340));
    if can_strafe {
        assert_same!(strafing.aim_cone(), scene.target.answers.cone.get());
    }
    assert_same!(strafing.delay(style), scene.ask(game, 0x1_4124_1430));

    let crouching: Crouching = game.settings(settings);
    assert_same!(crouching.chance(style, scene.is_sneaking()), scene.ask(game, 0x1_4124_14c0));
    assert_same!(crouching.time(style, &mut random), scene.ask(game, 0x1_4124_1530));
    same_random_numbers(game, &mut random)
}
