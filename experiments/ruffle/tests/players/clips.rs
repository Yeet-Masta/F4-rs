//! Clips, timers and loaders: what scripts do with them, and when it happens. `Trials.as` does the same in both players.

use f4_oracle::player::{Data, Opening, Picture};
use ruffle_experiment::both::Both;

use super::trials::{ask, both_give, call, items, with_trials, with_trials_in};

/// The frame of a clip that `Trials.as` has made, and those of the clips in it.
#[derive(Debug, PartialEq)]
struct Frames(f64, Vec<Frames>);

impl Frames {
    fn of(data: &Data) -> Self {
        let Data::List(data) = data else { panic!("{data:?} is no clip") };
        let Some((Data::Number(own), others)) = data.split_first() else { panic!("a clip has a frame") };
        Self(*own, others.iter().map(Self::of).collect())
    }
}

/// The frames of a film after so many steps, or nothing as long as it is not made.
fn film(both: &mut Both) -> Option<f64> {
    let [game, ruffle] = call(both, "framesMade");
    assert_eq!(game, ruffle);
    items(&game).first().map(|film| Frames::of(film).0)
}

/// Which frame a new clip has in which step depends on what made it, and menus count on it: two clips that run together
/// are made by different events.
#[test]
#[ignore = "needs the game's executable and files"]
fn new_clips_begin_to_run_in_the_same_step() {
    // The frames of a film in the game, one step after the other. Steps are shorter than frames, so that one frame comes
    // twice now and then. At which step that is depends on those before.
    const MOMENTS: [&str; 7] = ["now", "timer", "script", "render", "enterFrame", "frameConstructed", "exitFrame"];
    with_trials(|both| {
        let mut starts = Vec::new();
        for moment in MOMENTS {
            ask(both, "makeAt", &[moment.into()]);
            let mut films = Vec::new();
            for _ in 0..8 {
                films.push(film(both));
                both.run(1);
            }
            let missing = films.iter().filter(|film| film.is_none()).count();
            assert!(films.contains(&Some(4.0)), "{moment}: {films:?} does not run");
            starts.push(missing);
        }
        // The third frame of a film is the one with the script.
        assert_eq!(starts, [0, 1, 3, 1, 1, 1, 1]);
    });
}

/// Films that go to a frame before or after they are shown, stop themselves, or have another clip in them that goes on.
#[test]
#[ignore = "needs the game's executable and files"]
fn clips_that_go_somewhere_at_once_run_on_in_the_same_way() {
    with_trials(|both| {
        for steps in
            ["n", "na", "nap", "npa", "nsa", "npsa", "nspa", "napq", "ra", "rpa", "rap", "rac", "rad", "racp", "rapc"]
        {
            ask(both, "makeAndGo", &[steps.into()]);
            for step in 0..6 {
                let [game, ruffle] = call(both, "framesMade");
                assert_eq!(game, ruffle, "{steps}, step {step}");
                assert_eq!(items(&game).len(), 3, "{steps}");
                both.run(1);
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn clips_go_to_places_that_they_do_not_have() {
    // A film has twelve frames and no names for them. To which frame the game goes by a name that is not there is up to
    // what was in its memory before, so that this is not asked here.
    let trials: [(Data, f64); 9] = [
        (5.0.into(), 5.0),
        ("5".into(), 5.0),
        (0.0.into(), 1.0),
        (99.0.into(), 12.0),
        ((-3.0).into(), 1.0),
        (2.7.into(), 2.0),
        (Data::Null, 1.0),
        (f64::NAN.into(), 1.0),
        (true.into(), 1.0),
    ];
    with_trials(|both| {
        for (place, frame) in trials {
            for way in ["gotoAndStop", "gotoAndPlay"] {
                let answers = ask(both, "goNowhere", &[way.into(), place.clone()]);
                assert_eq!(answers, [(); 2].map(|()| Data::from(frame)), "{way} {place:?}");
            }
        }
    });
}

/// Once a script has set the place of a clip, the timeline does not move it any more. That is so for filters too, which
/// the perks of the game get when a menu begins, but not for a grid that is taken away.
#[test]
#[ignore = "needs the game's executable and files"]
fn what_scripts_set_is_not_moved_by_the_timeline() {
    const STOP: [&str; 9] = ["alpha", "rotation", "scaleX", "scaleY", "x", "y", "width", "height", "filters"];
    with_trials(|both| {
        for row in items(&both_give(both, "setAndMove")) {
            let [Data::Text(what), places @ ..] = items(row) else { panic!("it begins with a name") };
            let stops = STOP.contains(&&**what) || what == "colorTransform";
            let expected = if stops { [0.0, 0.0] } else { [20.0, 30.0] };
            assert_eq!(places, expected.map(Data::from), "{what}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn turns_come_back_as_they_were_set() {
    with_trials(|both| {
        for row in items(&both_give(both, "turnsBack")) {
            let [set, back, later] = items(row) else { panic!("a turn is set once and read twice") };
            assert_eq!([back, later], [set; 2]);
        }
    });
}

/// Menus write heights back that they have read, and compare them to see whether something has changed.
#[test]
#[ignore = "needs the game's executable and files"]
fn sizes_come_back_as_they_were_set() {
    /// A twentieth of a pixel is the smallest step, and the game counts with 32 bits.
    const ROUNDED: f64 = 1e-3;
    with_trials(|both| {
        let game = both_nearly_give(both, "sizesBack", &[], 0.0);
        // Three places inside, five sizes, three places outside and six heights
        assert_eq!(game.len(), 3 * 5 * 3 * 6);
        for row in &game {
            assert!((row[3] - row[4]).abs() < ROUNDED, "{} comes back as {}", row[3], row[4]);
        }

        // A size that is less than nothing is as good as one that is more, and nothing is mirrored any more then.
        for [start, size, across, down] in
            both_nearly_give(both, "sizes", &[], ROUNDED).iter().map(|row| [row[0], row[1], row[2], row[3]])
        {
            if size.is_nan() {
                assert_eq!([across, down], [start; 2]);
            } else {
                let expected = if size.is_finite() { size.abs() / 100.0 } else { 0.0 };
                assert!(
                    [across, down] == [1.0, expected] || [across, down] == [expected, 1.0],
                    "{size}: {across} {down}"
                );
            }
        }
    });
}

/// What both players give for a function that gives rows of numbers, which are allowed to differ by so much.
fn both_nearly_give(both: &mut Both, function: &str, arguments: &[Data], allowed: f64) -> Vec<Vec<f64>> {
    let [game, ruffle] = ask(both, function, arguments).map(|rows| {
        let numbers = |row: &Data| items(row).iter().map(number).collect::<Vec<_>>();
        items(&rows).iter().map(numbers).collect::<Vec<_>>()
    });
    for (game, ruffle) in game.iter().zip(&ruffle) {
        for (left, right) in game.iter().zip(ruffle) {
            let is_same = (left - right).abs() <= allowed || (left.is_nan() && right.is_nan()) || left == right;
            assert!(is_same, "{function}: {game:?} in the game and {ruffle:?} in Ruffle");
        }
    }
    game
}

fn number(data: &Data) -> f64 {
    match data {
        Data::Number(number) => *number,
        Data::Bool(is_it) => f64::from(*is_it),
        Data::NotANumber => f64::NAN,
        other => panic!("{other:?} is no number"),
    }
}

/// A row of buttons stands beside the twentieth where it belongs if one of its widths is off by the last bit.
#[test]
#[ignore = "needs the game's executable and files"]
fn widths_are_whole_twentieths() {
    with_trials(|both| {
        for row in both_nearly_give(both, "widths", &[], 0.0) {
            let [scale, size, across, around] = row[..] else { panic!("four numbers") };
            // A half is rounded up, though 1.3 is a little less than that in 32 bits.
            assert!((across * 20.0 - (size * scale).round()).abs() < 1e-6, "{size} by {scale} is {across}");
            assert_eq!(across, around);
        }
    });
}

/// What catches the mouse for a button is put where the bounds of the button are.
#[test]
#[ignore = "needs the game's executable and files"]
fn bounds_are_not_rounded() {
    /// The way back through a scale ends beside the last bit.
    const NEARLY: f64 = 1e-4;
    with_trials(|both| {
        for (is_inside, allowed) in [(false, 0.0), (true, NEARLY)] {
            let rows = both_nearly_give(both, "bounds", &[is_inside.into()], allowed);
            for row in &rows {
                let [scale, _, size, _, y, width, height] = row[..] else { panic!("seven numbers") };
                assert!([y, height] == [0.0, 12.0], "{y} {height}");
                // A clip does not know how large it is shown.
                let is_right = |expected: f64| (width - expected / 20.0).abs() < 1e-4;
                assert!(is_right(size) || (!is_inside && is_right(size * scale)), "{size} by {scale} is {width}");
            }
        }
    });
}

/// FallUI changes the form of every text in the HUD, again and again.
#[test]
#[ignore = "needs the game's executable and files"]
fn fields_are_put_there_again_after_some_changes() {
    const AGAIN: [&str; 8] = ["width", "height", "sameWidth", "sameScale", "rotation", "wrap", "multiline", "html"];
    const NOT_AGAIN: [&str; 19] = [
        "nothing",
        "format",
        "sameFormat",
        "defaultFormat",
        "color",
        "border",
        "background",
        "filters",
        "alpha",
        "shrink",
        "vertical",
        "append",
        "replace",
        "measure",
        "selectable",
        "type",
        "align",
        "embed",
        "add",
    ];
    with_trials(|both| {
        for (changes, is_again) in [(&AGAIN[..], true), (&NOT_AGAIN, false)] {
            for change in changes {
                let rows = both_nearly_give(both, "touched", &[(*change).into()], 0.0);
                let is_moved = rows.iter().any(|row| (row[0] / 20.0 - row[1]).abs() > 1e-6);
                assert_eq!(is_moved, is_again, "{change}");
            }
        }
    });
}

/// The bounds know of a new text before a script has read where the field is.
#[test]
#[ignore = "needs the game's executable and files"]
fn bounds_of_fields_are_the_same() {
    with_trials(|both| {
        for align in ["left", "center", "right", "none"] {
            let rows = both_nearly_give(both, "fieldBounds", &[align.into()], 0.0);
            assert_eq!(rows.len(), 900);
            for row in rows {
                let (unread, x, read) = (&row[4..8], row[8], &row[9..13]);
                assert_eq!(unread, read);
                // Scripts read whole twentieths, and a centered field is between two of them.
                assert!((read[0] - x).abs() < 0.03, "{read:?} {x}");
            }
        }
    });
}

/// What marks a perk is carried from the clip of the perk to the grid.
#[test]
#[ignore = "needs the game's executable and files"]
fn places_are_carried_in_the_same_way() {
    with_trials(|both| {
        for row in both_nearly_give(both, "carried", &[], 0.0) {
            let [scale, twips, place, x, _, back, _, own, _, on_stage, is_same] = row[..] else {
                panic!("eleven numbers")
            };
            assert!((on_stage - place).abs() < 1e-4 && is_same == 1.0, "the stage is at {on_stage}");
            let inner = twips / 20.0;
            // The outer clip is at 3.35, and nothing is rounded to twentieths.
            for (found, expected) in
                [(x, 3.35 + scale * (inner + place)), (back, inner + place), (own, (place - 3.35) / scale - inner)]
            {
                assert!((found - expected).abs() < 1e-4, "{scale} {twips} {place}: {found}");
            }
        }
    });
}

/// The icon of a button is a text that fits its letter, and the name of the button begins where the icon ends.
#[test]
#[ignore = "needs the game's executable and files"]
fn fields_fit_their_letters() {
    /// On both sides of the letters together, in pixels.
    const MARGIN: f64 = 4.0;
    with_trials(|both| {
        for row in both_nearly_give(both, "fitted", &[], 0.0) {
            let [width, text_width, height, text_height] = row[..] else { panic!("four numbers") };
            // What is said of the text has 32 bits.
            for [field, text] in [[width, text_width], [height, text_height]] {
                assert!((field - text - MARGIN).abs() < 1e-4, "{field} around {text}");
            }
        }
    });
}

/// The tabs of the Pip-Boy are centered, and get new names all the time.
#[test]
#[ignore = "needs the game's executable and files"]
fn fields_with_new_texts_are_put_there_again() {
    /// The first rows are for so many places, a twip apart.
    const PLACES: usize = 900;
    with_trials(|both| {
        for align in ["left", "center", "right"] {
            let [game, ruffle] = ask(both, "refitted", &[align.into()]);
            for (game, ruffle) in items(&game).iter().zip(items(&ruffle)) {
                assert_eq!(game, ruffle, "{align}");
            }
            for row in &items(&game)[..PLACES] {
                let [twips, x, y, again] = [0, 1, 2, 3].map(|index| number(&items(row)[index]));
                // What 32 bits cannot hold is often a little less, and then it is the twip before.
                let put_again = |twips: f64| (f64::from(twips as f32 * 0.05) * 20.0).floor();
                if align == "left" {
                    assert!((x * 20.0 - put_again(twips)).abs() < 1e-6, "{twips}: {x}");
                }
                assert!((y * 20.0 - put_again(twips + 0.037 * 20.0)).abs() < 1e-6, "{twips}: {y}");
                assert_eq!(x, again);
            }
        }
    });
}

/// Things lie at the twip to the left and above, also below zero, and texts at the nearest.
#[test]
#[ignore = "needs the game's executable and files"]
fn places_are_rounded_to_twentieths() {
    with_trials(|both| {
        for row in both_nearly_give(both, "put", &[], 0.0) {
            let [is_box, set, x, y, _] = row[..] else { panic!("five numbers") };
            let twips = set * 20.0;
            let expected = if is_box == 1.0 { twips.floor() } else { twips.round() } / 20.0;
            assert!((x - expected).abs() < 1e-3, "{set} becomes {x}");
            assert_eq!(x, y);
        }
    });
}

/// The menu of a trader has a private function of the same name as the class that it extends, and is itself called.
#[test]
#[ignore = "needs the game's executable and files"]
fn private_functions_of_one_name_replace_each_other() {
    with_trials(|both| {
        let who = both_give(both, "privateNames");
        let [from_parent, from_child, parent] = items(&who) else { panic!("three are asked") };
        let [parent_name, one, child_name] = [Data::from("parent"), 1.0.into(), "child".into()];
        // The class that is extended sees its own variables and constants, but the functions of the other.
        let [c, p] = [child_name, parent_name];
        let expected = [&p, &one, &c, &c, &c, &c, &p, &p].map(Clone::clone);
        assert_eq!(items(from_parent), expected);
        assert_eq!(items(from_child), vec![c; 6]);
        assert_eq!(items(parent), [&p, &one, &p, &p, &p, &p, &p, &p].map(Clone::clone));
    });
}

/// A timer comes once in each step at most, however often it is due.
#[test]
#[ignore = "needs the game's executable and files"]
fn timers_come_once_in_a_step() {
    with_trials(|both| {
        ask(both, "startTicking", &[1.0.into()]);
        both.run(10);
        assert_eq!(both_give(both, "countTicks"), 10.0.into());
    });
}

/// A picture is there in the next step, and a movie, which is asked for before it, one step later.
#[test]
#[ignore = "needs the game's executable and files"]
fn movies_take_a_step_longer_than_pictures() {
    let pictures = vec![Picture { name: "Trial".to_owned(), size: [150, 150] }];
    with_trials_in(&Opening { pictures, ..Opening::default() }, |both| {
        both.run(1);
        ask(both, "askForBoth", &[]);
        let mut came = Vec::new();
        for _ in 0..4 {
            both.run(1);
            let events = both_give(both, "takeEvents");
            came.push(items(&events).to_vec());
        }
        assert_eq!(came, [vec!["img://Trial".into()], vec!["PipboyMessageBox.swf".into()], vec![], vec![]]);
    });
}

/// Menus close a loader before they ask it for the next picture, and do not want to hear of the one before. If they do
/// not close it, they hear of both.
#[test]
#[ignore = "needs the game's executable and files"]
fn closed_loaders_say_nothing() {
    with_trials(|both| {
        ask(both, "loadAndLeave", &[true.into()]);
        both.run(5);
        assert_eq!(both_give(both, "countFailed"), 0.0.into());
        ask(both, "loadAndLeave", &[false.into()]);
        both.run(5);
        assert_eq!(both_give(both, "countFailed"), 2.0.into());
    });
}

/// The program lists the variables of objects. Those with a function for setting that comes before the one for reading
/// are missing in the game. Ruffle does not know their order, and `Questions.as` has the names of such classes.
#[test]
#[ignore = "needs the game's executable and files"]
fn objects_of_a_class_list_their_variables() {
    with_trials(|both| {
        let [game, ruffle] = call(both, "members").map(|members| {
            let Data::Object(members) = members else { panic!("it is an object") };
            members.into_iter().map(|(name, _)| name).collect::<Vec<_>>()
        });
        assert_eq!(game, ["fixed", "onlyRead", "plain", "readAnything", "readFirst"]);
        assert_eq!(ruffle, ["fixed", "onlyRead", "plain", "readAnything", "readFirst", "setAnything", "setFirst"]);
    });
}

/// The Pip-Boy puts a box for questions elsewhere than in its loader, and unloads that when the question is answered. The
/// list in the box must not keep the keys.
#[test]
#[ignore = "needs the game's executable and files"]
fn unloaded_movies_are_empty() {
    with_trials(|both| {
        call(both, "loadElsewhere");
        both.run(5);
        let told = both_give(both, "unloadElsewhere");
        // How many things are in the new place and in the movie, whether the movie is there and its child in it, and whether
        // the child has the focus
        let state = |[there, inside]: [f64; 2], is_full: bool| {
            Data::List(vec![there.into(), inside.into(), true.into(), is_full.into(), is_full.into()])
        };
        assert_eq!(items(&told), [state([1.0, 1.0], true), state([1.0, 0.0], false)]);
    });
}
