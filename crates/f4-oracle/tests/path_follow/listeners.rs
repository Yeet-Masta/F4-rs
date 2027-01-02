//! Those who wait for paths.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_navigation::follow::listeners::{Answer, Listeners};
use f4_oracle::game::game;
use proptest::prelude::*;

use crate::{
    cases,
    original::{Choices, call},
    solution::{Address, forget_memory, get, memory},
};

thread_local! {
    static ANSWERS: RefCell<Vec<Answer>> = const { RefCell::new(Vec::new()) };
}

/// Tells all who listen about a `BSPathEvent`.
unsafe extern "win64" fn notify(_: Address, event: Address) {
    ANSWERS.with_borrow_mut(|answers| answers.push(Answer { listener: get(event, 0), is_found: get(event, 4) }));
}

proptest! {
    #![proptest_config(cases(300, 10_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn answers_about_paths_are_the_same(seed: u32) {
        forget_memory();
        let mut game = game();
        // SAFETY: the stand-in has the signature of the original, which only tells others.
        unsafe { game.replace(0x1_4253_3e20, notify as *const c_void) };
        let mut choices = Choices(Random::new(seed));
        let manager = memory(0xa0);
        call!(game, 0x1_4253_29c0, (Address) -> Address, manager);
        let mut ours = Listeners::default();
        let requests = [(); 12].map(|()| memory(0x10));
        for _ in 0..choices.0.below(60) {
            let request = requests[choices.0.below(12) as usize];
            if choices.one_in(3) {
                let is_found = choices.one_in(2);
                ANSWERS.take();
                call!(game, 0x1_4253_2d60, (Address, Address, bool), manager, request, is_found);
                prop_assert_eq!(ours.answer(&request, is_found), ANSWERS.take());
            } else {
                let theirs = call!(game, 0x1_4253_2b80, (Address, Address) -> u32, manager, request);
                prop_assert_eq!(ours.add(request), theirs);
            }
        }
        call!(game, 0x1_4253_2a80, (Address), manager);
    }
}
