//! What Scaleform does in another way than Flash, one by one. `Trials.as` does the same in both players.

use std::{mem, ops::RangeInclusive};

use f4_oracle::{
    player::{Data, Opening},
    scaleform::MENUS,
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::Mods,
};

/// Calls a function of `Trials.as` in both players.
pub fn call(both: &mut Both, name: &str) -> [Data; 2] {
    ask(both, name, &[])
}

/// The same with arguments.
pub fn ask(both: &mut Both, name: &str, arguments: &[Data]) -> [Data; 2] {
    let answers = both.call(&format!("root1.Trials.{name}"), arguments);
    answers.map(|answer| answer.unwrap_or_else(|| panic!("{name} ends badly")))
}

/// What a function of `Trials.as` gives in both players.
pub fn both_give(both: &mut Both, name: &str) -> Data {
    let [game, ruffle] = call(both, name);
    assert_eq!(game, ruffle, "{name}");
    game
}

pub fn items(list: &Data) -> &[Data] {
    if let Data::List(items) = list { items } else { panic!("{list:?} is no list") }
}

pub fn with_trials(action: impl FnOnce(&mut Both)) {
    with_trials_in(&Opening::default(), action);
}

/// The same with answers and pictures of the game.
pub fn with_trials_in(opening: &Opening, action: impl FnOnce(&mut Both)) {
    let mods = Mods::trials();
    with_scaleform(&mods.files, |scaleform| {
        let menu = MENUS.iter().find(|menu| menu.name == "CursorMenu").unwrap();
        let mut both = Both::open_menu_with(scaleform, &mods.files, menu, opening).unwrap();
        both.run(3);
        action(&mut both);
    });
}

/// What the game's player answers is written here too, so that one sees what the others rely on.
#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_can_do_what_flash_does_not_allow() {
    let error = |number: u32| Data::from(&*format!("error {number}"));
    let words = |words: &[&str]| Data::List(words.iter().map(|word| (*word).into()).collect());
    let trials = [
        ("staticOfThing", Data::Nothing),
        ("nullOfClip", Data::Nothing),
        ("nullOfSprite", Data::Nothing),
        ("missingOfSprite", Data::Nothing),
        ("missingOfClass", Data::Nothing),
        ("missingOfNumber", error(1069)),
        ("missingOfText", error(1069)),
        ("missingFunction", error(1006)),
        ("missingToSet", error(1056)),
        ("missingClass", Data::Null),
        ("missingClassByName", error(1065)),
        ("childOfOther", Data::List(vec![true.into()])),
        ("placeOfNoChild", error(2025)),
        ("childAtNoPlace", error(2006)),
        ("moveNoChild", error(2006)),
        ("splitByGroup", words(&["a", "b", "c"])),
    ];
    with_trials(|both| {
        for (name, expected) in trials {
            let [game, ruffle] = call(both, name);
            assert_eq!(game, expected, "{name} in the game");
            assert_eq!(ruffle, expected, "{name} in Ruffle");
        }
    });
}

/// A mistake in a mod must not end the game.
#[test]
#[ignore = "needs the game's executable and files"]
fn functions_cannot_call_themselves_without_end() {
    /// `StackOverflowError`
    const NUMBER: f64 = 1023.0;
    with_trials(|both| {
        let [game, ruffle] = call(both, "deepest");
        assert_eq!(game, Data::List(vec![127.0.into(), NUMBER.into()]));
        // One function less, as it is a function of `Questions.as` that calls it in Ruffle.
        assert_eq!(ruffle, Data::List(vec![126.0.into(), NUMBER.into()]));
        // The player is in between, with events.
        assert_eq!(call(both, "deepestEvent"), [const { Data::Bool(true) }; 2]);
        // And everything still works.
        assert_eq!(call(both, "missingClass"), [const { Data::Null }; 2]);
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn colors_come_back_as_a_script_has_set_them() {
    // Scaleform keeps factors with 32 bits. Flash has steps of a 256th, which the first one is lost in.
    let factors = [1.0 / 1024.0, 0.3_f32, 2.0, 0.7].map(|factor: f32| Data::from(f64::from(factor)));
    let offsets = [10.0, -20.0, 300.0, 0.0].map(Data::from);
    let expected = Data::List(factors.into_iter().chain(offsets).collect());
    with_trials(|both| {
        let [game, ruffle] = call(both, "colorsBack");
        assert_eq!(game, expected);
        assert_eq!(ruffle, expected);
    });
}

/// With a gamepad, keys go to what lies in their direction. Menus that are mods ask for this.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_focus_moves_to_the_same_button() {
    let mods = Mods::trials();
    with_scaleform(&mods.files, |scaleform| {
        let menu = MENUS.iter().find(|menu| menu.name == "CursorMenu").unwrap();
        let mut both = Both::open_menu(scaleform, &mods.files, menu).unwrap();
        both.run(3);
        let [game, ruffle] = call(&mut both, "focusOfButtons");
        // The game's player stops when it closes a movie in which a key has moved the focus.
        mem::forget(both);
        let (Data::List(game), Data::List(ruffle)) = (game, ruffle) else { panic!("the trial gives lists") };
        // 14 buttons, 7 keys, with and without a loop and numbers of their own, and 7 keys that move the focus
        assert_eq!(game.len(), 14 * 7 * 2 * 2 + 7);
        for (game, ruffle) in game.iter().zip(&ruffle) {
            assert_eq!(game, ruffle);
        }
        assert_eq!(game[0], Data::List(vec!["false button0 up false".into(), Data::Null]));
        assert_eq!(game[2 * 2], Data::List(vec!["false button0 left false".into(), Data::Null]));
        assert_eq!(game[3 * 2], Data::List(vec!["false button0 right false".into(), "button1".into()]));
    });
}

/// 252 fields: three texts, each on the left, in the middle and on the right, wrapped or not, with each setting of
/// Scaleform's `TextFieldEx` and with `autoSize`.
#[test]
#[ignore = "needs the game's executable and files"]
fn text_fields_are_laid_out_as_in_scaleform() {
    // A 20th of a pixel is the smallest step of Flash, and letters that were scaled are rounded in another place.
    const STEP: f64 = 0.0501;
    const HEIGHT_OF_LETTER: usize = 10;
    const ROUNDED_HEIGHT: f64 = 0.3;
    // Ruffle counts the space at the end of a line that is wrapped and begins on the left.
    const WIDTHS: [usize; 2] = [5, 12];
    const SPACE: f64 = 5.0;
    // Height, ascent, descent and leading of a line are cut to whole pixels. That is another one if they were scaled.
    const METRICS: RangeInclusive<usize> = 13..=16;
    const PIXEL: f64 = 1.0;
    with_trials(|both| {
        let [Data::List(game), Data::List(ruffle)] = call(both, "fields") else { panic!("the trial gives lists") };
        assert_eq!(game.len(), 3 * 3 * 2 * 14);
        for (game, ruffle) in game.iter().zip(&ruffle) {
            let (Data::List(game), Data::List(ruffle)) = (game, ruffle) else { panic!("each field is a list") };
            let Data::Text(name) = &game[0] else { panic!("a field begins with its name") };
            for (place, pair) in game.iter().zip(ruffle).enumerate() {
                let (Data::Number(game), Data::Number(ruffle)) = pair else {
                    assert_eq!(pair.0, pair.1, "{name}: {place}");
                    continue;
                };
                let allowed = match place {
                    HEIGHT_OF_LETTER => ROUNDED_HEIGHT,
                    _ if WIDTHS.contains(&place) && name.starts_with("A tex left true") => SPACE,
                    _ if METRICS.contains(&place) && name.contains("setTextAutoSize") => PIXEL,
                    _ => STEP,
                };
                assert!(
                    (game - ruffle).abs() <= allowed,
                    "{name}: {place} is {game} in the game and {ruffle} in Ruffle"
                );
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn room_between_letters_is_in_whole_pixels() {
    with_trials(|both| {
        let [Data::List(game), Data::List(ruffle)] = call(both, "spacedLetters") else {
            panic!("the trial gives lists")
        };
        // 9 widths, each as a format and as HTML
        assert_eq!(game.len(), 2 * 9);
        for (game, ruffle) in game.iter().zip(&ruffle) {
            let (Data::Number(game), Data::Number(ruffle)) = (game, ruffle) else { panic!("widths are numbers") };
            assert!((game - ruffle).abs() < 0.001, "{game} in the game and {ruffle} in Ruffle");
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_clock_goes_on_in_both() {
    with_trials(|both| {
        let [game, ruffle] = call(both, "now");
        assert_eq!(game, ruffle);
        both.run(30);
        let [later, in_ruffle] = call(both, "now");
        assert_eq!(later, in_ruffle);
        let [Data::Number(game), Data::Number(later)] = [game, later] else { panic!("the time is a number") };
        assert!((later - game - 1000.0).abs() <= 1.0, "{game} and {later}");
    });
}

/// Each end of a line is one letter, and always the same one. The pages of a terminal are cut by it.
#[test]
#[ignore = "needs the game's executable and files"]
fn lines_end_with_the_same_letter() {
    with_trials(|both| {
        let rows = both_give(both, "linesBack");
        // Seven texts that are set, added, set as HTML and put in, and one with tags
        assert_eq!(items(&rows).len(), 7 * 4 + 1);
        // "a\nb" comes back as "a\rb".
        let numbers = |numbers: &[f64]| Data::List(numbers.iter().copied().map(Data::from).collect());
        let expected = ["text".into(), numbers(&[97.0, 13.0, 98.0]), 3.0.into(), 2.0.into(), numbers(&[97.0, 13.0])];
        assert_eq!(items(&items(&rows)[0]), expected);
    });
}

/// Flash knows no place for letters above what can be seen. The cursor of a terminal is put behind the last letter.
#[test]
#[ignore = "needs the game's executable and files"]
fn letters_have_places_whether_they_are_seen_or_not() {
    with_trials(|both| {
        let rows = both_give(both, "boundaries");
        let find = |text: &str, way: f64, index: f64| {
            let start = [text.into(), way.into(), index.into()];
            items(&rows).iter().find(|row| items(row).starts_with(&start)).map(|row| items(row)[3].clone())
        };
        let places = |places: [f64; 4]| Some(Data::List(places.map(Data::from).into()));
        // Scrolled by a line or not
        for way in [0.0, 2.0] {
            assert_eq!(find("one\ntw", way, 0.0), places([2.0, 2.0, 9.0, 22.0]));
            assert_eq!(find("one\ntw", way, 4.0), places([2.0, 30.0, 6.0, 22.0]));
            // No letter, and the end of a line
            for index in [-1.0, 3.0, 27.0] {
                assert_eq!(find("one\ntw", way, index), Some(Data::Null), "{index}");
            }
        }
    });
}

/// By half of a 20th of a pixel for each line, a page of a terminal would have another length.
#[test]
#[ignore = "needs the game's executable and files"]
fn lines_are_as_high_in_all_fonts() {
    /// Where the height of one line and of ten are in a row.
    const HEIGHTS: [usize; 2] = [2, 3];
    with_trials(|both| {
        let [game, ruffle] = call(both, "heights");
        // Five fonts, in 32 sizes
        assert_eq!(items(&game).len(), 5 * 32);
        for (game, ruffle) in items(&game).iter().zip(items(&ruffle)) {
            for index in HEIGHTS {
                let (Data::Number(left), Data::Number(right)) = (&items(game)[index], &items(ruffle)[index]) else {
                    panic!("heights are numbers")
                };
                assert!((left - right).abs() < 0.001, "{game:?} in the game and {ruffle:?} in Ruffle");
            }
        }
        // The font of terminals in the size 9, and nine lines with what is between them
        let expected = ["$Terminal_Font".into(), 9.0.into()];
        let small = items(&game).iter().find(|row| items(row).starts_with(&expected)).expect("it is among them");
        let Data::Number(ten) = items(small)[3] else { panic!("a height is a number") };
        assert!((ten - 99.5).abs() < 0.001, "{ten}");
    });
}

/// The game of words in a terminal asks for the letter under the mouse, and goes on with its line.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_letters_are_under_a_point() {
    with_trials(|both| {
        for (font, size) in [("$Terminal_Font", 20.0), ("$Terminal_Font", 23.0), ("$MAIN_Font", 20.0)] {
            let [game, ruffle] = ask(both, "lettersAt", &[font.into(), size.into()]);
            assert_eq!(items(&game).len(), 120 * 16);
            for (game, ruffle) in items(&game).iter().zip(items(&ruffle)) {
                assert_eq!(game, ruffle, "{font} {size}");
            }
        }
    });
}

/// Flash goes back to the first line with each new text. The help of the main menu would begin anew, and a movie that goes
/// to the first line itself would hear nothing of it and keep its arrows.
#[test]
#[ignore = "needs the game's executable and files"]
fn texts_stay_scrolled() {
    with_trials(|both| {
        let rows = both_give(both, "scrolled");
        // What was done, how often a script heard of it, and the line that is the first one then
        let expected = [
            ("text", 0.0, 1.0),
            ("down", 1.0, 3.0),
            ("again", 0.0, 3.0),
            ("longer", 0.0, 3.0),
            ("html", 0.0, 3.0),
            ("up", 1.0, 1.0),
            ("far", 1.0, 6.0),
            ("shorter", 0.0, 2.0),
        ];
        for (row, (what, heard, first)) in items(&rows).iter().zip(expected) {
            assert_eq!(items(row)[..3], [what.into(), heard.into(), first.into()]);
        }
    });
}
