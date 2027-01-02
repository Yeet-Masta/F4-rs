//! Shooting with guns.

use f4_ai::combat::formulas::{
    guns::{Accuracy, Gun, Gunfire, Purpose, Recoil, Reloading, Shooter, Target, first_reload},
    ranged::CloseShooting,
    temper::Restraint,
};
use f4_oracle::{assert_same, game::Game};
use proptest::{prop_assert_eq, test_runner::TestCaseResult};

use crate::{
    same_random_numbers,
    scene::{Person, Scene, Weapon},
};

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let own = &scene.fighter.answers;
    let weapon = &scene.weapon;
    let gun = &weapon.gun;
    let mut random = game.random(settings);

    let recoil: Recoil = game.settings(settings);
    let nearest = scene.fight.as_ref().map(|fight| fight.soon_distance[0]);
    let boldness = game.settings::<CloseShooting>(settings).boldness(&temper, nearest);
    let shooter = |gun: &Gun| Shooter {
        boldness,
        recoil: recoil.of(gun, scene.hold(), scene.injuries()),
        injuries: scene.injuries(),
        speed: own.speed,
    };
    let holder = shooter(gun);
    assert_same!(holder.recoil, scene.ask_weapon(game, 0x1_4124_02a0, weapon, 0));
    // SAFETY: the signature of `ShouldUseBurstFire`.
    let bursts = unsafe {
        let function: unsafe extern "win64" fn(&[usize; 2], f32) -> bool = game.function(0x1_4124_0a90);
        function(&weapon.instance, holder.recoil)
    };
    prop_assert_eq!(gun.needs_bursts(holder.recoil), bursts);

    let fire: Gunfire = game.settings(settings);
    assert_same!(fire.chance(boldness), scene.ask(game, 0x1_4123_f760));
    let waits = [(Purpose::Hit, 0x1_4123_f790), (Purpose::Suppress, 0x1_4123_f980)];
    for (purpose, address) in waits {
        assert_same!(fire.wait(gun, &holder, purpose, &mut random), scene.ask_weapon(game, address, weapon, 0));
    }
    let bursts = [(Purpose::Hit, 0x1_4123_fb70), (Purpose::Suppress, 0x1_4123_fdf0)];
    for (purpose, address) in bursts {
        let burst = fire.burst(gun, &holder, purpose, own.distance_squared, &mut random);
        assert_same!(burst, scene.ask(game, address));
    }
    assert_same!(fire.pause(gun, &holder, &mut random), scene.ask_weapon(game, 0x1_4124_0070, weapon, 0));

    let time_left =
        |weapon: &Weapon, hand: usize| fire.time_until_reload(&weapon.gun, &shooter(&weapon.gun), own.bullets[hand]);
    for hand in 0..2 {
        assert_same!(time_left(weapon, hand), scene.ask_weapon(game, 0x1_4124_06a0, weapon, hand));
    }
    let times = scene.items.iter().enumerate().map(|(hand, weapon)| time_left(weapon, hand));
    assert_same!(first_reload(times), scene.ask(game, 0x1_4124_0640));

    let reloading: Reloading = game.settings(settings);
    assert_same!(reloading.cover_chance(&temper), scene.ask(game, 0x1_4124_0610));
    accuracy(game, scene, settings)?;
    same_random_numbers(game, &mut random)
}

fn accuracy(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    type Function = unsafe extern "win64" fn(*const Person, *const Person, &[usize; 2]) -> f32;
    let accuracy: Accuracy = game.settings(settings);
    let (actor, object) = (&scene.target.answers, &scene.object.answers);
    let actor = Target::Actor { width: actor.width, height: actor.height };
    let object = Target::Object { ground_size: object.model_ground_size, height: object.model_height };
    let ask = |target: *const Person| {
        // SAFETY: the signature of `CalcRangedGunAccurateRange`, which may get no target.
        unsafe { game.function::<Function>(0x1_4124_03e0)(&raw const *scene.fighter, target, &scene.weapon.instance) }
    };
    let gun = &scene.weapon.gun;
    assert_same!(accuracy.range(gun, None), ask(std::ptr::null()));
    assert_same!(accuracy.range(gun, Some(actor)), ask(&raw const *scene.target));
    assert_same!(accuracy.range(gun, Some(object)), ask(&raw const *scene.object));
    Ok(())
}
