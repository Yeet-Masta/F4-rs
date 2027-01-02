//! Which events of the owner's graphs anybody answers.

use std::collections::BTreeMap;

use f4_core::name::Name;
use f4_formats::hkx::{Packfile, Value};
use f4_gameplay::triggers::{Answers, Trigger};
use f4_oracle::data::{archives, path_of};

use super::files::owners_files;

/// The names of the events in a file with a graph.
fn events(file: &Packfile) -> Vec<String> {
    let strings = file.objects().find(|object| object.class_name() == "hkbBehaviorGraphStringData");
    let Some(strings) = strings else { return Vec::new() };
    let names = strings.get("eventNames").unwrap().as_list().unwrap();
    names
        .iter()
        .filter_map(|name| if let Value::Text(Some(name)) = name { Some(name.to_string()) } else { None })
        .collect()
}

/// An event can have what it says behind its name, as in `SoundPlay.NPCHuman`. The graph sends only what is before.
fn without_payload(event: &str) -> &str {
    event.split_once('.').map_or(event, |(name, _)| name)
}

/// Counts the events of the graphs that come with the game. Add-ons would change the numbers.
#[test]
#[ignore = "needs the game's files"]
fn most_answers_have_an_event() {
    let [everybody, player] = owners_files();
    let answers = Answers::read(Some(&everybody), Some(&player));
    let mut graphs = 0;
    let mut found = BTreeMap::<String, (Name, u32)>::new();
    for (path, archive) in archives() {
        if !path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("Fallout4 - ")) {
            continue;
        }
        for entry in archive.entries() {
            let path = path_of(entry).to_ascii_lowercase();
            if !path.ends_with(".hkx") || !path.contains(r"\behaviors\") {
                continue;
            }
            let data = archive.read(entry).unwrap();
            let names = events(&Packfile::read(&data).unwrap_or_else(|error| panic!("{path}: {error}")));
            graphs += u32::from(!names.is_empty());
            for name in names {
                let name = without_payload(&name);
                found.entry(name.to_ascii_lowercase()).or_insert((Name::new(name), 0)).1 += 1;
            }
        }
    }
    let answered = |is_player| found.values().filter(|(event, _)| answers.find(*event, is_player).is_some()).count();
    let counts = (graphs, found.len(), answered(false), answered(true));
    println!("{} graphs, {} events, answered for others {}, for the player {}", counts.0, counts.1, counts.2, counts.3);

    // Triggers that no event of a graph leads to.
    let reached: Vec<Trigger> = found
        .values()
        .flat_map(|(event, _)| [false, true].map(|is_player| answers.find(*event, is_player)))
        .flatten()
        .collect();
    let never: Vec<&Trigger> = Trigger::ALL.iter().filter(|trigger| !reached.contains(trigger)).collect();
    println!("{} triggers that no graph leads to: {never:?}", never.len());
    let mut open: Vec<_> = found.values().filter(|(event, _)| answers.find(*event, true).is_none()).collect();
    open.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    println!("most common without an answer: {:?}", &open[..open.len().min(60)]);
    assert!(counts.0 > 100 && counts.2 > 90 && counts.3 > counts.2, "{counts:?}");
}
