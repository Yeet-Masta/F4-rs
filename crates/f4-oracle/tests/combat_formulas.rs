//! `f4_core::formulas::combat` against the game.

use f4_core::formulas::combat::{Target, TargetScoring};
use f4_oracle::{
    game::game,
    numbers::{number, same},
};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn initial_score(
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
        prop_assert!(same(rust, original), "{} here, {} in the game", rust, original);
    }
}
