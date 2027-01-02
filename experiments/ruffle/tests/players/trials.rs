//! What Scaleform does in another way than Flash, one by one. `Trials.as` does the same in both players.

use f4_oracle::{player::Data, scaleform::MENUS};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::Mods,
};

/// Calls a function of `Trials.as` in both players.
fn call(both: &mut Both, name: &str) -> [Data; 2] {
    both.call(&format!("root1.Trials.{name}"), &[]).map(|answer| answer.unwrap_or_else(|| panic!("{name} ends badly")))
}

fn with_trials(action: impl FnOnce(&mut Both)) {
    let mods = Mods::trials();
    with_scaleform(&mods.files, |scaleform| {
        let menu = MENUS.iter().find(|menu| menu.name == "CursorMenu").unwrap();
        let mut both = Both::open_menu(scaleform, &mods.files, menu).unwrap();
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
