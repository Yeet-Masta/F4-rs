//! What menus do when the game opens them.

use f4_oracle::scaleform::{Files, MENUS};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::GAME,
};

use super::{FRAMES, errors, lone_calls, surprises};

/// These have scripts of an older kind, which the game does not run.
const NOT_OPENED: [&str; 2] = ["SafeZoneMenu", "TutorialMenu"];

#[test]
#[ignore = "needs the game's executable and files"]
fn menus_do_the_same_when_they_are_opened() {
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        for menu in &MENUS {
            let name = menu.name;
            let Ok(mut both) = Both::open_menu(scaleform, &files, menu) else {
                assert!(NOT_OPENED.contains(&name), "{name} cannot be opened");
                continue;
            };
            both.run(FRAMES);
            assert_eq!(surprises(&mut both), Vec::<String>::new(), "{name}");
            assert_eq!(lone_calls(&mut both), [const { Vec::<String>::new() }; 2], "{name}");
            let [game, ruffle] = both.take_files();
            assert_eq!(game, ruffle, "{name}");
            // Two clips of this menu ask an object for the variable `null`, which is no error for the game.
            let expected = if name == "CreationClubMenu" { 16 } else { 0 };
            let [game, ruffle] = errors(&mut both);
            assert_eq!(ruffle, game + expected, "{name}");
        }
    });
}
