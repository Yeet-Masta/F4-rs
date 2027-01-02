//! Which kinds of files the owner's archives have, so that none is forgotten.

use std::collections::BTreeMap;

use f4_oracle::data::{archives, path_of};

/// Kinds that `f4-formats` reads. Other tests check every such file.
const READ: [&str; 20] = [
    "bgem",
    "bgsm",
    "bto",
    "btr",
    "dds",
    "dlstrings",
    "fuz",
    "ilstrings",
    "lod",
    "nif",
    "pex",
    "sclp",
    "ssf",
    "strings",
    "tri",
    "bin",
    "xwm",
    "wav",
    "hkx",
    "uvd",
];

/// Folders of what the editor wrote down about animations, and where its one large file is. `f4-animation` reads these, and
/// `tests/clips` and `tests/anim_events` check them.
const ANIMATIONS: [&str; 9] = [
    "",
    "animationfiledata",
    "animationoffsets",
    "animationspeedinfo",
    "animationstancedata",
    "animeventinfo",
    "clipgeneratordata",
    "dynamicidledata",
    "syncanimdata",
];

/// Kinds that wait for the part of the game that uses them.
const LATER: [&str; 3] = ["swf", "gfx", "lst"];

/// Kinds that the game does not need: notes and sources of its makers, and text of parts that come later.
const TEXT: [&str; 9] = ["txt", "hko", "xml", "log", "obj", "max", "dat", "fxp", ""];

#[test]
#[ignore = "needs the game's files"]
fn no_kind_of_file_is_forgotten() {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for (_, archive) in archives() {
        for entry in archive.entries() {
            let path = path_of(entry).to_ascii_lowercase();
            let (folder, name) = path.rsplit_once('\\').unwrap_or(("", &path));
            // `DirList.txt` only names the other files of a folder.
            if let Some(about) = folder.strip_prefix(r"meshes\animtextdata")
                && !(ANIMATIONS.contains(&about.trim_start_matches('\\')) && name.ends_with(".txt"))
            {
                *kinds.entry(path).or_default() += 1;
                continue;
            }
            let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_owned()).unwrap_or_default();
            *kinds.entry(kind).or_default() += 1;
        }
    }
    kinds.retain(|kind, _| ![&READ[..], &LATER, &TEXT].iter().any(|known| known.contains(&&**kind)));
    assert!(kinds.is_empty(), "{kinds:?}");
}
