//! The main menu, as the game has it and ours, side by side.

use f4_core::random::Random;
use f4_ui::menus::main::{self, MainMenu};

use super::{
    border::{Hand, World},
    pause::{Pair, Step, any_world, entries, entry, games, many_saves, with_both},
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

/// `Accept` also reaches the list, where it would choose the first entry.
#[test]
#[ignore = "needs the game's executable and files"]
fn any_key_ends_the_first_picture() {
    let mut random = Random::new(3);
    for (key, is_first) in [("Accept", true), ("Accept", false), ("Cancel", true), ("Jump", false)] {
        let world = World { has_begun: false, ..any_world(&mut random) };
        with_pair(is_first, world, 0, |pair| {
            // The video with which the program begins has to end first.
            for _ in 0..2 {
                pair.frames(160);
                pair.step(&Step::Act(key));
            }
            pair.frames(2);
            for _ in 0..2 {
                entry(entries::CONTINUE).iter().for_each(|step| pair.step(step));
                pair.step(&Step::ToMainPage);
            }
        });
    }
}

/// Going on with the newest save, which may be broken or not there at all.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_newest_save_goes_on_if_it_can() {
    let mut random = Random::new(4);
    for (problem, count) in [(0, 3), (1, 3), (2, 3), (0, 0)] {
        let mut world = World { has_begun: true, has_data: true, played: 0, ..any_world(&mut random) };
        world.saves = many_saves(&mut random, count);
        world.saves.iter_mut().for_each(|save| save.problem = problem);
        with_pair(false, world, 0, |pair| {
            pair.frames(3);
            pair.step(&Step::Hand(Hand::Call("ContinueGame", Vec::new())));
            pair.frames(5);
            pair.step(&Step::Answer(0));
            pair.frames(5);
            let has_loaded = pair.heard.iter().any(|line| line.starts_with("load "));
            assert_eq!(has_loaded, problem != 1 && count > 0, "{problem} {count}");
        });
    }
}
