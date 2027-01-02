//! How people move.

use std::ops::RangeInclusive;

use f4_save::actor::{
    Movement,
    movement::{helper::Helper, message::Message},
};

use crate::{
    loaded::as_loaded,
    made_up::{Maker, checksum, front, movement_bytes, read_movement},
    original::{Classes, FormKind, Mover, Original},
    same::assert_same_as,
};

/// Takes out what the game does not write again here.
fn strip(movement: &mut Movement) {
    movement.idle = None;
    movement.messages.0.retain(|message| !matches!(message, Message::PlayIdle(_)));
    for helper in &mut movement.helpers.0 {
        match helper {
            // The game remembers as many frames as fit into that time. Somebody here always has room for one more.
            Helper::Progress(progress) => {
                const FRAMES_PER_SECOND: f32 = 30.0;
                progress.window = (progress.marks.0.len() as f32 + 1.5) / FRAMES_PER_SECOND;
            }
            // That comes out of the curve.
            Helper::Flyer(flyer) => flyer.samples = 0,
            _ => {}
        }
    }
}

/// Lets the game load and save how somebody moves.
fn compare(original: &Original, forms: FormKind, mut movement: Movement) {
    strip(&mut movement);
    let (bytes, numbers) = movement_bytes(&movement);
    let mut mover = Mover::new(original);
    mover.load(original, &bytes);
    let theirs = read_movement(&mover.save(original), &numbers);
    assert_same_as(&movement, &theirs, as_loaded(forms));
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_movements_are_loaded_and_saved_the_same() {
    let original = Original::new();
    let mut maker = Maker::new(1);
    for _ in 0..40 {
        compare(&original, FormKind::Person, *maker.person(&front::movement()).movement.expect("they move"));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn each_helper_is_loaded_and_saved_the_same() {
    /// All but those that only older versions of the game wrote, and that are never saved again.
    const HELPERS: [RangeInclusive<u8>; 8] = [0..=1, 3..=5, 7..=8, 10..=22, 128..=128, 130..=136, 139..=139, 141..=141];
    const STAGES: RangeInclusive<u8> = 0..=4;

    let original = Original::new();
    let mut maker = Maker::new(2);
    let helpers = HELPERS.into_iter().flatten().map(front::helper);
    for front in STAGES.map(front::stage).chain(helpers) {
        for _ in 0..3 {
            compare(&original, FormKind::Person, *maker.person(&front).movement.expect("they move"));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn each_message_and_request_is_loaded_and_saved_the_same() {
    let original = Original::new();
    let mut maker = Maker::new(3);
    let messages = original.classes(Classes::Messages).into_iter().map(front::message);
    let requests = original.classes(Classes::Requests).into_iter().map(front::request);
    for front in messages.chain(requests) {
        for _ in 0..3 {
            compare(&original, FormKind::Person, *maker.person(&front).movement.expect("they move"));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn idles_of_flights_are_loaded_and_saved_the_same() {
    let original = Original::new();
    original.let_forms_be(FormKind::Idle);
    let mut maker = Maker::new(4);
    for request in ["Fly", "FlyAction", "FlyHover", "FlyLand", "FlyOrbit", "FlyTakeOff"] {
        for _ in 0..5 {
            let front = front::request(checksum(&format!("PathingRequest{request}")));
            compare(&original, FormKind::Idle, *maker.person(&front).movement.expect("they move"));
        }
    }
}
