//! Whole menus: what they do when the game opens them, in conversations, and when somebody uses mouse and keyboard.

use f4_oracle::{
    player::{Action, Call, Controls, Data, Input, Opening, Script, Shown, Step, Target},
    scaleform::{
        Files, MENUS, Menu,
        scripts::{self, PAGES},
    },
};

use crate::both::{ARCHIVES, Both, HAS_FONTS, with_scaleform};

/// How long a movie runs before it is looked at, in frames of the game.
const FRAMES: u32 = 30;

/// These have scripts of an older kind, which the game does not run.
const NOT_OPENED: [&str; 2] = ["SafeZoneMenu", "TutorialMenu"];

fn menu(name: &str) -> &'static Menu {
    MENUS.iter().find(|menu| menu.name == name).unwrap_or_else(|| panic!("no menu {name}"))
}

/// Without fonts, the Pip-Boy has an error in our player: it looks for a letter that has no place.
fn is_checked(menu: &Menu) -> bool {
    HAS_FONTS || menu.name != "PipboyMenu"
}

#[test]
#[ignore = "needs the game's executable and files"]
fn menus_do_the_same_when_they_are_opened() {
    let files = Files::open(&ARCHIVES);
    let mut count = 0;
    with_scaleform(&files, |scaleform| {
        for menu in MENUS.iter().filter(|menu| !NOT_OPENED.contains(&menu.name)) {
            let mut both = Both::open(scaleform, &files, menu, &Opening::default()).unwrap();
            both.run(FRAMES);
            count += 1;
            if is_checked(menu) {
                both.check(menu.name);
            }
        }
    });
    assert_eq!(count, 46);
}

/// Holds a conversation with both players, and compares all at each look. Gives how often that was, and how many things
/// there were at most.
fn play(script: &Script) -> (usize, usize) {
    let files = Files::open(&ARCHIVES);
    let (mut looks, mut most) = (0, 0);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open(scaleform, &files, menu(script.menu), &script.opening).unwrap();
        for step in &script.steps {
            both.step(step);
            if *step == Step::Look {
                looks += 1;
                if looks == 1 && !is_checked(menu(script.menu)) {
                    both.ours.movie.take_messages();
                }
                most = most.max(both.check(&format!("look {looks} at {}", script.menu)));
            }
        }
    });
    (looks, most)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn every_tab_of_the_pipboy_is_the_same() {
    let tabs = PAGES.iter().map(|(_, tabs)| tabs.len()).sum::<usize>();
    for controls in [Controls::MouseAndKeyboard, Controls::Gamepad] {
        let (looks, most) = play(&scripts::pipboy(controls));
        assert_eq!(looks, tabs);
        assert!(most > 300, "only {most} things");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_container_saves_and_a_message_are_the_same() {
    assert_eq!(play(&scripts::container()).0, 2);
    assert!(play(&scripts::saves()).0 > 0);
    assert_eq!(play(&scripts::hud()).0, 2);
}

/// The games of holotapes roll dice, and each player has its own.
fn is_without_chance(menu: &&Menu) -> bool {
    !menu.name.starts_with("HolotapeMenu") && !NOT_OPENED.contains(&menu.name)
}

/// Where all texts that can be seen begin on the screen. Nothing in menus is turned, so that it is enough to add and
/// multiply.
fn places_of_texts(shown: &Shown, [x, y]: [f64; 2], [width, height]: [f64; 2], found: &mut Vec<[f32; 2]>) {
    if !shown.is_visible {
        return;
    }
    let place = shown.place;
    let origin = [x + place.x * width, y + place.y * height];
    if shown.text.as_ref().is_some_and(|text| !text.trim().is_empty()) {
        found.push(origin.map(|edge| edge as f32));
    }
    for child in &shown.children {
        places_of_texts(child, origin, [width * place.scale_x, height * place.scale_y], found);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn clicks_on_texts_reach_the_game() {
    /// From the corner into the letters, in pixels.
    const INTO: f32 = 6.0;

    let files = Files::open(&ARCHIVES);
    let (mut clicks, mut answered) = (0, 0);
    with_scaleform(&files, |scaleform| {
        for menu in MENUS.iter().filter(is_without_chance) {
            let mut both = Both::open(scaleform, &files, menu, &Opening::default()).unwrap();
            both.run(FRAMES);
            both.check_calls(menu.name);
            // Without fonts, things are elsewhere in our player. So each has a list of its own.
            let places = both.shown().map(|shown| {
                let mut places = Vec::new();
                places_of_texts(&shown, [0.0; 2], [1.0; 2], &mut places);
                places
            });
            assert_eq!(places[0].len(), places[1].len(), "{}", menu.name);
            for (theirs, ours) in places[0].iter().zip(&places[1]) {
                type Kind = fn(f32, f32) -> Input;
                let kinds: [Kind; 3] = [
                    |x, y| Input::MouseMove { x, y },
                    |x, y| Input::MouseDown { x, y },
                    |x, y| Input::MouseUp { x, y },
                ];
                for kind in kinds {
                    both.theirs.handle(kind(theirs[0] + INTO, theirs[1] + INTO));
                    both.ours.handle(kind(ours[0] + INTO, ours[1] + INTO));
                    both.run(1);
                }
                clicks += 1;
                answered += usize::from(both.check_calls(&format!("{} at {theirs:?}", menu.name)) > 0);
            }
            if is_checked(menu) {
                both.check(menu.name);
            }
        }
    });
    assert!(clicks > 200 && answered > 40, "only {clicks} clicks, and {answered} that the game heard of");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn keys_and_names_of_actions_reach_the_game() {
    /// The arrows, Enter, Tab, the space bar, W, A, S, D and Escape.
    const KEYS: [u32; 12] = [40, 38, 39, 37, 13, 9, 32, 87, 65, 83, 68, 27];
    const ACTIONS: [&str; 14] = [
        "Down",
        "Up",
        "Right",
        "Left",
        "Accept",
        "LShoulder",
        "RShoulder",
        "LTrigger",
        "RTrigger",
        "XButton",
        "YButton",
        "L3",
        "R3",
        "Cancel",
    ];

    let files = Files::open(&ARCHIVES);
    let mut calls = 0;
    with_scaleform(&files, |scaleform| {
        for menu in MENUS.iter().filter(is_without_chance) {
            let mut both = Both::open(scaleform, &files, menu, &Opening::default()).unwrap();
            both.run(FRAMES);
            both.check_calls(menu.name);
            for key in KEYS {
                for input in [Input::KeyDown(key), Input::KeyUp(key)] {
                    both.handle(input);
                    both.run(1);
                }
            }
            let function = format!("{}.ProcessUserEvent", menu.object.unwrap_or("root1"));
            for action in ACTIONS {
                for is_pressed in [true, false] {
                    let arguments = [action.into(), Data::Bool(is_pressed)];
                    let theirs = both.theirs.call(&function, &arguments).unwrap_or_default();
                    assert_eq!(both.ours.call(&function, &arguments), theirs, "{} {action}", menu.name);
                    both.run(1);
                }
            }
            calls += both.check_calls(menu.name);
            if is_checked(menu) {
                both.check(menu.name);
            }
        }
    });
    assert!(calls > 30, "only {calls} calls");
}

const CONSOLE: &str = "root1.AnimHolder_mc.Menu_mc";

#[test]
#[ignore = "needs the game's executable and files"]
fn a_typed_command_reaches_the_game() {
    const BACKSPACE: u32 = 8;
    const ENTER: u32 = 13;
    const END: u32 = 35;
    const HOME: u32 = 36;
    const LEFT: u32 = 37;
    const RIGHT: u32 = 39;
    const DELETE: u32 = 46;

    let files = Files::open(&ARCHIVES);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open(scaleform, &files, menu("Console"), &Opening::default()).unwrap();
        both.step(&Step::Game(Action::call(Target::movie(CONSOLE), "Show", vec![])));
        both.run(FRAMES);
        let type_text = |both: &mut Both, text: &str| {
            for letter in text.chars() {
                both.handle(Input::Letter(letter));
                both.run(1);
            }
        };
        let press = |both: &mut Both, key: u32| {
            both.handle(Input::KeyDown(key));
            both.run(1);
            both.handle(Input::KeyUp(key));
            both.run(1);
        };
        let entry = format!("{CONSOLE}.CommandEntry.text");
        type_text(&mut both, "player.addité");
        for (key, text, after) in [
            (BACKSPACE, "em ", "player.additem "),
            (LEFT, "x", "player.additemx "),
            (DELETE, "", "player.additemx"),
            (HOME, "1", "1player.additemx"),
            (BACKSPACE, "", "player.additemx"),
            (RIGHT, "2", "p2layer.additemx"),
            (BACKSPACE, "", "player.additemx"),
            (END, "é", "player.additemxé"),
        ] {
            press(&mut both, key);
            type_text(&mut both, text);
            assert_eq!(both.variable(&entry), [after.into(), after.into()], "{key}");
        }
        press(&mut both, ENTER);
        let call = Call { name: "executeCommand".to_owned(), arguments: vec!["player.additemxé".into()] };
        assert_eq!(both.ours.take_calls(), [call.clone()]);
        assert_eq!(both.take_their_calls(), [call]);
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_wheel_scrolls_what_was_typed_before() {
    let files = Files::open(&ARCHIVES);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open(scaleform, &files, menu("Console"), &Opening::default()).unwrap();
        both.step(&Step::Game(Action::call(Target::movie(CONSOLE), "Show", vec![])));
        both.run(FRAMES);
        let history = format!("{CONSOLE}.CommandHistory");
        let text: Vec<_> = (0..60).map(|line| line.to_string()).collect();
        both.set_variable(&format!("{history}.text"), &text.join("\n").as_str().into());
        let [x, y] = [300.0, 550.0];
        both.handle(Input::MouseMove { x, y });
        both.run(1);
        for lines in [-1, -1, -1, 1] {
            both.handle(Input::MouseWheel { x, y, lines });
            both.run(1);
        }
        let expected = Data::Number(if HAS_FONTS { 3.0 } else { 1.0 });
        assert_eq!(both.variable(&format!("{history}.scrollV")), [Data::Number(3.0), expected]);
    });
}
