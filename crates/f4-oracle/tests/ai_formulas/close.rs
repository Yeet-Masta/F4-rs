//! Moving close to the enemy.

use f4_ai::combat::formulas::{
    close::{Advance, Approach, Charging, Circled, Circling, Fallback, Flanking},
    temper::Restraint,
};
use f4_oracle::{assert_same, game::Game};
use proptest::{prop_assert_eq, test_runner::TestCaseResult};

use crate::{same_random_numbers, scene::Scene};

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    advance(game, scene, settings)?;
    let (own, target) = (&scene.fighter.answers, &scene.target.answers);
    let style = &scene.style.close;
    let mut random = game.random(settings);

    let fallback: Fallback = game.settings(settings);
    assert_same!(fallback.chance(style), scene.ask(game, 0x1_4123_c1f0));
    assert_same!(fallback.distance(style, own.radius), scene.ask(game, 0x1_4123_c220));
    assert_same!(fallback.wait(style), scene.ask(game, 0x1_4123_c280));
    assert_same!(fallback.back_off_chance(), scene.ask(game, 0x1_4123_c400));

    let circling: Circling = game.settings(settings);
    assert_same!(circling.chance(style), scene.ask(game, 0x1_4123_c2b0));
    assert_same!(circling.distant_chance(style), scene.ask(game, 0x1_4123_c410));
    let [x, y, z] = {
        let [from, to] = [&scene.fighter, &scene.target].map(|person| Scene::position(person));
        std::array::from_fn(|axis| from[axis] - to[axis])
    };
    let circled = Circled { distance: (x * x + z * z + y * y).sqrt(), is_player: scene.target_is_player };
    assert_same!(circling.angle(style, own.width, circled, &mut random), scene.ask(game, 0x1_4123_c2e0));

    let flanking: Flanking = game.settings(settings);
    assert_same!(flanking.distance(style, &mut random), scene.ask(game, 0x1_4123_c440));
    assert_same!(flanking.stalk_time(style), scene.ask(game, 0x1_4123_c5e0));
    assert_same!(flanking.distract_chance(target.health, own.damage_per_second), scene.ask(game, 0x1_4123_c4d0));
    assert_same!(flanking.distract_distance(style, target.radius, &mut random), scene.ask(game, 0x1_4123_c540));

    let charging: Charging = game.settings(settings);
    let widths = [own.width, target.width];
    assert_same!(charging.distance(style), scene.ask(game, 0x1_4123_c610));
    assert_same!(charging.relent_distance(widths), scene.ask(game, 0x1_4123_c6e0));
    assert_same!(charging.go_close_distance(widths), scene.ask(game, 0x1_4123_c740));

    // These are just numbers of the style.
    assert_same!(style.flip_throw_chance, scene.ask(game, 0x1_4123_c640));
    assert_same!(style.sprint_charge_chance, scene.ask(game, 0x1_4123_c660));
    assert_same!(style.sideswipe_chance, scene.ask(game, 0x1_4123_c680));
    assert_same!(style.disengage_chance, scene.ask(game, 0x1_4123_c6a0));
    // SAFETY: the signature of `CalcThrowMaxTargets`, which only asks for the style.
    let targets =
        unsafe { game.function::<unsafe extern "win64" fn(*const _) -> u32>(0x1_4123_c6c0)(&raw const *scene.fighter) };
    prop_assert_eq!(style.most_throw_targets, targets);
    same_random_numbers(game, &mut random)
}

fn advance(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let approach = Approach {
        target_is_helpless: scene.target.answers.is_helpless,
        target_reach: scene.target.answers.reach,
        own_reach: scene.fight.as_ref().map_or(0.0, |fight| fight.optimal[0]),
        since_attacked: scene.fight.as_ref().map(|fight| fight.since_attacked()),
    };
    let range = game.settings::<Advance>(settings).range(&temper, approach);
    let [min, max] = scene.ask_range(game, 0x1_4123_c080, None);
    assert_same!(range.min, min);
    assert_same!(range.max, max);
    Ok(())
}
