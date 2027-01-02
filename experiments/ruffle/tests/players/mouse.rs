//! Where the mouse is, what it is over, and what scripts hear of it. `Trials.as` does the same in both players.

use f4_oracle::player::{Data, Input, Opening, Picture};
use ruffle_experiment::both::Both;

use super::trials::{ask, both_give, call, items, with_trials, with_trials_in};

fn send(both: &mut Both, input: Input) {
    both.game.handle(input);
    both.ruffle.handle(input);
    both.run(1);
}

/// What the mouse is over at a place, by the name of the thing.
fn over(both: &mut Both, x: f32, y: f32) -> String {
    send(both, Input::MouseMove { x, y });
    let Data::Text(name) = both_give(both, "takeHit") else { panic!("things have names") };
    name
}

/// A box can catch the mouse in place of another one, hidden or not: a perk of the grid is one whole square then. What
/// `bits` mean is in `Trials.as`.
#[test]
#[ignore = "needs the game's executable and files"]
fn hit_areas_stand_for_their_clips() {
    /// Both boxes, and the child of the first, are in this part of the screen.
    const ACROSS: [f32; 6] = [115.0, 140.0, 165.0, 190.0, 225.0, 275.0];
    const DOWN: [f32; 6] = [25.0, 75.0, 125.0, 175.0, 225.0, 275.0];
    /// What is there in the game, by the first letters of the names: below, holder and child. The first is with the area
    /// in its clip, then it is beside it, below everything, and not shown at all.
    const HIDDEN: u32 = 4;
    const MAPS: [(u32, &str); 5] = [
        (0, "bbbbbb bbcccb bbcccb bhhbbb bhhbbb bhhbbb"),
        (1, "bbbbbb bbcccb bbcccb bhhbbb bhhbbb bhhbbb"),
        (2, "bbbbbb bbcccb bbcccb bbbbbb bbbbbb bbbbbb"),
        (3, "bbbbbb bbcccb hhcccb hhhhbb bbbbbb bbbbbb"),
        (HIDDEN, "bbbbbb bbcccb bbcccb bhhbbb bhhbbb bhhbbb"),
    ];
    with_trials(|both| {
        for bits in 0..128 {
            ask(both, "makeHitArea", &[f64::from(bits).into()]);
            let rows = DOWN.map(|y| ACROSS.map(|x| over(both, x, y).remove(0)).iter().collect::<String>());
            if let Some((_, map)) = MAPS.iter().find(|(known, _)| *known == bits) {
                assert_eq!(rows.join(" "), *map, "{bits}");
            }
        }
    });
}

/// Flash catches the mouse with lines too, and then with a pixel at least.
#[test]
#[ignore = "needs the game's executable and files"]
fn lines_do_not_catch_the_mouse() {
    with_trials(|both| {
        for (thickness, scale) in [(1.0, 1.0), (10.0, 1.0), (10.0, 0.5), (0.1, 1.0)] {
            for is_filled in [true, false] {
                ask(both, "makeLined", &[thickness.into(), scale.into(), is_filled.into()]);
                let edge = 100.0 + 100.0 * scale as f32;
                for step in -14_i8..14 {
                    let beside = f32::from(step) * 0.5 + 0.2;
                    let is_over = over(both, edge + beside, 130.0) == "lined";
                    assert_eq!(is_over, is_filled && beside < 0.0, "{thickness} {scale} {beside}");
                }
            }
        }
    });
}

/// Maps are behind masks that are scaled eightfold, where a wrong edge is half a pixel off.
#[test]
#[ignore = "needs the game's executable and files"]
fn shapes_begin_at_their_edges_and_end_before_them() {
    /// Twentieths of a pixel for a box of 10 pixels.
    const SIZE: f64 = 200.0;
    /// So many tenths of a twentieth are tried on both sides of each edge, a little beside whole ones.
    const TENTHS: i8 = 30;
    with_trials(|both| {
        for is_mask in [false, true] {
            for (left, scale) in [(919.0, 7.84), (919.0, 1.0), (1000.0, 2.5), (1003.0, 0.7)] {
                ask(both, "makeMask", &[left.into(), scale.into(), is_mask.into()]);
                let wanted = if is_mask { "masked" } else { "scaled" };
                for (is_left, edge) in [(true, left), (false, left + SIZE * scale)] {
                    for tenth in -TENTHS..TENTHS {
                        let at = ((edge + f64::from(tenth) / 10.0 + 0.03) / 20.0) as f32;
                        let inside = (left / 20.0 + 3.3) as f32;
                        for [x, y] in [[at, inside], [inside, at]] {
                            // Something is only heard of a mouse that has moved.
                            over(both, 5.0, 5.0);
                            let is_over = over(both, x, y) == wanted;
                            assert_eq!(is_over, is_left == (tenth >= 0), "{is_mask} {left} {scale} {tenth}");
                        }
                    }
                }
            }
        }
    });
}

/// A click on the map puts a marker where the mouse is, and a twentieth of a pixel is some steps there.
#[test]
#[ignore = "needs the game's executable and files"]
fn clips_know_where_the_mouse_is() {
    with_trials(|both| {
        for step in 0..200_u8 {
            let [x, y] = [100.003 + f32::from(step) * 0.13, 333.003 - f32::from(step) * 1.11];
            send(both, Input::MouseMove { x, y });
            let found = both_give(both, "mouseIn");
            // The stage says the nearest twentieth, and none is as near as another here.
            let Data::Number(on_stage) = items(&found)[0] else { panic!("places are numbers") };
            assert!((on_stage - f64::from(x)).abs() < 0.0251, "{x}: {on_stage}");
        }
    });
}

/// The list of saves shows a part of a picture, whose rest lies over other things.
#[test]
#[ignore = "needs the game's executable and files"]
fn loaded_pictures_are_hit_where_they_are_seen() {
    let pictures = vec![Picture { name: "Trial".to_owned(), size: [150, 150] }];
    with_trials_in(&Opening { pictures, ..Opening::default() }, |both| {
        ask(both, "makePictured", &[]);
        both.run(5);
        assert_eq!(over(both, 120.0, 120.0), "picture");
        assert_eq!(over(both, 140.0, 140.0), "lined");
        assert_eq!(over(both, 140.0, 50.0), "stage");
    });
}

/// The mouse lies between the 20ths of a pixel for boxes that are scaled or turned, and only the result is rounded.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_mouse_is_at_the_same_place_of_a_box() {
    /// The fourth and sixth box are so small that an error in the last of 32 bits is a few 20ths of a pixel there.
    const ROUNDED: f64 = 0.4;
    const TWENTIETH: f64 = 0.0501;
    with_trials(|both| {
        ask(both, "makeTurned", &[]);
        for (x, y) in [(150.0, 90.0), (150.5, 90.3), (33.33, 444.44), (700.77, 12.34), (100.35, 77.7), (100.36, 77.71)]
        {
            send(both, Input::MouseMove { x, y });
            let [game, ruffle] = call(both, "miceOnTurned");
            for (index, (game, ruffle)) in items(&game).iter().zip(items(&ruffle)).enumerate() {
                let allowed = if index == 6 || index == 7 { ROUNDED } else { TWENTIETH };
                for pair in items(game).iter().zip(items(ruffle)) {
                    let (Data::Number(left), Data::Number(right)) = pair else { panic!("places are numbers") };
                    assert!((left - right).abs() <= allowed, "{x} {y}, box {index}: {game:?} {ruffle:?}");
                }
            }
        }
    });
}

/// The events of a box from 100 to 200, by their names.
fn heard(both: &mut Both) -> Vec<String> {
    let events = both_give(both, "takeEvents");
    let names = items(&events).iter().map(|event| match event {
        Data::Text(name) => name.clone(),
        other => panic!("{other:?} is no name"),
    });
    names.collect()
}

/// Going out comes before being out, and nothing is heard of a button that is let go beside what it was pressed on.
#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_hear_of_the_mouse_in_the_same_order() {
    let [beside, on] = [50.0, 150.0];
    let go = |x| Input::MouseMove { x, y: 150.0 };
    let press = |x| Input::MouseDown { x, y: 150.0 };
    let release = |x| Input::MouseUp { x, y: 150.0 };
    let steps: [(Input, &[&str]); 12] = [
        (go(on), &["mouseMove", "rollOver", "mouseOver"]),
        (press(on), &["mouseDown"]),
        (release(on), &["mouseUp", "click"]),
        (go(beside), &["rollOut", "mouseOut"]),
        (go(on), &["mouseMove", "rollOver", "mouseOver"]),
        (press(on), &["mouseDown"]),
        (go(beside), &["rollOut", "mouseOut"]),
        (release(beside), &[]),
        (press(beside), &[]),
        (go(on), &["mouseMove", "rollOver", "mouseOver"]),
        (release(on), &["mouseUp"]),
        (Input::MouseWheel { x: on, y: 150.0, lines: 3 }, &["mouseWheel"]),
    ];
    with_trials(|both| {
        ask(both, "watchMouse", &[false.into()]);
        for (index, (input, expected)) in steps.into_iter().enumerate() {
            send(both, input);
            let expected: Vec<_> = expected.iter().map(|name| format!("{name} flash.events::MouseEvent")).collect();
            assert_eq!(heard(both), expected, "{index}: {input:?}");
        }
    });
}

/// A list that is filled anew selects what came under the mouse, and a key of the same step is still for the old entry.
#[test]
#[ignore = "needs the game's executable and files"]
fn keys_come_before_what_comes_under_the_mouse() {
    /// Of the arrow to the left.
    const LEFT: u32 = 37;
    with_trials(|both| {
        send(both, Input::MouseMove { x: 150.0, y: 150.0 });
        ask(both, "watchKeys", &[]);
        ask(both, "watchMouse", &[false.into()]);
        send(both, Input::KeyDown(LEFT));
        let event = |name: &str| format!("{name} flash.events::MouseEvent");
        assert_eq!(heard(both), ["key".to_owned(), event("rollOver"), event("mouseOver")]);
    });
}

/// Once a movie has switched the additions of Scaleform on, events of the mouse tell which button it was. The grid of
/// perks asks each click for it.
#[test]
#[ignore = "needs the game's executable and files"]
fn events_of_the_mouse_know_the_button() {
    with_trials(|both| {
        ask(both, "watchMouse", &[true.into()]);
        send(both, Input::MouseMove { x: 150.0, y: 150.0 });
        both.run(1);
        heard(both);
        send(both, Input::MouseDown { x: 150.0, y: 150.0 });
        // The button, the mouse, and how deep in others the thing lies
        assert_eq!(heard(both), ["mouseDown scaleform.gfx::MouseEventEx  0 0 0"]);
        send(both, Input::MouseUp { x: 150.0, y: 150.0 });
        let extended = "scaleform.gfx::MouseEventEx  0 0 0";
        assert_eq!(heard(both), [format!("mouseUp {extended}"), format!("click {extended}")]);
    });
}

/// Lists change under a mouse that does not move.
#[test]
#[ignore = "needs the game's executable and files"]
fn what_comes_under_the_mouse_hears_of_it() {
    with_trials(|both| {
        send(both, Input::MouseMove { x: 150.0, y: 150.0 });
        ask(both, "watchMouse", &[false.into()]);
        assert!(heard(both).is_empty());
        both.run(1);
        assert_eq!(heard(both).len(), 2);
        for is_shown in [false, true] {
            ask(both, "showTarget", &[is_shown.into()]);
            assert!(heard(both).is_empty());
            both.run(1);
            let first = if is_shown { "rollOver flash.events::MouseEvent" } else { "rollOut flash.events::MouseEvent" };
            assert_eq!(heard(both)[0], first);
            both.run(1);
            assert!(heard(both).is_empty());
        }
    });
}

/// Flash takes the focus from what is hidden or taken away, and the keys would go nowhere then.
#[test]
#[ignore = "needs the game's executable and files"]
fn hidden_things_keep_the_focus() {
    with_trials(|both| {
        assert_eq!(both_give(both, "focusAfter"), Data::List(vec![true.into(); 2 * 4]));
    });
}

/// Somebody who clicks on a line that is cut off at the lower edge gets to see all of it.
#[test]
#[ignore = "needs the game's executable and files"]
fn a_click_shows_the_whole_line() {
    with_trials(|both| {
        ask(both, "showPage", &[]);
        both.run(1);
        // Lines are 28 pixels high, and the field is 100.
        for (y, first) in [(10.0, 1.0), (80.0, 1.0), (95.0, 2.0), (95.0, 3.0), (10.0, 3.0), (30.0, 3.0)] {
            send(both, Input::MouseMove { x: 5.0, y });
            send(both, Input::MouseDown { x: 5.0, y });
            send(both, Input::MouseUp { x: 5.0, y });
            assert_eq!(both_give(both, "firstLine"), first.into(), "after a click at {y}");
        }
    });
}
