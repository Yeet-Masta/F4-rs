//! The owner's files about events and partners.

use f4_animation::library::{Events, Partners};
use f4_core::name::Name;
use f4_oracle::{
    data::{archives, path_of},
    havok::Behaviors,
};

/// The files in a folder of `AnimTextData`, by their paths. The list of their names is none of them.
pub fn in_folder(behaviors: Behaviors, folder: &str) -> Vec<&'static str> {
    let start = format!(r"meshes\animtextdata\{folder}\").to_ascii_lowercase();
    let files = behaviors.files().into_iter();
    files.filter(|path| path.starts_with(&start) && !path.ends_with(r"\dirlist.txt")).collect()
}

/// The events of all graphs, and the graphs.
pub fn events(behaviors: Behaviors) -> (Events, Vec<Name>) {
    let mut events = Events::default();
    let mut graphs = Vec::new();
    for path in in_folder(behaviors, "AnimEventInfo") {
        let data = behaviors.file(path).unwrap();
        events.add(&data).unwrap_or_else(|error| panic!("{path}: {error}"));
        // The second line is the name of the graph.
        let name = data.split(|&byte| byte == b'\n').nth(1).unwrap();
        graphs.push(Name::new(std::str::from_utf8(name).unwrap().trim_end()));
    }
    (events, graphs)
}

pub fn partners(behaviors: Behaviors) -> Partners {
    let mut partners = Partners::default();
    for path in in_folder(behaviors, "SyncAnimData") {
        partners.add(&behaviors.file(path).unwrap()).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    partners
}

/// Add-ons have files of the same name as the game, of which the game only sees the last one.
#[test]
#[ignore = "needs the game's files"]
fn all_files_are_read_to_their_end() {
    let (mut events, mut partners) = (0, 0);
    for (name, archive) in archives() {
        for entry in archive.entries() {
            let path = path_of(entry).to_ascii_lowercase();
            let Some(path) = path.strip_prefix(r"meshes\animtextdata\").filter(|path| !path.ends_with("dirlist.txt"))
            else {
                continue;
            };
            let result = if path.starts_with(r"animeventinfo\") {
                events += 1;
                Events::default().add(&archive.read(entry).unwrap())
            } else if path.starts_with(r"syncanimdata\") {
                partners += 1;
                Partners::default().add(&archive.read(entry).unwrap())
            } else {
                continue;
            };
            result.unwrap_or_else(|error| panic!("{name:?} {path}: {error}"));
        }
    }
    println!("{events} files of events, {partners} of partners");
    assert!(events > 120 && partners > 0);
}
