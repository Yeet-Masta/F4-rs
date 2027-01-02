//! Attacking with magic, and healing oneself.

use std::ffi::c_void;

use f4_ai::combat::formulas::{
    casting::{ConcentrationCast, Healing, ImmediateCast},
    temper::Restraint,
};
use f4_oracle::{
    assert_same,
    game::Game,
    stand_ins::{Kind, value},
};
use proptest::test_runner::TestCaseResult;

use crate::{same_random_numbers, scene::Scene};

/// A spell, of which the game only asks how long it charges.
#[repr(C)]
struct Spell {
    functions: *const [*const c_void; 121],
    charge_time: f32,
}

extern "win64" fn charge_time(spell: &Spell) -> f32 {
    spell.charge_time
}

pub fn compare(game: &Game, scene: &Scene, settings: u32) -> TestCaseResult {
    let temper = scene.temper(&game.settings::<Restraint>(settings));
    let mut random = game.random(settings);

    let cast: ImmediateCast = game.settings(settings);
    let own = &scene.fighter.answers;
    assert_same!(cast.chance(&temper), scene.ask(game, 0x1_4123_d8c0));
    let hold_time = cast.hold_time(&temper, own.extents, own.distance_squared, &mut random);
    assert_same!(hold_time, scene.ask(game, 0x1_4123_d8f0));

    let cast: ConcentrationCast = game.settings(settings);
    assert_same!(cast.chance(&temper), scene.ask(game, 0x1_4123_d9a0));
    let spell = Spell { functions: &[charge_time as *const c_void; 121], charge_time: own.loss };
    let health = Kind::Plain;
    // SAFETY: the signatures of functions that take the fighter and a spell, or the fighter and an actor value. Of a
    // spell, they only call the function for the time to charge.
    unsafe {
        type OfSpell = unsafe extern "win64" fn(*const crate::scene::Person, &Spell) -> f32;
        let ask = |address| game.function::<OfSpell>(address)(&raw const *scene.fighter, &spell);
        assert_same!(cast.cast_time(&temper, spell.charge_time, &mut random), ask(0x1_4123_d9d0));
        assert_same!(cast.wait(&temper, spell.charge_time, &mut random), ask(0x1_4123_da30));

        type OfValue = unsafe extern "win64" fn(*const crate::scene::Person, *const c_void) -> f32;
        let healing: Healing = game.settings(settings);
        let restore = |value| {
            game.function::<OfValue>(0x1_4123_daa0)(&raw const *scene.fighter, game.actor_value(value, health).cast())
        };
        assert_same!(healing.health_part(&temper), restore(value::HEALTH));
        assert_same!(0.0, restore(value::ACTION_POINTS));
        let pause = |value| {
            let function: unsafe extern "win64" fn(*const c_void) -> f32 = game.function(0x1_4123_db00);
            function(game.actor_value(value, health).cast())
        };
        assert_same!(healing.pause(), pause(value::HEALTH));
        assert_same!(0.0, pause(value::ACTION_POINTS));
    }
    same_random_numbers(game, &mut random)
}
