//! `f4_core::formulas` for combat against the game.

use f4_core::formulas::{
    archery::Bow,
    combat::{Reach, Target, TargetScoring},
    damage::{BlockedWith, Blocking, Resistances, SkillDamage, part_let_through_percentage},
    explosions::{Falloff, GrenadeFuse},
    hits::{BlockCost, DeathForce, Dismemberment, Knockback, Knockdown, LimbChances, LimbFate, ScreenBlood},
};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number},
    stand_ins::{Kind, Values, value},
};
use proptest::prelude::*;

type Float1 = unsafe extern "win64" fn(f32) -> f32;
type Float3 = unsafe extern "win64" fn(f32, f32, f32) -> f32;
type Float4 = unsafe extern "win64" fn(f32, f32, f32, f32) -> f32;

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn target_score(
        seed: u32,
        [base_health, current_health, own_base_health, damage, distance] in [number(); 5],
    ) {
        let game = game();
        let rust = game.settings::<TargetScoring>(seed)
            .initial_score(Target { base_health, current_health, damage, distance }, own_base_health);
        // SAFETY: the signature of `CombatFormulas::GetInitialTargetValue`.
        let original = unsafe {
            let function: unsafe extern "win64" fn(f32, f32, f32, f32, f32) -> f32 = game.function(0x1406608f0);
            function(base_health, current_health, own_base_health, damage, distance)
        };
        assert_same!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn reach_and_random_numbers(seed: u32, a in number(), b in number(), equal in prop::bool::weighted(0.1)) {
        let game = game();
        let reach: Reach = game.settings(seed);
        let b = if equal { a } else { b };
        let mut random = game.random(seed);
        // SAFETY: the signatures of `CalcWeaponReach` and `GetRandomBetween`.
        unsafe {
            assert_same!(reach.distance(a), game.function::<Float1>(0x14065fff0)(a));
            for (a, b) in [(a, b), (b, a), (a, 1.0)] {
                let between: unsafe extern "win64" fn(f32, f32) -> f32 = game.function(0x1406606a0);
                assert_same!(random.between_any_order(a, b), between(a, b));
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn bow(seed: u32, a in number(), b in number()) {
        /// Whether the game has worked out how much each step of weapon speed slows arrows. It does
        /// that once, from the settings at that time.
        const LOSS_IS_KNOWN: usize = 0x1459dc2d4;

        let game = game();
        let bow: Bow = game.settings(seed);
        // SAFETY: the signatures of three functions of `CombatFormulas`, and a number of the game.
        unsafe {
            assert_same!(bow.power(a, b), game.function::<Float3>(0x140660720)(a, b, 0.0));
            assert_same!(bow.speed_from_power(a), game.function::<Float1>(0x140660790)(a));
            *game.global::<u32>(LOSS_IS_KNOWN) = 0;
            assert_same!(bow.speed_from_bow(a), game.function::<Float1>(0x1406607d0)(a));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn explosions([inner_radius, outer_radius, a, b] in [number(); 4]) {
        let game = game();
        let falloff = Falloff { inner_radius, outer_radius };
        // SAFETY: the signatures of three functions of `CombatFormulas`.
        unsafe {
            assert_same!(falloff.power(a), game.function::<Float3>(0x140660af0)(inner_radius, outer_radius, a));
            assert_same!(
                falloff.distance_of_power(a),
                game.function::<Float3>(0x140660b30)(inner_radius, outer_radius, a)
            );
            assert_same!(
                falloff.distance_of_damage(a, b),
                game.function::<Float4>(0x140660b60)(inner_radius, outer_radius, a, b)
            );
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn grenade_fuse(seed: u32) {
        let game = game();
        let rust = game.settings::<GrenadeFuse>(seed).time_after_impact();
        // SAFETY: the signature of `CombatFormulas::GetGrenadeBounceTime`, which ignores its argument.
        assert_same!(rust, unsafe { game.function::<unsafe extern "win64" fn() -> f32>(0x140660ba0)() });
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn skill_damage(seed: u32, skill in number(), is_player: bool) {
        let game = game();
        let rust = game.settings::<SkillDamage>(seed).factor(skill, is_player);
        let actor = Values::new(is_player);
        // SAFETY: the signature of `CombatFormulas::GetDamageSkillMultiplier`.
        let original = unsafe {
            game.function::<unsafe extern "win64" fn(&Values, f32) -> f32>(0x14065ef90)(&actor, skill)
        };
        assert_same!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn blocking(
        seed: u32,
        [rating, skill, perks] in [number(); 3],
        weapon: bool,
        hands: bool,
        power_attack: bool,
    ) {
        let game = game();
        let with = if weapon || hands { BlockedWith::WeaponOrHands } else { BlockedWith::Shield { perks } };
        let rust = game.settings::<Blocking>(seed).part_blocked(with, rating, skill, power_attack);
        // SAFETY: the signature of `CombatFormulas::CalcBlock`.
        let original = unsafe {
            let function: unsafe extern "win64" fn(f32, f32, f32, bool, bool, bool) -> f32 = game.function(0x14065ff70);
            function(rating, skill, perks, weapon, hands, power_attack)
        };
        assert_same!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn resistances(seed: u32, damage in number(), points in number(), which in 0usize..10) {
        let game = game();
        let all: Resistances = game.settings(seed);
        let (info, resistance) = match which {
            0 => (game.actor_value(value::DAMAGE_RESISTANCE, Kind::Resistance), Some(all.physical)),
            1 => (game.actor_value(value::FIRE_RESISTANCE, Kind::Resistance), Some(all.fire)),
            2 => (game.actor_value(value::FROST_RESISTANCE, Kind::Resistance), Some(all.frost)),
            3 => (game.actor_value(value::ENERGY_RESISTANCE, Kind::Resistance), Some(all.energy)),
            4 => (game.actor_value(value::ELECTRICAL_RESISTANCE, Kind::Resistance), Some(all.electric)),
            5 => (game.actor_value(value::RAD_INGESTION_RESISTANCE, Kind::Resistance), Some(all.radiation)),
            6 => (game.actor_value(value::RAD_EXPOSURE_RESISTANCE, Kind::Resistance), Some(all.radiation)),
            7 => (game.actor_value(value::POISON_RESISTANCE, Kind::Resistance), Some(all.poison)),
            8 => (game.actor_value(value::FIRE_RESISTANCE, Kind::PercentageResistance), None),
            _ => (game.actor_value(value::HEALTH, Kind::Resistance), None),
        };
        let rust = match resistance {
            Some(resistance) => resistance.part_let_through(damage, points),
            None => part_let_through_percentage(points),
        };
        // SAFETY: the signature of `CombatFormulas::CalcResistedPercentage`.
        let original = unsafe {
            game.function::<unsafe extern "win64" fn(*const _, f32, f32) -> f32>(0x14065fbe0)(info, damage, points)
        };
        assert_same!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn knockdown(
        seed: u32,
        damage in -20i32..400,
        health in number(),
        full_health in number(),
        just_kills in prop::bool::weighted(0.1),
    ) {
        let health = if just_kills { damage as f32 } else { health };
        let game = game();
        let knockdown: Knockdown = game.settings(seed);
        let mut random = game.random(seed);
        game.actor_value(value::HEALTH, Kind::Plain);
        let mut actor = Values::new(false);
        actor.now[value::HEALTH] = health;
        actor.base[value::HEALTH] = full_health;
        for _ in 0..4 {
            // SAFETY: the signature of `CombatFormulas::CheckKnockdown`.
            let original =
                unsafe { game.function::<unsafe extern "win64" fn(&Values, i32) -> bool>(0x140660500)(&actor, damage) };
            prop_assert_eq!(knockdown.happens(damage, health, full_health, &mut random), original);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn knockback(seed: u32, damage: i32) {
        let game = game();
        let rust = game.settings::<Knockback>(seed).speed(damage);
        // SAFETY: the signature of `CombatFormulas::GetKnockbackSpeed`, which ignores the actor.
        let original =
            unsafe { game.function::<unsafe extern "win64" fn(usize, i32) -> f32>(0x140660660)(0, damage) };
        assert_same!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn death_force(seed: u32, damage in number(), ranged: bool) {
        let game = game();
        let rust = game.settings::<DeathForce>(seed).of(damage, ranged);
        // SAFETY: the signature of `CombatFormulas::GetDeathForce`.
        let original =
            unsafe { game.function::<unsafe extern "win64" fn(f32, bool) -> f32>(0x140660850)(damage, ranged) };
        assert_same!(rust, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn dismemberment(
        seed: u32,
        [explode, sever, explode_bonus] in [-20i32..200, -20..200, -20..200],
        explode_as_is: bool,
        factor in 0.0f32..2.0,
        hit_behavior in 0u32..4,
        own_instance: bool,
    ) {
        /// Where a weapon and its instance data say what their hits do.
        const HIT_BEHAVIOR: [usize; 2] = [0x2b0 / 4, 0x118 / 4];

        let game = game();
        let dismemberment: Dismemberment = game.settings(seed);
        let mut random = game.random(seed);
        let mut weapon = [0u32; 0x400 / 4];
        let mut instance = [0u32; 0x400 / 4];
        if own_instance {
            instance[HIT_BEHAVIOR[1]] = hit_behavior;
        } else {
            weapon[HIT_BEHAVIOR[0]] = hit_behavior;
        }
        let object = [&raw const weapon, if own_instance { &raw const instance } else { std::ptr::null() }];
        let insist =
            [None, Some(LimbFate::Severed), Some(LimbFate::Exploded), Some(LimbFate::Whole)][hit_behavior as usize];
        for _ in 0..4 {
            let chances = LimbChances { explode, sever, explode_bonus, explode_as_is, factor };
            let rust = dismemberment.decide(chances, insist, &mut random);
            let (mut severed, mut exploded) = (true, true);
            // SAFETY: the signature of `CombatFormulas::CheckDismemberOrExplode`, which ignores the actor
            // and only reads one number of the weapon or of its instance data.
            unsafe {
                type Function = unsafe extern "win64" fn(
                    usize, *const [*const [u32; 0x100]; 2], i32, i32, i32, bool, f32, &mut bool, &mut bool,
                );
                let function: Function = game.function(0x1406609c0);
                function(
                    0, &object, explode, sever, explode_bonus, explode_as_is, factor, &mut severed, &mut exploded,
                );
            }
            prop_assert_eq!((rust == LimbFate::Severed, rust == LimbFate::Exploded), (severed, exploded));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn screen_blood(seed: u32, damage in -100.0f32..2_000.0) {
        let game = game();
        let blood: ScreenBlood = game.settings(seed);
        let mut random = game.random(seed);
        // SAFETY: the signature of `CombatFormulas::GetScreenSplatterCount`.
        let original = unsafe { game.function::<unsafe extern "win64" fn(f32) -> i32>(0x140660c80)(damage) };
        prop_assert_eq!(blood.splatters(damage, &mut random) as i32, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn block_cost(seed: u32, damage in number(), part_blocked in number(), stagger in 0u32..5) {
        /// Where the data of a hit has these numbers.
        const DAMAGE: usize = 0x94 / 4;
        const PART_BLOCKED: usize = 0xa0 / 4;
        const STAGGER: usize = 0xac / 4;

        let game = game();
        let rust = game.settings::<BlockCost>(seed).action_points(damage, part_blocked, stagger);
        let mut hit = [0u32; 0xe0 / 4];
        hit[DAMAGE] = damage.to_bits();
        hit[PART_BLOCKED] = part_blocked.to_bits();
        hit[STAGGER] = stagger;
        // SAFETY: the signature of `CombatFormulas::CalcBlockActionPointsDrain`.
        let original = unsafe { game.function::<unsafe extern "win64" fn(&[u32; 0x38]) -> f32>(0x1406604c0)(&hit) };
        assert_same!(rust, original);
    }
}
