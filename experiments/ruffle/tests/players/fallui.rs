//! FallUI's HUD, a mod that takes the place of three whole menus: `HUDMenu`, `PromptMenu` and `WorkshopMenu`.

use f4_oracle::{
    player::{Action, Answers, Data, Input, Message, Opening, Shown, Step, Target},
    scaleform::{MENUS, Menu, scripts},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::{FallUi, Mods, WIDGET},
};

use super::{errors, lone_calls, surprises};

/// As long as the movies want them, so that timers of the mod run as often in both players.
const FRAME: f32 = 1.0 / 60.0;
/// How long the mod waits for the game's color of the HUD at most, and then some. It shows nothing before.
const PATIENCE: u32 = 120;
const HUD: &str = "HUDMenu";
const MESSAGES: &str = "root1.HUDNotificationsGroup_mc.Messages_mc";

fn menu(name: &str) -> &'static Menu {
    MENUS.iter().find(|menu| menu.name == name).unwrap_or_else(|| panic!("no menu {name}"))
}

/// Compares all that there is to compare since the last time. Gives how many things are shown.
fn check(both: &mut Both, what: &str) -> usize {
    assert_eq!(surprises(both), Vec::<String>::new(), "{what}");
    assert_eq!(lone_calls(both), [const { Vec::<String>::new() }; 2], "{what}");
    let [game, ruffle] = errors(both);
    assert_eq!(game, ruffle, "{what}");
    let [game, ruffle] = both.take_files().map(|mut files| {
        // Without its own fonts, the mod asks for the class `$MAIN_Font`. Scaleform finds it in `fonts_en.swf`, which the
        // movie imports nothing from, and the mod is content. In Ruffle it looks for this file, and then takes the same
        // font by its name.
        files.retain(|file| !file.ends_with("CustomFonts.swf"));
        files.sort();
        files
    });
    assert_eq!(game, ruffle, "{what}");
    both.shown().0
}

/// What F4SE adds, in a game without any more files of mods.
fn with_extender() -> Opening {
    Opening {
        extender: Some(scripts::f4se(Data::from([]))),
        answers: vec![Answers::always("f4se.GetDirectoryListing", Data::List(Vec::new()))],
        ..Opening::default()
    }
}

/// Somebody clicks everywhere and uses keys, and the game passes on what they stand for.
fn poke(both: &mut Both, object: &str) {
    const KEYS: [u32; 6] = [40, 38, 39, 37, 13, 9];
    const ACTIONS: [&str; 6] = ["Down", "Up", "Accept", "XButton", "RShoulder", "Cancel"];
    for row in 0..4_u8 {
        for column in 0..7_u8 {
            let (x, y) = (f32::from(column) * 180.0 + 90.0, f32::from(row) * 180.0 + 90.0);
            both.act(Input::MouseMove { x, y });
            both.act(Input::MouseDown { x, y });
            both.act(Input::MouseUp { x, y });
        }
    }
    for key in KEYS {
        both.act(Input::KeyDown(key));
        both.act(Input::KeyUp(key));
    }
    for action in ACTIONS {
        for is_pressed in [true, false] {
            let answers = both.call(&format!("{object}.ProcessUserEvent"), &[action.into(), Data::Bool(is_pressed)]);
            assert_eq!(answers[0], answers[1], "{action}");
            both.run(1);
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files, and the mods"]
fn its_menus_do_the_same_with_and_without_the_script_extender() {
    /// The mod looks for other mods that tell it how to sort items.
    const SORTERS: &str = "Data/Interface/ItemSorter/";
    // The root of `PromptMenu` takes no new variables, also in the game, so that `f4se` never gets there.
    let trials = [(HUD, false), (HUD, true), ("PromptMenu", false), ("WorkshopMenu", false), ("WorkshopMenu", true)];

    let mods = Mods::fallui(&FallUi::default());
    with_scaleform(&mods.files, |scaleform| {
        for (name, is_extended) in trials {
            let what = format!("{name}, extender: {is_extended}");
            let opening = if is_extended { with_extender() } else { Opening::default() };
            let menu = menu(name);
            let mut both = Both::open_menu_with(scaleform, &mods.files, menu, &opening).unwrap();
            both.run_frames_of(FRAME, PATIENCE);

            let calls = &both.take_calls();
            let [game, ruffle] = calls.each_ref().map(|calls| {
                let listed = calls.iter().filter(|call| call.name == "f4se.GetDirectoryListing");
                listed.map(|call| call.arguments.clone()).collect::<Vec<_>>()
            });
            assert_eq!(game, ruffle, "{what}");
            let expected = vec![Data::from(SORTERS), "*.xml".into()];
            assert_eq!(game.contains(&expected), is_extended, "{what}");
            assert_eq!(calls[0].len(), calls[1].len(), "{what}");

            check(&mut both, &what);
            poke(&mut both, menu.object.unwrap());
            check(&mut both, &format!("{what}, after input"));
        }
    });
}

/// The mod brings these along. MCM takes them over into its settings.
#[test]
#[ignore = "needs the game's executable and files, and the mods"]
fn its_layouts_look_the_same() {
    const LAYOUTS: [&str; 5] = ["Vanilla HUD", "Vanilla HUD (No TV offset)", "Minimalistic", "Extra fancy", "3D-Demo"];
    const HEALTH: &str = "root1.LeftMeters_mc.HPMeter_mc";

    let mut places = Vec::new();
    for layout in LAYOUTS {
        let mods = Mods::fallui(&FallUi { layout: Some(layout), ..FallUi::default() });
        with_scaleform(&mods.files, |scaleform| {
            let mut both = Both::open_menu_with(scaleform, &mods.files, menu(HUD), &with_extender()).unwrap();
            both.run_frames_of(FRAME, PATIENCE);
            assert!(check(&mut both, layout) > 300);
            places.push(["x", "y", "scaleX"].map(|name| both.variable(&format!("{HEALTH}.{name}"))[1].clone()));
        });
    }
    for index in 2..LAYOUTS.len() {
        assert!(!places[..index].contains(&places[index]), "{} moves nothing", LAYOUTS[index]);
    }
}

/// The game fills this HUD as its own.
#[test]
#[ignore = "needs the game's executable and files, and the mods"]
fn the_game_can_fill_its_hud() {
    let mods = Mods::fallui(&FallUi::default());
    let script = scripts::hud();
    with_scaleform(&mods.files, |scaleform| {
        let mut both = Both::open_menu_with(scaleform, &mods.files, menu(HUD), &with_extender()).unwrap();
        both.run_frames_of(FRAME, PATIENCE);
        check(&mut both, "opened");
        let mut looks = 0;
        for step in &script.steps {
            match step {
                Step::Frames(frames) => both.run_frames_of(FRAME, frames * 2),
                Step::Look => {
                    looks += 1;
                    check(&mut both, &format!("look {looks}"));
                }
                step => both.step(step),
            }
        }
        assert_eq!(looks, 2);
    });
}

/// The mod loads HUDFramework by itself, and passes on messages that begin with `|`, as scripts of other mods send them.
#[test]
#[ignore = "needs the game's executable and files, and the mods"]
fn it_passes_messages_on_to_hud_framework() {
    let mods = Mods::fallui(&FallUi { has_framework: true, ..FallUi::default() });
    with_scaleform(&mods.files, |scaleform| {
        let mut both = Both::open_menu_with(scaleform, &mods.files, menu(HUD), &with_extender()).unwrap();
        both.run_frames_of(FRAME, PATIENCE);
        check(&mut both, "opened");
        let mut places = Vec::new();
        let load = format!("| HUDFramework | LoadWidget | {WIDGET} | 1 | 110.0 | 120.0 | 1.0 | 1.0 | 1.0 |");
        for (message, expected) in [
            ("| Widget.swf | 1 | early |", "Storing message in buffer"),
            (&load, "[Widget] 1: early"),
            ("| Widget.swf | 1 | late |", "[Widget] 1: late"),
            ("| HUDFramework | SetWidgetPosition | Widget.swf | 300.0 | 200.0 |", ""),
        ] {
            both.take_messages();
            let message = Data::New {
                class: "HUDMessageItemData".to_owned(),
                arguments: vec![message.into(), false.into(), false.into()],
            };
            let messages = Target::movie(MESSAGES);
            both.step(&Step::Game(Action::call(messages.clone().at("MessageArray"), "push", vec![message])));
            for _ in 0..30 {
                both.step(&Step::Game(Action::call(messages.clone(), "Update", Vec::new())));
                both.run_frames_of(FRAME, 1);
            }
            let traces = both.take_messages().map(|messages| {
                let trace = |message: Message| match message {
                    Message::Trace(text) => Some(text.trim_end().to_owned()),
                    Message::Error(text) => Some(format!("error {text}")),
                    Message::Player(_) => None,
                };
                messages.into_iter().filter_map(trace).collect::<Vec<_>>()
            });
            assert_eq!(traces[0], traces[1], "{expected}");
            let is_told = expected.is_empty() || traces[0].iter().any(|trace| trace.contains(expected));
            assert!(is_told, "{expected}: {:?}", traces[0]);
            check(&mut both, expected);
            let shown = both.game.shown().unwrap();
            places.push(of_class(&shown, "Widget").map_or([0.0; 2], |widget| [widget.place.x, widget.place.y]));
        }
        // `SetWidgetPosition` has moved it from where `LoadWidget` has put it.
        let [.., before, after] = &places[..] else { panic!("there are four messages") };
        let [x, y] = [after[0] - before[0], after[1] - before[1]];
        assert_eq!([x, y], [300.0 - 110.0, 200.0 - 120.0]);
    });
}

/// The first thing of a class, wherever it is.
fn of_class<'a>(shown: &'a Shown, class: &str) -> Option<&'a Shown> {
    if shown.class == class { Some(shown) } else { shown.children.iter().find_map(|child| of_class(child, class)) }
}
