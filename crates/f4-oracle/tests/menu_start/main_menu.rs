//! The main menu, as the game has it and ours, side by side.

use f4_core::random::Random;
use f4_ui::menus::main::{self, MainMenu};

use super::{
    border::World,
    pause::{Pair, Step, any_world, games, with_both},
    theirs::MAIN,
};

fn with_pair(is_first: bool, world: World, seed: u32, action: impl FnOnce(&mut Pair)) {
    with_both::<MainMenu>(MAIN, main::kind(), (main::opening(is_first), is_first), world, seed, action);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_main_menu_opens_the_same() {
    let mut random = Random::new(7);
    for (is_first, has_begun) in [(true, false), (false, false), (false, true)] {
        let world = World { has_begun, ..any_world(&mut random) };
        with_pair(is_first, world, 0, |pair| pair.frames(60));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn players_do_the_same_in_the_main_menu() {
    for seed in games(4) {
        let mut random = Random::new(seed);
        let (is_first, has_begun) = (random.below(2) == 0, random.below(2) == 0);
        let add_ons = std::array::from_fn(|_| [random.below(4) != 0, random.below(3) != 0]);
        let world = World { has_begun, played: 0, add_ons, ..any_world(&mut random) };
        with_pair(is_first && !has_begun, world, seed, |pair| {
            pair.frames(3 + random.below(200));
            for _ in 0..3 {
                pair.step(&Step::Act("Accept"));
                pair.frames(10);
            }
            pair.play(&mut random);
        });
    }
}
