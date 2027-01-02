//! HUDFramework, which mods load into the HUD, and Immersive HUD, which is loaded into that.

use f4_oracle::{
    player::{Data, Message},
    scaleform::{MENUS, Menu},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::Mods,
};

use super::{FRAMES, lone_calls, surprises};

/// Where HUDFramework puts the movies that it loads.
const WIDGETS: &str = "root1.HUDFramework";

fn hud() -> &'static Menu {
    MENUS.iter().find(|menu| menu.name == "HUDMenu").expect("the game has a HUD")
}

/// What the scripts of the mods write down, without the order in which a `Dictionary` is gone through: it is a different
/// one in each player.
fn traces(both: &mut Both) -> [Vec<String>; 2] {
    both.take_messages().map(|messages| {
        let trace = |message| match message {
            // The game's player leaves out spaces at the end.
            Message::Trace(text) => Some(text.trim_end().to_owned()),
            Message::Error(text) => Some(format!("error {text}")),
            Message::Player(_) => None,
        };
        let mut traces: Vec<_> = messages.into_iter().filter_map(trace).collect();
        traces.sort();
        traces
    })
}

/// Sends a text as the scripts of HUDFramework do it, lets a second pass, and compares everything. Gives what the movies
/// wrote down.
fn send(both: &mut Both, text: &str) -> Vec<String> {
    let answers = both.call(&format!("{WIDGETS}.callback"), &[text.into()]);
    assert_eq!(answers, [Some(Data::Nothing), Some(Data::Nothing)], "{text}");
    both.run(FRAMES);
    assert_eq!(surprises(both), Vec::<String>::new(), "{text}");
    assert_eq!(lone_calls(both), [const { Vec::<String>::new() }; 2], "{text}");
    let [game, ruffle] = traces(both);
    assert_eq!(game, ruffle, "{text}");
    game
}

/// What the HUD shows at a path, in the game's player. `send` has compared it with Ruffle's already.
fn number(both: &mut Both, path: &str) -> f64 {
    match both.variable(path) {
        [Some(Data::Number(number)), _] => number,
        other => panic!("{path} is {other:?}"),
    }
}

#[test]
#[ignore = "needs the game's executable and files, and the mods"]
fn mods_in_the_hud_do_the_same() {
    const COMPASS: &str = "root1.BottomCenterGroup_mc.CompassWidget_mc.y";

    let mods = Mods::open();
    with_scaleform(&mods.files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &mods.files, hud()).unwrap();
        both.run(FRAMES);
        let expected =
            ["SWF loaded.", "Successfully injected into HUDMenu."].map(|text| format!("[HUDFramework] {text}"));
        let mut expected = expected.to_vec();
        expected.sort();
        assert_eq!(traces(&mut both), [expected.clone(), expected]);

        // A message for a movie that is not there yet is kept until it is.
        send(&mut both, "| iHUDController.swf | 100 | 0000000000000000000000000 |");
        let load = "| HUDFramework | LoadWidget | iHUDController.swf | 1 | 110.000000 | 120.000000 | 1.000000 | 1.000000 | 1.000000 |";
        let traces = send(&mut both, load);
        assert!(traces.iter().any(|trace| trace.contains("Successfully registered widget iHUDController.swf")));
        assert!(traces.iter().any(|trace| trace.contains("Now delivering")));
        assert!(both.take_files()[1].contains(&r"Interface\iHUDController.swf".to_owned()));

        // Shares of health and action points, and then the HUD is hidden, as nothing asks for it.
        let compass = number(&mut both, COMPASS);
        send(&mut both, "| HUDFramework | GenericUpdate | 1 | 101 | 0.5 | 0.25 | 0.1 | 0 | 0 | 0 | 0 |");
        send(&mut both, "| HUDFramework | GenericUpdate | 1 | 1 | 0 | 0.3 | 0 | 0 | 0 | 0 | 0 |");
        assert_ne!(number(&mut both, COMPASS), compass, "the compass is moved away");
        // A weapon is drawn, somebody fights, or is in power armor.
        for flags in ["8", "4", "64", "127"] {
            send(
                &mut both,
                &format!("| HUDFramework | GenericUpdate | 1 | 1000 | {flags} | 0.4 | 0 | 0 | 0 | 0 | 0 |"),
            );
        }
        send(&mut both, "| HUDFramework | GenericUpdate | 1 | -1 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |");

        // Several commands at once.
        send(
            &mut both,
            "| HUDFramework | SetWidgetPosition | iHUDController.swf | 300.0 | 200.0 |^\
             | HUDFramework | SetWidgetScale | iHUDController.swf | 2.0 | 0.5 |^\
             | HUDFramework | SetWidgetOpacity | iHUDController.swf | 0.5 |",
        );
        // Scripts within a message. The mod brings its own compiler for them.
        send(&mut both, "| HUDFramework | Eval | hud.LeftMeters_mc.x = 5 + 2 * 3 |");
        assert_eq!(number(&mut both, "root1.LeftMeters_mc.x"), 11.0);

        send(&mut both, "| HUDFramework | GenericUpdate | 1 | 0 | 0.3 | 0 | 0 | 0 | 0 | 0 | 0 |");
        assert_eq!(number(&mut both, COMPASS), compass, "the compass is back");
    });
}

/// `Game.ShowPerkVaultBoyOnHUD` can show any movie, and the scripts of HUDFramework send their texts with it. The HUD of
/// the game does not take the mod's movie, as it wants to write its name into it.
#[test]
#[ignore = "needs the game's executable and files, and the mods"]
fn the_hud_without_changes_refuses_the_mod() {
    let mods = Mods::without_injector();
    with_scaleform(&mods.files, |scaleform| {
        let mut both = Both::open_menu(scaleform, &mods.files, hud()).unwrap();
        both.run(FRAMES);
        both.take_messages();
        both.call("root1.BottomCenterGroup_mc.PerkVaultBoy_mc.SWFLoad", &["HUDFramework.swf".into()]);
        both.run(FRAMES);
        let [game, ruffle] = traces(&mut both);
        assert_eq!(game, ["[HUDFramework] SWF loaded.", "error null"]);
        assert_eq!(ruffle.len(), 2);
        assert!(ruffle[1].contains("Cannot create property SwfLoaderURL"), "{}", ruffle[1]);
        assert_eq!(both.variable(WIDGETS), [None, None]);
        assert_eq!(surprises(&mut both), Vec::<String>::new());
    });
}
