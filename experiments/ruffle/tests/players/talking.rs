//! Mouse, keyboard, and what the game tells its menus.

use f4_oracle::{
    player::{Call, Data, Input, Shown},
    scaleform::{Files, MENUS, Menu},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::GAME,
};

use super::{FRAMES, errors, lone_calls, surprises};

fn menu(name: &str) -> &'static Menu {
    MENUS.iter().find(|menu| menu.name == name).unwrap_or_else(|| panic!("no menu {name}"))
}

/// The games of holotapes roll dice, and each player has its own.
fn is_without_chance(menu: &&Menu) -> bool {
    !menu.name.starts_with("HolotapeMenu")
}

/// A text that can be seen: the way to it by the places of things within each other, and where it begins on the screen.
pub struct Seen {
    pub way: Vec<usize>,
    pub place: [f64; 2],
}

/// All texts that can be seen in `shown`. Nothing in menus is turned, so that it is enough to add and multiply.
fn texts(shown: &Shown, way: &mut Vec<usize>, [x, y]: [f64; 2], [width, height]: [f64; 2], found: &mut Vec<Seen>) {
    if !shown.is_visible {
        return;
    }
    let place = shown.place;
    let origin = [x + place.x * width, y + place.y * height];
    if shown.text.as_ref().is_some_and(|text| !text.trim().is_empty()) {
        found.push(Seen { way: way.clone(), place: origin });
    }
    for (index, child) in shown.children.iter().enumerate() {
        way.push(index);
        texts(child, way, origin, [width * place.scale_x, height * place.scale_y], found);
        way.pop();
    }
}

pub fn all_texts(shown: &Shown) -> Vec<Seen> {
    let mut found = Vec::new();
    texts(shown, &mut Vec::new(), [0.0; 2], [1.0; 2], &mut found);
    found
}

/// Somebody clicks on a text, in each player where it has it.
fn click(both: &mut Both, game: [f64; 2], ruffle: [f64; 2]) {
    /// From the corner into the letters, in pixels.
    const INTO: f64 = 6.0;
    type Kind = fn(f32, f32) -> Input;
    let kinds: [Kind; 3] =
        [|x, y| Input::MouseMove { x, y }, |x, y| Input::MouseDown { x, y }, |x, y| Input::MouseUp { x, y }];
    for kind in kinds {
        let [game, ruffle] = [game, ruffle].map(|[x, y]| kind((x + INTO) as f32, (y + INTO) as f32));
        both.game.handle(game);
        both.ruffle.handle(ruffle);
        both.run(1);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn clicks_on_texts_reach_the_game() {
    let files = Files::open(&GAME);
    let mut clicks = 0;
    let mut answered = 0;
    with_scaleform(&files, |scaleform| {
        for menu in MENUS.iter().filter(is_without_chance) {
            let Ok(mut both) = Both::open_menu(scaleform, &files, menu) else { continue };
            both.run(FRAMES);
            both.take_calls();
            let places = [both.game.shown().unwrap(), both.ruffle.shown()].map(|shown| all_texts(&shown));
            let [game, ruffle] = places;
            for seen in &game {
                let other = ruffle.iter().find(|other| other.way == seen.way);
                let other = other.unwrap_or_else(|| panic!("{}: a text is not there", menu.name));
                click(&mut both, seen.place, other.place);
                clicks += 1;
                let calls = both.take_calls();
                answered += usize::from(!calls[0].is_empty());
                let [only_game, only_ruffle] = ruffle_experiment::compare::calls(&calls[0], &calls[1]);
                assert!(
                    only_game.is_empty() && only_ruffle.is_empty(),
                    "{}: {only_game:?} {only_ruffle:?} after a click at {:?}",
                    menu.name,
                    seen.place
                );
            }
            assert_eq!(surprises(&mut both), Vec::<String>::new(), "{}", menu.name);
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
    let files = Files::open(&GAME);
    let mut calls = 0;
    with_scaleform(&files, |scaleform| {
        for menu in MENUS.iter().filter(is_without_chance) {
            let Ok(mut both) = Both::open_menu(scaleform, &files, menu) else { continue };
            both.run(FRAMES);
            both.take_calls();
            let object = menu.object.unwrap_or("root1");
            for key in KEYS {
                both.act(Input::KeyDown(key));
                both.act(Input::KeyUp(key));
            }
            for action in ACTIONS {
                for is_pressed in [true, false] {
                    let answers =
                        both.call(&format!("{object}.ProcessUserEvent"), &[action.into(), Data::Bool(is_pressed)]);
                    assert_eq!(answers[0], answers[1], "{} {action}", menu.name);
                    both.run(1);
                }
            }
            let made = both.take_calls();
            calls += made[0].len();
            let [only_game, only_ruffle] = ruffle_experiment::compare::calls(&made[0], &made[1]);
            assert!(only_game.is_empty() && only_ruffle.is_empty(), "{}: {only_game:?} {only_ruffle:?}", menu.name);
            assert_eq!(surprises(&mut both), Vec::<String>::new(), "{}", menu.name);
        }
    });
    assert!(calls > 30, "only {calls} calls");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_typed_command_reaches_the_game() {
    const CONSOLE: &str = "root1.AnimHolder_mc.Menu_mc";
    const ENTER: u32 = 13;

    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &files, menu("Console")).unwrap();
        both.call(&format!("{CONSOLE}.Show"), &[]);
        both.run(FRAMES);
        let typed = "player.additem é";
        for letter in typed.chars() {
            both.act(Input::Letter(letter));
        }
        both.act(Input::KeyDown(ENTER));
        both.act(Input::KeyUp(ENTER));
        let call = Call { name: "executeCommand".to_owned(), arguments: vec![typed.into()] };
        assert_eq!(both.take_calls(), [vec![call.clone()], vec![call]]);

        // The wheel scrolls what was typed before.
        let history = format!("{CONSOLE}.CommandHistory");
        let lines: Vec<_> = (0..60).map(|line| line.to_string()).collect();
        assert_eq!(both.set(&format!("{history}.text"), &lines.join("\n").as_str().into()), [true, true]);
        let [x, y] = [300.0, 550.0];
        both.act(Input::MouseMove { x, y });
        for lines in [-1, -1, -1, 1] {
            both.act(Input::MouseWheel { x, y, lines });
        }
        assert_eq!(both.variable(&format!("{history}.scrollV")), [const { Some(Data::Number(3.0)) }; 2]);
    });
}

/// The game sets such variables in each frame.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_hud_shows_what_the_game_tells_it() {
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &files, menu("HUDMenu")).unwrap();
        both.run(FRAMES);
        for share in [1.0, 0.75, 0.3, 0.0] {
            for meter in ["LeftMeters_mc.HPMeter_mc.MeterBar_mc", "RightMeters_mc.ActionPointMeter_mc.MeterBar_mc"] {
                assert_eq!(both.set(&format!("root1.{meter}.Percent"), &Data::Number(share)), [true, true]);
            }
            both.run(3);
            assert_eq!(surprises(&mut both), Vec::<String>::new(), "{share}");
            let width = both.variable("root1.LeftMeters_mc.HPMeter_mc.MeterBar_mc.scaleX");
            assert_eq!(width[1], Some(Data::Number(share)));
        }
        for (path, text) in [
            ("RightMeters_mc.AmmoCount_mc.ClipCount_tf", "12"),
            ("BottomCenterGroup_mc.SubtitleText_mc.SpeakerName_tf", "Dogmeat"),
            ("BottomCenterGroup_mc.SubtitleText_mc.SubtitleText_tf", "A longer text, which needs more than one line."),
        ] {
            assert_eq!(both.set(&format!("root1.{path}.text"), &text.into()), [true, true], "{path}");
        }
        both.run(3);
        assert_eq!(surprises(&mut both), Vec::<String>::new());
        assert_eq!(errors(&mut both), [0, 0]);
        assert_eq!(lone_calls(&mut both), [const { Vec::<String>::new() }; 2]);
    });
}

/// The menu puts each line together from pieces with their own fonts.
#[test]
#[ignore = "needs the game's executable and files"]
fn credits_roll_with_their_fonts() {
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &files, menu("CreditsMenu")).unwrap();
        for line in ["<font size='30'>A heading</font>", "", "Somebody", "Somebody else, with a longer name", "The end"]
        {
            assert_eq!(both.call("root1.Menu_mc.appendCredits", &[line.into()]), [const { Some(Data::Nothing) }; 2]);
        }
        let mut words = 0;
        for _ in 0..4 {
            both.run(FRAMES);
            assert_eq!(surprises(&mut both), Vec::<String>::new());
            words += all_texts(&both.ruffle.shown()).len();
        }
        assert!(words > 4, "no credits are shown");
        assert_eq!(lone_calls(&mut both), [const { Vec::<String>::new() }; 2]);
    });
}

/// Something with a name, wherever it is.
fn named<'a>(shown: &'a Shown, name: &str) -> Option<&'a Shown> {
    if shown.name == name { Some(shown) } else { shown.children.iter().find_map(|child| named(child, name)) }
}

/// Grognak tells its story letter by letter, each of them added as HTML.
#[test]
#[ignore = "needs the game's executable and files"]
fn letters_are_added_to_a_story() {
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &files, menu("HolotapeMenu (Grognak)")).unwrap();
        both.run(5 * FRAMES);
        let mut longest = 0;
        for _ in 0..12 {
            for is_pressed in [true, false] {
                both.call("root1.ProcessUserEvent", &["Accept".into(), Data::Bool(is_pressed)]);
                both.run(FRAMES / 3);
            }
            let [game, ruffle] = [both.game.shown().unwrap(), both.ruffle.shown()].map(|shown| {
                named(&shown, "windowEventMc").and_then(|window| named(window, "descriptionTxt")?.text.clone())
            });
            assert_eq!(game, ruffle);
            longest = longest.max(game.map_or(0, |story| story.len()));
        }
        assert!(longest > 10, "the story has not begun");
    });
}

/// Texts that begin with `$` are keys of the game's translations.
#[test]
#[ignore = "needs the game's executable and files"]
fn texts_are_translated() {
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &files, menu("SleepWaitMenu")).unwrap();
        let field = "root1.Menu_mc.HoursLabel_tf.text";
        for (key, text) in [
            ("$CANCEL", "CANCEL"),
            ("$$CANCEL now", "CANCEL now"),
            ("$DIRT", "DIRT"),
            ("$no such key", "$no such key"),
            ("$$Nothing at all", "$$Nothing at all"),
            ("costs $5", "costs $5"),
            ("$", "$"),
            ("$$", "$$"),
        ] {
            both.set(field, &key.into());
            assert_eq!(both.variable(field), [Some(text.into()), Some(text.into())], "{key}");
        }
        both.set(field, &"$cancel".into());
        let [game, ruffle] = both.variable(field);
        assert_eq!(game, ruffle, "small letters");
    });
}

/// Scaleform lets scripts do some things that are errors in Flash.
#[test]
#[ignore = "needs the game's executable and files"]
fn what_flash_does_not_allow_is_no_error() {
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &files, menu("HUDMenu")).unwrap();
        // More arguments than the function has.
        let surplus = [const { Data::Number(1.0) }; 5];
        let answers = both.call("root1.HUDNotificationsGroup_mc.Messages_mc.Update", &surplus);
        assert_eq!(answers, [const { Some(Data::Nothing) }; 2]);
        // Numbers that are none change nothing.
        for (name, value) in
            [("x", 12.0), ("y", 34.0), ("scaleX", 2.0), ("scaleY", 0.5), ("rotation", 90.0), ("alpha", 0.5)]
        {
            let path = format!("root1.LeftMeters_mc.{name}");
            both.set(&path, &Data::Number(value));
            let before = both.variable(&path);
            both.set(&path, &Data::NotANumber);
            assert_eq!(both.variable(&path), before, "{name}");
        }
        assert_eq!(errors(&mut both), [0, 0]);
    });
}
