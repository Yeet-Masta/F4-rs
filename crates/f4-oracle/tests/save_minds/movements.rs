//! How people move.

use std::collections::HashMap;

use f4_save::actor::{Movement, movement::message::Message};

use crate::{
    made_up::{Made, Maker, movement_bytes, read_movement},
    original::{Mover, Original},
    same::assert_same_as,
};

/// Takes out what the game does not write again here.
fn strip(movement: &mut Movement) {
    movement.idle = None;
    movement.messages.0.retain(|message| !matches!(message, Message::PlayIdle(_)));
}

/// What kind of thing a number stands for at the end of `text`. Each kind has numbers of its own.
fn shared_kind(text: &[String]) -> &'static str {
    let [.., around, line] = text else { return "thing" };
    if line.contains("path: ") {
        "path"
    } else if line.contains("request: ") || around.trim_start().starts_with("Path") {
        "request"
    } else {
        "thing"
    }
}

/// Puts places into the form in which the game has them once they are loaded.
///
/// A triangle without a mesh means nothing, and a cell that does not exist is none at all. Things that several others
/// share have new numbers, so they are counted here.
pub fn places_as_loaded(text: String) -> String {
    let mut loaded = Vec::new();
    let mut numbers = HashMap::new();
    for line in text.lines() {
        let before = loaded.last().map_or("", |line: &String| line.trim());
        let (name, room) = (line.trim_start(), line.len() - line.trim_start().len());
        if before.ends_with("Here(") || before.ends_with("Before(") {
            let next = numbers.len() + 1;
            let number = numbers.entry((shared_kind(&loaded), name.to_owned())).or_insert(next);
            loaded.push(format!("{:room$}thing {number},", ""));
            continue;
        }
        if name.starts_with("triangle: ") && before == "mesh: 00000000," {
            loaded.push(format!("{:room$}triangle: {},", "", u16::MAX));
        } else if name == ")," && before == "00000000," && loaded.iter().rev().nth(1).is_some_and(|line| line.ends_with("around: Room("))
        {
            loaded.truncate(loaded.len() - 2);
            loaded.push(format!("{:room$}around: Unknown,", ""));
        } else {
            loaded.push(line.to_owned());
        }
    }
    loaded.join("\n")
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_movements_are_loaded_and_saved_the_same() {
    let original = Original::new();
    let mut maker = Maker::new(std::env::var("SEED").map_or(1, |s| s.parse().unwrap()));
    for _ in 0..100 {
        let mut movement = *maker.person(Made::Movement).movement.expect("they move");
        strip(&mut movement);
        let (bytes, numbers) = movement_bytes(&movement);
        let mut mover = Mover::new(&original);
        mover.load(&original, &bytes);
        let theirs = read_movement(&mover.save(&original), &numbers);
        assert_same_as(&movement, &theirs, places_as_loaded);
    }
}
