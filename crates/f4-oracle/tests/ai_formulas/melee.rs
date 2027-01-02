//! Blows, and how to block them.

use f4_ai::combat::formulas::{
    melee::{Attacker, BashTarget, Bashing, Blocking, Guard, MeleeAttack, MeleeTarget, Striker, choice_chance},
    temper::Restraint,
};
use f4_oracle::{assert_same, game::Game};
use proptest::test_runner::TestCaseResult;

use crate::scene::{Person, Scene};

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let (own, target) = (&scene.fighter.answers, &scene.target.answers);
    let style = &scene.style.melee;
    let since_helpless = scene.fight.as_ref().map(|fight| fight.since_helpless());

    let attack: MeleeAttack = game.settings(settings);
    let attacker = Attacker {
        is_blocking: own.is_blocking,
        injuries: scene.injuries(),
        since_helpless,
        since_attack: scene.fight.as_ref().map(|fight| fight.since_attack()),
    };
    let melee_target = if target.is_helpless {
        MeleeTarget::Helpless
    } else if scene.target_swings() {
        MeleeTarget::Swinging
    } else if target.uses_magic {
        MeleeTarget::UsingMagic
    } else {
        MeleeTarget::Ready
    };
    assert_same!(attack.chance(&temper, style, attacker, melee_target), scene.ask(game, 0x1_4123_dfc0));
    assert_same!(attack.retarget_chance(&temper, &scene.style, attacker), scene.ask(game, 0x1_4123_e230));
    assert_same!(attack.special_chance(style), scene.ask(game, 0x1_4123_e340));
    choice(game, scene)?;

    let blocking: Blocking = game.settings(settings);
    let striker = Striker { reach: target.reach, uses_magic: target.uses_magic };
    assert_same!(blocking.attack_chance(&temper, style, since_helpless), scene.ask(game, 0x1_4123_e370));
    assert_same!(blocking.threat_chance(&temper), scene.ask(game, 0x1_4123_e3f0));
    assert_same!(blocking.chance(&temper, style, own.has_shield, since_helpless), scene.ask(game, 0x1_4123_e420));
    assert_same!(blocking.start_distance(&temper, striker), scene.ask(game, 0x1_4123_e4e0));
    assert_same!(blocking.stop_distance(&temper, striker), scene.ask(game, 0x1_4123_e550));
    assert_same!(blocking.time(&temper), scene.ask(game, 0x1_4123_e5c0));
    assert_same!(blocking.parry_chance(&temper, style, since_helpless), scene.ask(game, 0x1_4123_e780));

    let bashing: Bashing = game.settings(settings);
    let bash_target = if scene.target_recoils() {
        BashTarget::Recoiling
    } else if target.is_power_attacking {
        BashTarget::PowerAttacking
    } else if target.is_attacking {
        BashTarget::Attacking
    } else if target.is_blocking && target.strikes {
        BashTarget::Blocking
    } else {
        BashTarget::Ready
    };
    assert_same!(bashing.factor(style, bash_target), scene.ask(game, 0x1_4123_e6c0));
    assert_same!(bashing.chance(&temper, style, bash_target), scene.ask(game, 0x1_4123_e600));
    assert_same!(bashing.offensive_chance(&temper, style, bash_target), scene.ask(game, 0x1_4123_e660));
    Ok(())
}

/// The choice of an attack, for power attacks and others.
fn choice(game: &Game, scene: &Scene) -> TestCaseResult {
    /// Where the data of an attack has its chance and its flags.
    const CHANCE: usize = 0x1c / 4;
    const FLAGS: usize = 0x28 / 4;
    const POWER_ATTACK: u32 = 1 << 2;

    let target = &scene.target.answers;
    let guard = if target.is_helpless {
        Guard::Helpless
    } else if target.is_blocking && target.strikes {
        Guard::Blocking
    } else {
        Guard::Open
    };
    let chance = scene.fighter.answers.loss;
    for is_power_attack in [false, true] {
        let mut attack = [0u32; 0x40 / 4];
        attack[CHANCE] = chance.to_bits();
        attack[FLAGS] = if is_power_attack { POWER_ATTACK } else { !POWER_ATTACK };
        // SAFETY: the signature of `CalcAttackChance`, which reads these two numbers of the attack.
        let original = unsafe {
            type Function = unsafe extern "win64" fn(*const Person, *const Person, &[u32; 0x10]) -> f32;
            game.function::<Function>(0x1_4123_e160)(&raw const *scene.fighter, &raw const *scene.target, &attack)
        };
        assert_same!(choice_chance(&scene.style.melee, chance, is_power_attack, guard), original);
    }
    Ok(())
}
