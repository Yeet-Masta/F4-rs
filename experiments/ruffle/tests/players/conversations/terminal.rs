//! Terminals: pages of text with things to choose, and the game of words by which they are hacked. The menu with the
//! buttons below is a movie of its own.

use f4_oracle::player::{Action, Answers, Data, Opening, Picture, Target};

use super::{Conversation, Move, call, dice::Dice, first, hold_all, set, whole};

const MENU: &str = "root1.TerminalBase_mc";
const BUTTONS: &str = "root1.TerminalMenuButtons_mc";
const ENTER: u32 = 13;
const ARROWS: [u32; 2] = [38, 40];

const HEADER: &str = "ROBCO INDUSTRIES UNIFIED OPERATING SYSTEM\nCOPYRIGHT 2075-2077 ROBCO INDUSTRIES\n-Server 1-";
const WELCOME: &str = "Welcome to ROBCO Industries (TM) Termlink";

/// The letters of a line and the lines of the game of words, as the game gives them to the movie.
const BOARD: [u32; 2] = [39, 17];
/// The lines that have words.
const LINES: u32 = 16;

/// What the game answers from the beginning, and what it keeps of the movie.
fn opening() -> Opening {
    let keep = |index, name: &str| Action::Keep { object: Target::argument(index), name: name.to_owned() };
    Opening {
        answers: vec![
            Answers::always("GetDisplayRate", whole(60)),
            Answers::always("GetHackingBoardCharWidth", whole(BOARD[0])),
            Answers::always("GetHackingBoardCharHeight", whole(BOARD[1])),
            Answers::always("GetNumGuesses", whole(4)),
            Answers::always("GetStartingListPosition", whole(0)),
            Answers::always(
                "RegisterTerminalElements",
                vec![keep(0, "header"), keep(1, "welcome"), keep(2, "text"), keep(3, "answer"), keep(4, "list")],
            ),
        ],
        pictures: vec![Picture { name: "TerminalPicture".to_owned(), size: [512, 256] }],
        ..Opening::default()
    }
}

/// The game fills in what somebody can choose.
fn choices(dice: &mut Dice) -> Vec<Move> {
    let list = || Target::kept("list");
    let count = dice.pick(&[0, 1, 3, 12, 14, 20]);
    let items = (0..count).map(|index| {
        let text = format!("[{} {index}]", dice.pick(&["Open the door", "Read the log of somebody", "Back"]));
        Data::from([("fullText", text.as_str().into()), ("text", "".into())])
    });
    let items = items.collect();
    vec![
        Move::Act(Action::set(list(), [("selectedIndex", (-1.0).into())])),
        Move::Act(Action::Fill { list: list().at("entryList"), items }),
        Move::Act(Action::call(list(), "InvalidateData", vec![])),
    ]
}

fn text(dice: &mut Dice) -> Data {
    let sentence = dice.pick(&[
        "The reactor is closed until further notice. ",
        "Notes\r\n\r\n- Check the lights\r\n- Feed the cat\r\n",
        "Averyverylongwordwithoutaspaceanywhereinitwhichhastobebrokensomewhereasitdoesnotfitintothelineatall ",
        "\n",
    ]);
    sentence.repeat(dice.pick(&[0, 1, 5, 30])).as_str().into()
}

fn pages() -> Conversation {
    Conversation {
        menu: "TerminalMenu",
        object: MENU,
        opening: opening(),
        begin: vec![
            first(MENU, "RegisterTerminalElements", vec![false.into()]),
            first(MENU, "SetDisplayMode", vec![false.into()]),
        ],
        game: vec![
            choices,
            |dice| {
                let mut page = vec![
                    set("headerText", HEADER),
                    set("welcomeText", WELCOME),
                    set("displayText", text(dice)),
                    set("responseText", " "),
                ];
                page.extend(choices(dice));
                page
            },
            |_| vec![call("FinishAnimatingText", [])],
            |_| vec![call("IsTextAnimating", [])],
            |_| vec![call("IsDisplayTextDone", []), call("DisplayTextNextPage", [])],
            |dice| vec![set("responseText", dice.pick(&["Opening the door...", "", " ", "Done."]))],
            |_| vec![call("LoadDisplayImage", ["TerminalPicture".into()])],
            |dice| vec![set("MenuItemList_mc.visible", dice.is_lucky())],
            |dice| vec![set("MenuItemList_mc.disableInput", dice.is_lucky())],
        ],
        actions: &["Accept", "Activate", "Cancel"],
        keys: &[ENTER, ARROWS[0], ARROWS[1], 33, 34],
    }
}

/// The lines of the game of words: in two columns an address each, and twelve letters.
fn board(dice: &mut Dice) -> String {
    const GARBAGE: &[u8] = b"!@#$%^*()_+=-`[]{}|;':,./<>?\\\"";
    let mut text = String::new();
    for line in 0..LINES {
        for column in 0..2 {
            let address = 0xf4a0 + (line + LINES * column) * 12;
            text.push_str(&format!("0x{address:04X} "));
            if dice.below(4) == 0 {
                text.push_str(&format!("{}DOORS{}", "(".repeat(3), ")".repeat(4)));
            } else {
                text.extend((0..12).map(|_| char::from(dice.pick(GARBAGE))));
            }
            text.push(if column == 0 { ' ' } else { '\n' });
        }
    }
    text
}

fn hacking() -> Conversation {
    Conversation {
        menu: "TerminalMenu",
        object: MENU,
        opening: opening(),
        begin: {
            let mut begin = vec![
                first(MENU, "RegisterTerminalElements", vec![false.into()]),
                // The size of the letters is measured with a text that is there already.
                first(MENU, "FinishAnimatingText", vec![]),
            ];
            let board = board(&mut Dice::new(1));
            let set = |name, text: &str| {
                f4_oracle::player::Step::Game(Action::set(Target::movie(MENU), [(name, text.into())]))
            };
            begin.extend([
                set("headerText", "Welcome to ROBCO Industries (TM) Termlink"),
                set("welcomeText", "Password Required"),
                set("displayText", &board),
                first(MENU, "SetDisplayMode", vec![true.into()]),
            ]);
            begin
        },
        game: vec![
            |dice| vec![set("displayText", board(dice).as_str())],
            |_| vec![call("FinishAnimatingText", [])],
            |dice| {
                let letter = dice.below(BOARD[0] * LINES);
                let lit = |letter: u32, text: &str| [whole(letter), text.into()];
                let [first, words] = lit(letter, dice.pick(&["DOORS", "(", "<!?@>", "W"]));
                let [second, rest] =
                    if dice.is_lucky() { lit(letter + 20, "WORD") } else { [(-1.0).into(), "".into()] };
                vec![call("ShowHackingHighlight", [first, words, second, rest])]
            },
            |_| vec![call("ShowHackingHighlight", [(-1.0).into(), "".into(), (-1.0).into(), "".into()])],
            |dice| {
                let log = dice.pick(&["DOORS", "Entry denied.", "Likeness=2", "Dud Removed.", "Tries Reset."]);
                vec![call("PushResponseLog", [log.into(), dice.is_lucky().into()])]
            },
            |_| vec![call("RemoveGuessBlock", [])],
            |dice| vec![call("ShowHackingGuesses", [dice.is_lucky().into()])],
            |dice| vec![set("responseText", dice.pick(&["DOORS", "<", "W", " "]))],
            |dice| vec![Move::Answer(Answers::always("GetNumGuesses", whole(dice.below(6))))],
        ],
        actions: &["Accept", "Activate"],
        keys: &[ENTER, ARROWS[0], ARROWS[1]],
    }
}

fn buttons() -> Conversation {
    Conversation {
        menu: "TerminalMenuButtons",
        object: BUTTONS,
        opening: Opening::default(),
        begin: vec![],
        game: vec![
            |dice| vec![call("SetExitButtonText", [dice.pick(&["$EXIT", "$BACK", "Log off"]).into()])],
            |dice| vec![call("SetHolotapeButtonText", [dice.pick(&["$HOLOTAPE", "$Eject Holotape"]).into()])],
            |_| vec![call("ToggleHolotapeButtonState", [])],
        ],
        actions: &[],
        keys: &[9, 82],
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn terminals_are_read_in_the_same_way() {
    hold_all(
        &[pages()],
        &[
            "GetDisplayImageTextureName",
            "GetHackingBoardCharHeight",
            "GetHackingBoardCharWidth",
            "GetNumGuesses",
            "HolotapeActivate",
            "OnMenuItemSelect",
            "SelectHackingWord",
            "ValidateHackingWord",
        ],
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn terminals_are_hacked_in_the_same_way() {
    hold_all(
        &[hacking()],
        &["GetDisplayImageTextureName", "HolotapeActivate", "OnMenuItemSelect", "ValidateHackingWord"],
    );
}

#[test]
#[ignore = "needs the game's executable and files"]
fn buttons_of_terminals_do_the_same() {
    hold_all(&[buttons()], &[]);
}
