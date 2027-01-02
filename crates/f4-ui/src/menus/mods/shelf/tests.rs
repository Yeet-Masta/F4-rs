use std::time::SystemTime;

use f4_formats::plugin::Header;
use f4_forms::load_order::MAIN;
use f4_platform::mods::{Lack, PluginFile};

use super::{MOST, Places, Refusal, Shelf};

/// A plugin with ten bytes that builds on others.
fn plugin(name: &str, masters: &[&str]) -> PluginFile {
    let masters = masters.iter().map(|&name| name.to_owned()).collect();
    let header = Header { version: 1.0, masters, ..Header::default() };
    PluginFile { name: name.into(), written: SystemTime::UNIX_EPOCH, size: 10, header: Ok(header), lacks: Vec::new() }
}

fn shelf(files: Vec<PluginFile>, chosen: &str) -> Shelf {
    Shelf::new([vec![plugin(MAIN, &[])], files].concat(), vec!["cc.esl".into()], chosen)
}

fn names(shelf: &Shelf) -> Vec<(&str, bool)> {
    shelf.lines().iter().map(|line| (line.name, line.is_on)).collect()
}

/// The text about a plugin without the line that says how much room there is.
fn about(shelf: &Shelf, name: &str) -> String {
    shelf.about(name).strip_suffix(&shelf.room()).expect("the room comes last").trim_end().to_owned()
}

#[test]
fn what_cannot_be_used_is_last_and_says_why() {
    let broken = PluginFile { header: Err("the file is too short".into()), ..plugin("cut.esp", &[]) };
    let mut new = plugin("new.esp", &[MAIN]);
    new.header = new.header.map(|header| Header { version: 1.1, ..header });
    let files = vec![
        plugin("lost.esp", &[MAIN, "gone.esm", "New.esp", "away.esm"]),
        broken,
        new,
        plugin("circle.esm", &["round.esm"]),
        plugin("round.esm", &["circle.esm"]),
        plugin("good.esp", &[MAIN]),
        plugin("cc.esl", &[MAIN]),
    ];
    let mut shelf = shelf(files, "*good.esp\n*lost.esp\n*cut.esp\n");
    let lines = shelf.lines();
    assert_eq!(lines[0].name, "good.esp");
    assert!(lines[0].is_on && lines[0].place == Some(2) && lines[0].size == 10);
    let others: Vec<_> = lines[1..].iter().map(|line| (line.name, line.place, line.is_on)).collect();
    let unusable = ["circle.esm", "cut.esp", "lost.esp", "new.esp", "round.esm"];
    assert_eq!(others, unusable.map(|name| (name, None, false)));

    assert_eq!(about(&shelf, "cut.esp"), "The game cannot read cut.esp: the file is too short.");
    assert_eq!(about(&shelf, "new.esp"), "new.esp was made for a newer version of the game.");
    assert_eq!(
        about(&shelf, "LOST.esp"),
        "LOST.esp needs what is not there: gone.esm, away.esm.\nLOST.esp needs what cannot be used: New.esp."
    );
    let circles = ["circle.esm", "round.esm"].map(|name| about(&shelf, name));
    assert!(circles.iter().any(|text| text.ends_with("needs itself, through other plugins that it needs.")));
    assert!(circles.iter().any(|text| text.contains("needs what cannot be used: ")));
    assert_eq!(["lost.esp", "cut.esp", "good.esp"].map(|name| shelf.lacks_others(name)), [true, false, false]);
    assert!(shelf.has("CUT.esp") && shelf.has("good.esp") && !shelf.has("cc.esl") && !shelf.has(MAIN));
    for name in unusable {
        assert_eq!(shelf.turn_on(name), Err(Refusal::Unusable));
    }
}

#[test]
fn who_needs_a_plugin_is_said() {
    let files = vec![
        plugin("base.esm", &[MAIN]),
        plugin("middle.esm", &[MAIN, "Base.esm"]),
        plugin("top.esp", &[MAIN, "middle.esm"]),
        plugin("other.esp", &[MAIN]),
        plugin("alone.esp", &[]),
    ];
    let mut shelf = shelf(files, "*base.esm\n*middle.esm\n*top.esp\n*other.esp\n");
    assert_eq!(about(&shelf, "base.esm"), "Needed by middle.esm, top.esp.");
    assert_eq!(about(&shelf, "other.esp"), "");
    assert_eq!(
        about(&shelf, "alone.esp"),
        "It needs no other plugin, not even that of the game. Such plugins cannot be turned on."
    );
    shelf.turn_off(["middle.esm", "Base.esm"]);
    assert_eq!(about(&shelf, "base.esm"), "Needed by top.esp. So it is loaded although it is turned off.");
    shelf.turn_all_off();
    assert_eq!(about(&shelf, "base.esm"), "");
}

#[test]
fn a_wrong_order_is_said() {
    let files = || vec![plugin("patch.esp", &[MAIN, "mod.esp"]), plugin("mod.esp", &[MAIN]), plugin("x.esp", &[MAIN])];
    let mut shelf = shelf(files(), "*patch.esp\n*x.esp\n*mod.esp\n");
    assert_eq!(about(&shelf, "patch.esp"), "Wrong order: it has to be below what it needs: mod.esp.");
    shelf.put_in_order(["unknown.esp", "x.esp", "mod.esp", "patch.esp"]);
    assert_eq!(about(&shelf, "patch.esp"), "");
    let text = shelf.to_text().unwrap();
    let order: Vec<_> = text.lines().filter(|line| !line.starts_with('#')).collect();
    assert_eq!(order, ["*x.esp", "*mod.esp", "*patch.esp"]);
    let again = Shelf::new([vec![plugin(MAIN, &[])], files()].concat(), Vec::new(), &text);
    assert_eq!(names(&again), [("x.esp", true), ("mod.esp", true), ("patch.esp", true)]);
}

#[test]
fn missing_archives_are_said() {
    let lacks = vec![
        Lack::Missing("a - Textures.ba2".into()),
        Lack::Texts("a - Main.ba2".into()),
        Lack::Broken("b.ba2".into()),
    ];
    let shelf = shelf(vec![PluginFile { lacks, ..plugin("a.esp", &[MAIN]) }], "");
    assert_eq!(
        about(&shelf, "a.esp"),
        "The archive a - Textures.ba2 of this mod is not there.\n\
         It has no texts, as the archive a - Main.ba2 is not there.\n\
         The archive b.ba2 is damaged."
    );
}

#[test]
fn nobody_can_turn_on_more_than_the_game_loads() {
    let files = |count: usize, extension: &str| {
        (0..count).map(|number| plugin(&format!("{number}.{extension}"), &[MAIN])).collect::<Vec<_>>()
    };
    let chosen =
        |count: usize, extension: &str| (0..count).map(|number| format!("*{number}.{extension}\n")).collect::<String>();

    // The main plugin is one of them.
    let most = MOST.full - 1;
    let mut full = shelf(files(most + 1, "esp"), &chosen(most - 1, "esp"));
    assert_eq!(full.loaded(), Some(Places { full: most, light: 0 }));
    assert_eq!(full.room(), "Plugins: 253 of 254, only 1 left. Light plugins: 0 of 4096.");
    assert_eq!(full.turn_on(&format!("{}.esp", most - 1)), Ok(()));
    assert_eq!(full.turn_on(&format!("{most}.esp")), Err(Refusal::TooMany));

    let light = shelf(files(MOST.light, "esl"), &chosen(MOST.light, "esl"));
    assert_eq!(light.loaded(), Some(Places { full: 1, light: MOST.light }));
    let mut over = shelf(files(MOST.full, "esp"), &chosen(MOST.full, "esp"));
    assert_eq!(over.loaded(), None);
    assert!(over.room().starts_with("Too many plugins are turned on."));
    over.turn_off(["0.esp"]);
    let text = over.to_text().unwrap();
    assert_eq!(shelf(files(MOST.full, "esp"), &text).loaded(), Some(Places { full: MOST.full, light: 0 }));
}

#[test]
fn small_plugins_count_by_their_flag_too() {
    let mut flagged = plugin("flagged.esp", &[MAIN]);
    flagged.header = flagged.header.map(|header| Header { small: true, ..header });
    let shelf = shelf(
        vec![flagged, plugin("named.esl", &[MAIN]), plugin("full.esm", &[MAIN])],
        "*flagged.esp\n*named.esl\n*full.esm\n",
    );
    assert_eq!(shelf.loaded(), Some(Places { full: 2, light: 2 }));
}
