//! `f4_core::formulas::combat` against `CombatFormulas.cpp`.

use std::hint::black_box;

use f4_core::formulas::combat::{Target, TargetScoring};
use proptest::{num, prelude::*};

/// The values the C++ gives these settings when it defines them.
const SCORING: TargetScoring =
    TargetScoring { vulnerability: 0.1, relative_damage: 100.0, min_distance: 400.0, distance_falloff: 0.5 };

/// The globals the C++ reads. In the game they are settings and constants in the executable.
mod game_globals {
    use super::SCORING;

    #[unsafe(no_mangle)]
    static fCombatVulnerabilityMod_uValue_str: f32 = SCORING.vulnerability;
    #[unsafe(no_mangle)]
    static fCombatRelativeDamageMod_uValue_str: f32 = SCORING.relative_damage;
    #[unsafe(no_mangle)]
    static fCombatDistanceMin_uValue_str: f32 = SCORING.min_distance;
    #[unsafe(no_mangle)]
    static fCombatDamageScale_uValue_str: f32 = SCORING.distance_falloff;
    #[unsafe(no_mangle)]
    static real_3c23d70a: f32 = f32::from_bits(0x3c23_d70a);
    #[unsafe(no_mangle)]
    static real_3f800000: f32 = f32::from_bits(0x3f80_0000);
}

unsafe extern "C" {
    #[link_name = "_ZN39ns_CombatFormulas_GetInitialTargetValue36CombatFormulas_GetInitialTargetValueEfffff"]
    fn cpp_initial_score(base: f32, current: f32, own: f32, damage: f32, distance: f32) -> f32;
}

/// Compares both versions bit for bit: the original file was built with strict floating point.
fn assert_same_score(target: Target, own_base_health: f32) {
    let Target { base_health, current_health, damage, distance } = target;
    // SAFETY: the function only reads its arguments and the statics above.
    let cpp = unsafe { cpp_initial_score(base_health, current_health, own_base_health, damage, distance) };
    // The game knows its settings only when it runs. Here the compiler would see that the exponent
    // is 0.5 and take a square root instead, which can differ in the last bit.
    let rust = black_box(SCORING).initial_score(target, own_base_health);
    // Which NaN comes out is not defined in either language.
    let same = rust.to_bits() == cpp.to_bits() || rust.is_nan() && cpp.is_nan();
    assert!(same, "rust {rust}, C++ {cpp}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn initial_score_matches(
        base_health in 1.0f32..5_000.0,
        health_left in 0.0f32..=1.0,
        own_base_health in 1.0f32..5_000.0,
        damage in 0.0f32..1_000.0,
        distance in 0.0f32..20_000.0,
    ) {
        let current_health = base_health * health_left;
        assert_same_score(Target { base_health, current_health, damage, distance }, own_base_health);
    }

    /// Zero, negative, infinite and undefined numbers too.
    #[test]
    fn initial_score_matches_for_any_numbers(
        [base_health, current_health, own_base_health, damage, distance] in [num::f32::ANY; 5],
    ) {
        assert_same_score(Target { base_health, current_health, damage, distance }, own_base_health);
    }
}
