//! Floating point numbers for tests of formulas.

use proptest::{num, prelude::*};

/// Numbers as formulas get them: mostly of ordinary size, but also 0, 1, infinite and undefined ones.
pub fn number() -> impl Strategy<Value = f32> + Copy {
    #[derive(Clone, Copy, Debug)]
    struct Number;

    impl Strategy for Number {
        type Tree = <BoxedStrategy<f32> as Strategy>::Tree;
        type Value = f32;

        fn new_tree(&self, runner: &mut proptest::test_runner::TestRunner) -> proptest::strategy::NewTree<Self> {
            prop_oneof![
                8 => 0.0f32..500.0,
                4 => 0.0f32..1.0,
                2 => -500.0f32..0.0,
                2 => 0.0f32..100_000.0,
                2 => prop_oneof![Just(0.0f32), Just(1.0), Just(-1.0), Just(100.0)],
                1 => num::f32::ANY,
            ]
            .boxed()
            .new_tree(runner)
        }
    }
    Number
}

/// Whether two numbers have the same bits, or are both undefined: which NaN comes out of a formula is
/// not defined in either language.
pub fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}
