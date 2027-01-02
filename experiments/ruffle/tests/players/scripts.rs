//! Whole conversations, in which a made-up game fills the menus: every page of the Pip-Boy, a container, saves, and a
//! message in the HUD.

use f4_oracle::{
    player::{Controls, Script, Step},
    scaleform::{Files, MENUS, scripts},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::GAME,
};

use super::{errors, lone_calls, surprises};

/// Holds a conversation with both players, and compares all at each look. Gives how often that was, and how many things
/// there were at most.
fn play(script: &Script) -> (usize, usize) {
    let files = Files::open(&GAME);
    let menu = MENUS.iter().find(|menu| menu.name == script.menu).unwrap();
    let mut looks = 0;
    let mut most = 0;
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open_menu_with(scaleform, &files, menu, &script.opening).unwrap();
        for step in &script.steps {
            both.step(step);
            if *step == Step::Look {
                looks += 1;
                most = most.max(both.shown().0);
                assert_eq!(surprises(&mut both), Vec::<String>::new(), "look {looks} at {}", script.menu);
                assert_eq!(
                    lone_calls(&mut both),
                    [const { Vec::<String>::new() }; 2],
                    "look {looks} at {}",
                    script.menu
                );
                let [game, ruffle] = errors(&mut both);
                assert_eq!(game, ruffle, "look {looks} at {}", script.menu);
            }
        }
    });
    (looks, most)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn every_tab_of_the_pipboy_is_the_same() {
    let tabs = scripts::PAGES.iter().map(|(_, tabs)| tabs.len()).sum::<usize>();
    for controls in [Controls::MouseAndKeyboard, Controls::Gamepad] {
        let (looks, most) = play(&scripts::pipboy(controls));
        assert_eq!(looks, tabs);
        assert!(most > 300, "only {most} things");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_container_is_the_same() {
    assert_eq!(play(&scripts::container()).0, 2);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn saves_are_the_same() {
    assert!(play(&scripts::saves()).0 > 0);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_message_in_the_hud_is_the_same() {
    assert_eq!(play(&scripts::hud()).0, 2);
}
