//! Somebody talks with a person, and has up to four answers to choose from.

use f4_oracle::player::Opening;

use super::{Conversation, call, first, hold_all, whole};

const MENU: &str = "root1.Menu_mc";

const ANSWERS: [&str; 8] = [
    "Yes",
    "No",
    "I don't know",
    "Who are you?",
    "Hate newspapers",
    "",
    "$CANCEL",
    "A very long answer that needs more room than the button has",
];

fn dialogue() -> Conversation {
    let mut begin = vec![first(MENU, "EnableMenu", vec![])];
    // The menu is seen when the last of them is there.
    for (button, answer) in (0..).zip(&ANSWERS[..4]) {
        begin.push(first(MENU, "SetButtonText", vec![whole(button), (*answer).into()]));
    }
    begin.push(first(MENU, "ShowButtonHelp", vec![]));
    Conversation {
        menu: "DialogueMenu",
        object: MENU,
        opening: Opening::default(),
        begin,
        game: vec![
            |_| vec![call("EnableMenu", [])],
            |_| vec![call("DisableMenu", [])],
            |_| vec![call("ShowButtonHelp", [])],
            |_| vec![call("HideButtonHelp", [])],
            |_| vec![call("PlaySpeechChallengeAnim", [])],
            |dice| vec![call("SetButtonText", [whole(dice.below(4)), dice.pick(&ANSWERS).into()])],
            |dice| {
                let texts = (0..4).map(|button| call("SetButtonText", [whole(button), dice.pick(&ANSWERS).into()]));
                texts.chain([call("ShowButtonHelp", [])]).collect()
            },
        ],
        actions: &["MultiActivateA", "MultiActivateB", "MultiActivateX", "MultiActivateY", "Accept"],
        keys: &[37, 38, 39, 40],
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn answers_are_chosen_in_the_same_way() {
    hold_all(&[dialogue()], &[]);
}
