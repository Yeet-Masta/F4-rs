//! The list of saves in the main menu.

use super::{ENTER, press_key};
use crate::player::{Action, Answer, Answers, Data, Opening, Picture, Script, Step, Target};

const DOWN: u32 = 40;

/// A save, as the list shows it.
struct Save {
    place: &'static str,
    /// Days, hours and minutes, with what stands for them, first short and then in full.
    time: &'static str,
}

const SAVES: [Save; 3] = [
    Save { place: "Sanctuary", time: "0d.2h.15m.0 days.2 hours.15 minutes" },
    Save { place: "Red Rocket", time: "0d.1h.40m.0 days.1 hours.40 minutes" },
    Save { place: "Vault 111", time: "0d.0h.20m.0 days.0 hours.20 minutes" },
];

/// Somebody opens the list of saves, and looks at the first and the second one.
pub fn saves() -> Script {
    let menu = Target::movie("root1.Menu_mc");
    let list = || Target::kept("list");
    let panel = || Target::kept("panel");

    // The game makes room for all saves first, and then fills in a few in every frame.
    let fill_list = || {
        let mut actions = vec![Action::Keep { object: Target::argument(0), name: "list".to_owned() }];
        actions.push(Action::Fill { list: list(), items: SAVES.iter().map(|_| Data::Object(vec![])).collect() });
        actions.extend(SAVES.iter().enumerate().map(|(index, save)| {
            Action::set(
                list().at(&index.to_string()),
                [("text", save.place.into()), ("loaded", true.into()), ("playTime", save.time.into())],
            )
        }));
        actions.push(Action::call(panel(), "onSaveLoadBatchComplete", vec![true.into()]));
        Answer::from(actions)
    };
    // The details of a save come when it has been selected for a while: of the first one already when the game fills the
    // list at the start, then when somebody opens it, and last of the second one.
    let details = [0, 0, 1].map(|index| {
        let save = &SAVES[index];
        let level = 4.0 - index as f64;
        Answer::from(vec![
            Action::set(
                Target::argument(1),
                [
                    ("corrupt", false.into()),
                    ("obsolete", false.into()),
                    ("name", "Nora".into()),
                    ("level", level.into()),
                    ("progress", 0.5.into()),
                    ("loaded", true.into()),
                    ("text", save.place.into()),
                    ("playTime", save.time.into()),
                ],
            ),
            Action::call(panel(), "ShowScreenshot", vec![]),
        ])
    });
    let opening = Opening {
        answers: vec![
            Answers::always(
                "RegisterSaveLoadPanel",
                Answer::from(vec![
                    Action::Keep { object: Target::argument(0), name: "panel".to_owned() },
                    // How long a save has to be selected, in thousandths of a second.
                    Action::call(panel(), "ConfigureScreenshotDelayTimer", vec![450.0.into(), 200.0.into()]),
                ]),
            ),
            Answers::always("InitialPopulateLoadList", fill_list()),
            Answers::always("PopulateLoadList", fill_list()),
            Answers::in_turn("PrepSaveGameScreenshot", details),
            Answers::always("GetHasSavedGames", Data::Bool(true)),
            Answers::always("IsMainMenuReady", Data::Bool(true)),
            Answers::always("GetShowCreationClubOption", Data::Bool(false)),
            Answers::always("GetShowBethesdaNetOption", Data::Bool(false)),
            Answers::always("AreModsLoaded", Data::Bool(false)),
        ],
        pictures: vec![Picture { name: "BGSSaveLoadHeader_Screenshot".to_owned(), size: [640, 384] }],
        ..Opening::default()
    };

    let mut steps = vec![
        Step::Game(Action::call(menu.clone(), "InitMenu", vec![])),
        // Whether one can quit, buy add-ons, has nothing selected at first, and can change who plays.
        Step::Game(Action::call(menu.clone(), "InitList", vec![true.into(), false.into(), true.into(), false.into()])),
        Step::Frames(30),
        Step::Look,
    ];
    // Somebody presses any key, and the game lets the menu go on.
    steps.extend([Step::Game(Action::call(menu, "SetToMenu", vec![])), Step::Frames(5)]);
    // Down to the third entry, as none is selected at first, and into the list of saves. The details come after a fifth of a second.
    steps.extend([DOWN, DOWN, DOWN, ENTER].into_iter().flat_map(press_key));
    steps.extend([Step::Frames(15), Step::Look]);
    steps.extend(press_key(DOWN));
    steps.extend([Step::Frames(15), Step::Look]);
    Script { menu: "MainMenu", opening, steps }
}
