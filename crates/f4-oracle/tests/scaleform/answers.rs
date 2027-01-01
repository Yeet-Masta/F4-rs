//! Menus with a made-up game behind them, which answers what they call.

use std::panic::{self, AssertUnwindSafe};

use f4_oracle::{
    game::game,
    player::{Action, Answer, Answers, Call, Controls, Data, Message, Opening, Script, Seen, Shown, Target},
    scaleform::{
        Scaleform,
        scripts::{self, PAGES},
    },
};

use super::{files, menu};

/// Runs these scripts one after the other.
fn play<const N: usize>(scripts: [&Script; N]) -> [Vec<Seen>; N] {
    game().with_scaleform(files(), |scaleform| scripts.map(|script| play_in(scaleform, script)))
}

fn play_in(scaleform: &mut Scaleform, script: &Script) -> Vec<Seen> {
    scaleform.play(script).unwrap_or_else(|error| panic!("{}: {error:?}", script.menu))
}

/// What is seen at something in the movie.
fn part<'a>(seen: &'a Seen, path: &str) -> &'a Shown {
    let stage = seen.shown.as_ref().expect("there is a stage");
    stage.find("root1").and_then(|root| root.find(path)).unwrap_or_else(|| panic!("nothing is at {path}"))
}

/// All text that can be seen in something, from back to front. The pictures of keys are letters of a font, and left out.
fn texts(shown: &Shown) -> Vec<&str> {
    if !shown.is_visible {
        return Vec::new();
    }
    let text = shown.text.as_deref().filter(|text| !text.trim().is_empty() && shown.name != "Icon_tf");
    text.into_iter().chain(shown.children.iter().flat_map(texts)).collect()
}

/// The first thing of this class.
fn of_class<'a>(shown: &'a Shown, class: &str) -> Option<&'a Shown> {
    if shown.class == class { Some(shown) } else { shown.children.iter().find_map(|child| of_class(child, class)) }
}

fn names(calls: &[Call]) -> Vec<&str> {
    calls.iter().map(|call| &*call.name).collect()
}

const PIPBOY: &str = "Menu_mc";

/// What the bottom of each page says.
const BOTTOM: [&[&str]; 5] = [
    &["HP  77/120", "LEVEL 4", "AP  65/90"],
    &["45/210", "321"],
    // The year counts from 2000.
    &["10.23.2287", "9:30 AM"],
    &["10.23.2287", "9:30 AM"],
    &[],
];

/// What the tabs of each page say, without the bottom and the buttons.
const TABS: [&[&[&str]]; 5] = [
    &[
        // The name, damage, and resistance to two kinds of it.
        &["Nora", "18", "25", "10"],
        &[
            "Strength",
            "1",
            "Perception",
            "2",
            "Endurance",
            "3",
            "Charisma",
            "4",
            "Intelligence",
            "5",
            "Agility",
            "6",
            "Luck",
            "7",
            "What Strength does.",
        ],
        &["Gun Nut", "Rank 1 weapon mods."],
    ],
    &[
        // A card shows its last line first, and no more of a number than it is told.
        &["10mm Pistol", "Baseball Bat", "Value", "50", "Weight", "3"],
        &["Vault Suit", "Value", "50", "Weight", "3"],
        &["Stimpak (6)", "Value", "50", "Weight", "3"],
        &["Bobby Pin (12)", "Value", "50", "Weight", "3"],
        &["Wrench (2)", "Value", "50", "Weight", "3"],
        &["Short Barrel", "Value", "50", "Weight", "3"],
        &["10mm Round (87)", "Value", "50", "Weight", "3"],
    ],
    &[
        &["Talk to Codsworth", "Out of Time"],
        &[
            "People",
            "31",
            "Food",
            "32",
            "Water",
            "33",
            "Power",
            "34",
            "Defense",
            "35",
            "Beds",
            "36",
            "Happiness",
            "37",
            "Sanctuary",
        ],
        &["General", "Locations Discovered", "17"],
    ],
    // Somebody points at the marker on the first one.
    &[&["Sanctuary Hills"], &[]],
    &[&["Diamond City Radio", "Classical Radio"]],
];

#[test]
#[ignore = "needs the game's executable and files"]
fn every_page_of_the_pipboy_shows_what_the_game_says() {
    const CLASSES: [&str; 5] =
        ["Pipboy_StatsPage", "Pipboy_InvPage", "Pipboy_DataPage", "Pipboy_MapPage", "Pipboy_RadioPage"];

    for controls in [Controls::MouseAndKeyboard, Controls::Gamepad] {
        let [looks] = play([&scripts::pipboy(controls)]);
        let mut looks = looks.iter();
        for (page, (_, tabs)) in PAGES.iter().enumerate() {
            for (tab, name) in tabs.iter().enumerate() {
                let seen = looks.next().expect("there is a look at each tab");
                let what = format!("{controls:?}, page {page}, tab {tab}");
                let shown = of_class(part(seen, PIPBOY), CLASSES[page]).unwrap_or_else(|| panic!("no page: {what}"));
                assert_eq!(texts(shown), TABS[page][tab], "{what}");

                let mut bottom = BOTTOM[page].to_vec();
                match (page, tab) {
                    // With a stimpak, the weapon's damage gives way to health, and with clothes to what they resist.
                    (1, 0) => bottom.push("18"),
                    (1, 1) => bottom.extend(["10", "25"]),
                    (1, 2) => bottom.push("HP"),
                    (3, 0) => bottom.push("Commonwealth"),
                    (3, 1) => bottom.push("Sanctuary"),
                    _ => {}
                }
                assert_eq!(texts(part(seen, "Menu_mc.BottomBar_mc")), bottom, "{what}");
                // Maps and the radio have no names of tabs.
                let header = part(seen, "Menu_mc.Header_mc.TabHeader_mc.AlphaHolder.Selected");
                if page < 3 {
                    assert_eq!(texts(header), [*name], "{what}");
                }
                let errors: Vec<_> =
                    seen.messages.iter().filter(|message| !matches!(message, Message::Trace(_))).collect();
                assert!(errors.is_empty(), "{what}: {errors:?}");
            }
        }
        assert_eq!(looks.next(), None);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_marker_is_where_its_place_in_the_world_is_on_the_map() {
    /// The movie leaves these parts of the picture free at the left and top, and at the right and bottom.
    const EDGES: [f64; 2] = [0.026_855_468_75, 0.028_320_312_5];
    /// Width and height of the picture.
    const SIZE: f64 = 1024.0;

    let [looks] = play([&scripts::pipboy(Controls::MouseAndKeyboard)]);
    let map = of_class(part(&looks[13], PIPBOY), "WorldMapHolder").unwrap();
    let marker = of_class(map.find("MarkerHolder_mc").unwrap(), "EncampmentMarker").unwrap();
    // The map goes from -4000 to 4000 and the marker is at (-1000, 2000), with north at the top.
    let on_map = |part: f64| SIZE * EDGES[0] + part * SIZE * (1.0 - EDGES[1] - EDGES[0]);
    let expected = [on_map(3000.0 / 8000.0), on_map(2000.0 / 8000.0)];
    for (found, expected) in [marker.place.x, marker.place.y].into_iter().zip(expected) {
        assert!((found - expected).abs() < 0.05, "{:?} instead of {expected}", marker.place);
    }
    // The game says that one may go there.
    assert!(texts(part(&looks[13], "Menu_mc.ButtonHintBar_mc")).contains(&"FAST TRAVEL"));
    // On the other map, only its own marker can be seen.
    let page = of_class(part(&looks[14], PIPBOY), "Pipboy_MapPage").unwrap();
    let is_shown = ["WorldMapHolder_mc", "LocalMapHolder_mc"].map(|name| page.find(name).unwrap().is_visible);
    assert_eq!(is_shown, [false, true]);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_hud_shows_health_ammunition_and_a_message() {
    let [looks] = play([&scripts::hud()]);
    let [first, second] = &looks[..] else { panic!("{} looks", looks.len()) };
    for seen in [first, second] {
        let health = part(seen, "LeftMeters_mc.HPMeter_mc");
        assert_eq!(texts(health), ["HP"]);
        assert!((health.find("MeterBar_mc").unwrap().place.scale_x - 0.64).abs() < 1e-4);
        assert_eq!(texts(part(seen, "RightMeters_mc.AmmoCount_mc")), ["087", "012"]);
        assert_eq!(seen.messages, []);
    }
    let message = |seen| texts(part(seen, "HUDNotificationsGroup_mc.Messages_mc"));
    assert_eq!(message(first), ["Stimpak added."]);
    assert!(message(second).is_empty());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_main_menu_shows_the_saves_that_the_game_has() {
    let [looks] = play([&scripts::saves()]);
    let [start, first, second] = &looks[..] else { panic!("{} looks", looks.len()) };
    let entries = ["CONTINUE", "NEW", "LOAD", "SETTINGS", "CREW", "QUIT"];
    assert_eq!(texts(part(start, "Menu_mc.MainPanel_mc.List_mc")), entries);
    assert!(texts(part(start, "Menu_mc.SaveLoadHolder_mc")).is_empty());

    let saves = ["Sanctuary", "2h 15m", "Red Rocket", "1h 40m", "Vault 111", "0h 20m"];
    for (seen, index) in [(first, 0.0), (second, 1.0)] {
        assert_eq!(texts(part(seen, "Menu_mc.SaveLoadHolder_mc.Panel_mc.List_mc")), saves);
        // The movie asks for the details of the save that is selected, and shows who it is of.
        let asked = seen.calls.iter().rfind(|call| call.name == "PrepSaveGameScreenshot");
        assert_eq!(asked.and_then(|call| call.arguments.first()), Some(&Data::Number(index)));
        assert_eq!(texts(part(seen, "Menu_mc.SaveLoadHolder_mc.Panel_mc.PlayerInfo_tf")), ["Nora"]);
    }
    assert!(names(&first.calls).contains(&"PopulateLoadList"));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_container_shows_its_things_and_lets_somebody_take_them() {
    let list = |seen, path: &str| texts(part(seen, path)).into_iter().map(str::to_owned).collect::<Vec<_>>();
    let inside = |seen| list(seen, "FilterHolder_mc.Menu_mc.ContainerList_mc");
    let carried = |seen| list(seen, "FilterHolder_mc.Menu_mc.PlayerInventory_mc.PlayerList_mc");
    let weight = |seen| list(seen, "FilterHolder_mc.Menu_mc.PlayerInventory_mc.PlayerWeight_tf");

    let [looks] = play([&scripts::container()]);
    let [before, after] = &looks[..] else { panic!("{} looks", looks.len()) };
    assert_eq!(texts(part(before, "FilterHolder_mc.Menu_mc.ContainerInventory_mc.ContainerListHeader")), ["TOOLBOX"]);
    assert!(texts(part(before, "FilterHolder_mc.Menu_mc.ButtonHintBar_mc")).contains(&"SORT (WT)"));
    assert_eq!(inside(before), ["Wrench (2)", "Duct Tape (3)", "Stimpak"]);
    assert_eq!((carried(before), weight(before)), (vec!["10mm Pistol".to_owned()], vec!["45/210".to_owned()]));

    // A card for what is selected: the wrench.
    let card = |seen| list(seen, "FilterHolder_mc.Menu_mc.ItemCard_mc");
    for seen in [before, after] {
        assert_eq!(card(seen), ["Value", "8", "Weight", "0.5"]);
        assert_eq!(seen.messages, []);
    }

    // The first thing, one of it, out of the container. What the answer makes the menu call comes after it.
    let taken = Call { name: "transferItem".to_owned(), arguments: vec![0.0.into(), 1.0.into(), true.into()] };
    assert_eq!(after.calls.first(), Some(&taken));
    assert!(names(&after.calls).contains(&"show3D"));
    assert_eq!(inside(after), ["Wrench", "Duct Tape (3)", "Stimpak"]);
    assert_eq!(carried(after), ["10mm Pistol", "Wrench"]);
    assert_eq!(weight(after), ["46/210"]);
}

fn all_scripts() -> [Script; 5] {
    [
        scripts::pipboy(Controls::MouseAndKeyboard),
        scripts::pipboy(Controls::Gamepad),
        scripts::hud(),
        scripts::saves(),
        scripts::container(),
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn menus_do_the_same_again() {
    let scripts = all_scripts();
    game().with_scaleform(files(), |scaleform| {
        let first: Vec<_> = scripts.iter().map(|script| play_in(scaleform, script)).collect();
        // In the other order, so that nothing may be left of the menus before.
        for (script, first) in scripts.iter().zip(&first).rev() {
            assert!(play_in(scaleform, script) == *first, "{} is not the same again", script.menu);
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn every_answer_of_the_scripts_makes_a_difference() {
    game().with_scaleform(files(), |scaleform| {
        for script in all_scripts() {
            let all = play_in(scaleform, &script);
            for index in 0..script.opening.answers.len() {
                let mut fewer = script.clone();
                let Answers { function, .. } = fewer.opening.answers.remove(index);
                // Without it, something that the game wants to work with later can be missing, which ends the script.
                let seen = panic::catch_unwind(AssertUnwindSafe(|| play_in(scaleform, &fewer)));
                assert!(!seen.is_ok_and(|seen| seen == all), "{}: nobody misses {function}", script.menu);
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn answers_follow_each_other_and_the_last_one_stays() {
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        let in_turn = [1.0, 2.0, 3.0].map(|number| Answer::from(Data::Number(number)));
        movie.answer(&Answers::in_turn("executeCommand", in_turn));
        let results = [(); 5].map(|()| {
            movie.call("root1.AnimHolder_mc.Menu_mc.BGSCodeObj.executeCommand", &[]).expect("the function is there")
        });
        assert_eq!(results, [1.0, 2.0, 3.0, 3.0, 3.0].map(Data::Number));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_level_menu_shows_the_level_that_the_game_writes_into_its_object() {
    let experience = [("level", 7.0.into()), ("currXP", 30.0.into()), ("maxXP", 120.0.into())];
    let fill = vec![Action::set(Target::argument(0), experience)];
    let opening = Opening { answers: vec![Answers::always("GetXPInfo", fill)], ..Opening::default() };
    game().with_scaleform(files(), |scaleform| {
        let movie = scaleform.open_menu_with(menu("LevelUpMenu"), &opening).unwrap();
        let text = movie.variable("root1.Menu_mc.XPMeterHolder_mc.textField.text");
        assert_eq!(text, Some("LEVEL 7".into()));
    });
}

/// `Array.forEach` hands over an item, its place, and the list itself.
#[test]
#[ignore = "needs the game's executable and files"]
fn what_a_movie_hands_over_is_filled_and_stays_the_same_object() {
    let list = || Target::kept("list");
    let fill = Answer::from(vec![
        Action::Keep { object: Target::argument(2), name: "list".to_owned() },
        Action::Fill { list: list(), items: vec![Data::from([("name", "first".into())]), 2.0.into()] },
        Action::set(list().at("0"), [("name", "changed".into())]),
    ]);
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        assert!(movie.set_variable("root1.list", &Data::List(vec!["old".into()])));
        movie.answer(&Answers::always("fill", fill));
        movie.act(&Action::call(Target::movie("root1.list"), "forEach", vec![Data::GameFunction("fill".to_owned())]));
        let filled = Data::List(vec![Data::from([("name", "changed".into())]), 2.0.into()]);
        assert_eq!(movie.variable("root1.list"), Some(filled));

        // Later, without a call from the movie.
        movie.act(&Action::Fill { list: list(), items: vec![] });
        assert_eq!(movie.variable("root1.list"), Some(Data::List(vec![])));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
#[should_panic(expected = "the answer to executeCommand: there is no object at Target { start: Argument(0)")]
fn an_answer_that_cannot_be_given_ends_the_test() {
    game().with_scaleform(files(), |scaleform| {
        let mut movie = scaleform.open_menu(menu("Console")).unwrap();
        let fill = vec![Action::Fill { list: Target::argument(0), items: vec![] }];
        movie.answer(&Answers::always("executeCommand", fill));
        movie.call("root1.AnimHolder_mc.Menu_mc.BGSCodeObj.executeCommand", &["no list".into()]);
    });
}
