//! `f4_core::formulas::magic` against the game.

use f4_core::formulas::magic::{
    CastingCost, DualCasting, EffectCost, EffectSize, GrowingEffects, Infection, Ingredients, SoulLevels,
    SpellExplosion, Taper,
};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number},
    stand_ins::{ActorValueInfo, Kind, Values, value},
};
use proptest::prelude::*;

type Float1 = unsafe extern "win64" fn(f32) -> f32;

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn costs(
        seed: u32,
        [base_cost, magnitude] in [number(); 2],
        area in -5i32..100,
        duration in -5i32..1000,
        concentration: bool,
        aimed: bool,
        skill in -10i32..200,
        is_player: bool,
    ) {
        type Cost = unsafe extern "win64" fn(f32, i32, i32, f32, bool, bool) -> f32;

        let game = game();
        let cost: EffectCost = game.settings(seed);
        let casting: CastingCost = game.settings(seed);
        let duration_that_counts = (!concentration).then_some(duration);
        let size = EffectSize { base_cost, area, duration: duration_that_counts, magnitude, aimed };
        // SAFETY: the signatures of `GetMagicEffectCost` and `AdjustMagicSpellCost`.
        unsafe {
            assert_same!(
                cost.of(size),
                game.function::<Cost>(0x140665c90)(base_cost, area, duration, magnitude, aimed, concentration)
            );
            let with_skill: unsafe extern "win64" fn(&Values, f32, i32) -> f32 = game.function(0x140665d50);
            assert_same!(
                casting.with_skill(base_cost, skill, is_player),
                with_skill(&Values::new(is_player), base_cost, skill)
            );
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn explosion(
        seed: u32,
        skill in -10i32..200,
        radius in -10i32..1000,
        distance in number(),
        agility in 0i32..20,
    ) {
        let game = game();
        let explosion: SpellExplosion = game.settings(seed);
        // SAFETY: the signature of `CheckExplosionStrength`.
        let original = unsafe {
            game.function::<unsafe extern "win64" fn(i32, i32, f32, i32) -> f32>(0x140665e10)(
                skill, radius, distance, agility,
            )
        };
        assert_same!(explosion.strength(skill, radius, distance, agility), original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn ingredients(seed: u32, skill in number(), strength in 0.0f32..1000.0, cost in -5i32..1000) {
        let game = game();
        let ingredients: Ingredients = game.settings(seed);
        // SAFETY: the signatures of `GetWortcraftEffectStrength` and `CalcWortcraftMagnitude`.
        unsafe {
            assert_same!(ingredients.strength(skill), game.function::<Float1>(0x140665ef0)(skill));
            let magnitude: unsafe extern "win64" fn(f32, i32) -> i32 = game.function(0x140665f20);
            prop_assert_eq!(ingredients.magnitude(strength, cost), magnitude(strength, cost));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn infection(seed: u32, resistance in prop_oneof![-50i32..150, any::<i32>()]) {
        let game = game();
        let infection: Infection = game.settings(seed);
        // SAFETY: the signature of `CalcDiseaseTransferChance`.
        let original =
            unsafe { game.function::<unsafe extern "win64" fn(i32) -> f32>(0x140665fc0)(resistance) };
        assert_same!(infection.chance(resistance), original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn growth(seed: u32, maximum in number(), skill in number()) {
        type Rate = unsafe extern "win64" fn(*const ActorValueInfo, f32, f32) -> f32;

        let game = game();
        let growing: GrowingEffects = game.settings(seed);
        let ward = game.actor_value(value::WARD_POWER, Kind::Plain);
        let other = game.actor_value(value::HEALTH, Kind::Plain);
        // SAFETY: the signature of `CalcAccumulatingModifierEffectRate`.
        unsafe {
            let rate: Rate = game.function(0x140665ff0);
            assert_same!(growing.ward_rate(maximum, skill), rate(ward, maximum, skill));
            assert_same!(growing.rate, rate(other, maximum, skill));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn taper(
        [magnitude, duration, weight] in [number(); 3],
        remaining in prop_oneof![0.0f32..20.0, number()],
        curve in prop_oneof![Just(0.0f32), Just(1.0), -2.0f32..4.0],
    ) {
        let game = game();
        // SAFETY: the signature of `CalcActiveEffectMagnitude`.
        let original = unsafe {
            let function: unsafe extern "win64" fn(f32, f32, f32, f32, f32) -> f32 = game.function(0x140666060);
            function(magnitude, remaining, duration, weight, curve)
        };
        assert_same!(Taper { duration, weight, curve }.magnitude(magnitude, remaining), original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn dual_casting(seed: u32, input in number()) {
        type OfCaster = unsafe extern "win64" fn(usize, f32) -> f32;

        let game = game();
        let dual: DualCasting = game.settings(seed);
        // SAFETY: the signatures of three functions, which ignore the caster.
        unsafe {
            assert_same!(dual.charge_time(input), game.function::<OfCaster>(0x140666100)(0, input));
            assert_same!(dual.effect_factor(input), game.function::<OfCaster>(0x140666120)(0, input));
            assert_same!(dual.cost(input), game.function::<OfCaster>(0x140666140)(0, input));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn souls(seed: u32, level in prop_oneof![0u32..30, any::<u32>()], is_person: bool) {
        let game = game();
        let levels: SoulLevels = game.settings(seed);
        // SAFETY: the signature of `GetActorSoulLevel`.
        let original =
            unsafe { game.function::<unsafe extern "win64" fn(u32, bool) -> i32>(0x140666160)(level, is_person) };
        // The game's numbers start with 1.
        prop_assert_eq!(levels.soul(level, is_person) as i32 + 1, original);
    }
}
