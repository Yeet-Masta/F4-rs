//! `f4_core::random` against the game.

use f4_core::random::{Random, fixed_unit};
use f4_oracle::game::{Game, game};
use proptest::{prelude::*, sample::Index};

/// One request for a random number, with its arguments.
#[derive(Clone, Copy, Debug)]
enum Draw {
    Number,
    Unit,
    SignedUnit,
    Angle,
    SignedAngle,
    Between(f32, f32),
    IntegerBetween(i32, i32),
    Below(u32),
    IndexBetween(u32, u32),
}

fn draw() -> impl Strategy<Value = Draw> {
    let float = -1e6f32..1e6;
    prop_oneof![
        Just(Draw::Number),
        Just(Draw::Unit),
        Just(Draw::SignedUnit),
        Just(Draw::Angle),
        Just(Draw::SignedAngle),
        (float.clone(), float).prop_map(|(min, max)| Draw::Between(min, max)),
        (any::<i32>(), any::<i32>()).prop_map(|(min, max)| Draw::IntegerBetween(min, max)),
        prop_oneof![0u32..5, any::<u32>()].prop_map(Draw::Below),
        (0u32..100, prop_oneof![0u32..100, any::<u32>()]).prop_map(|(min, max)| Draw::IndexBetween(min, max)),
    ]
}

/// The bits of the number, as whole numbers and floats come mixed.
fn draw_from_rust(random: &mut Random, draw: Draw) -> u32 {
    match draw {
        Draw::Number => random.number(),
        Draw::Unit => random.unit().to_bits(),
        Draw::SignedUnit => random.signed_unit().to_bits(),
        Draw::Angle => random.angle().to_bits(),
        Draw::SignedAngle => random.signed_angle().to_bits(),
        Draw::Between(min, max) => random.between(min, max).to_bits(),
        Draw::IntegerBetween(min, max) => random.integer_between(min, max) as u32,
        Draw::Below(count) => random.below(count),
        Draw::IndexBetween(min, max) => random.index_between(min, max),
    }
}

fn draw_from_game(game: &Game, draw: Draw) -> u32 {
    type Number = unsafe extern "win64" fn() -> u32;
    type Float = unsafe extern "win64" fn() -> f32;
    // SAFETY: the signatures of `BSRandom`'s functions.
    unsafe {
        match draw {
            Draw::Number => game.function::<Number>(0x141b12cf0)(),
            Draw::Unit => game.function::<Float>(0x141b12ec0)().to_bits(),
            Draw::SignedUnit => game.function::<Float>(0x141b12f30)().to_bits(),
            Draw::Angle => game.function::<Float>(0x141b12f80)().to_bits(),
            Draw::SignedAngle => game.function::<Float>(0x141b12fd0)().to_bits(),
            Draw::Between(min, max) => {
                game.function::<unsafe extern "win64" fn(f32, f32) -> f32>(0x141b12e50)(min, max).to_bits()
            }
            Draw::IntegerBetween(min, max) => {
                game.function::<unsafe extern "win64" fn(i32, i32) -> u32>(0x141b12de0)(min, max)
            }
            Draw::Below(count) => game.function::<unsafe extern "win64" fn(u32) -> u32>(0x141b12c80)(count),
            Draw::IndexBetween(min, max) => {
                game.function::<unsafe extern "win64" fn(u32, u32) -> u32>(0x141b12d20)(min, max)
            }
        }
    }
}

fn seed_game(game: &Game, seed: u32) {
    // SAFETY: the signature of `BSRandom::Init`.
    unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x141b12b10)(seed) };
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// Long enough for the generator to make new numbers from the old ones, after 624 of them.
    #[test]
    #[ignore = "needs the game's executable"]
    fn sequences_match(seed in prop_oneof![0u32..3, any::<u32>()], draws in prop::collection::vec(draw(), 1500)) {
        let game = game();
        seed_game(&game, seed);
        let mut random = Random::new(seed);
        for (index, draw) in draws.into_iter().enumerate() {
            prop_assert_eq!(draw_from_rust(&mut random, draw), draw_from_game(&game, draw), "{:?} at {}", draw, index);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn fixed_numbers_match(index: Index) {
        let index = index.index(2000);
        let game = game();
        seed_game(&game, 5);
        // SAFETY: the signature of `BSRandom::Float0To1Seed`.
        let original = unsafe { game.function::<unsafe extern "win64" fn(i32) -> f32>(0x141b12f10)(index as i32) };
        prop_assert_eq!(fixed_unit(index).to_bits(), original.to_bits());
    }
}
