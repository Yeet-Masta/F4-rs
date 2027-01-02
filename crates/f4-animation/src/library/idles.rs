//! Idles that are found by what their files are called.
//!
//! The name of such an idle has parts that depend on who does it, such as [`ARCHETYPE`], or a `*` for one of several files.
//! So that nothing has to look into folders while the game runs, lists in `AnimTextData\DynamicIdleData` have all files
//! that can be meant.

use std::collections::HashMap;

use f4_core::{crc::crc32, name::Name, random::Random, text::trim_end, wildcard};
use f4_formats::reader::text;

/// Stands in front of a part of a name that somebody replaces, such as [`ARCHETYPE`].
pub const REPLACED: char = '$';
/// Stands for any end of a name.
pub const ANY: char = '*';
/// The part of a name for how somebody moves in general: what follows `AnimArchetype` in the name of a label.
pub const ARCHETYPE: &str = "(Archetype)";
/// The part of a name for the folder of the graph that somebody has.
pub const GRAPH: &str = "(Subgraph)";
/// The part of a name for a mood: what follows `AnimFlavor` in the name of a label.
pub const FLAVOR: &str = "(Flavor)";
/// What the names of labels for archetypes start with.
pub const ARCHETYPE_LABEL: &str = "AnimArchetype";
/// What the names of labels for the faces of archetypes start with.
pub const FACE_LABEL: &str = "AnimFaceArchetype";
/// What the names of labels for moods start with.
pub const FLAVOR_LABEL: &str = "AnimFlavor";
/// The archetype of somebody without such a label.
pub const DEFAULT_ARCHETYPE: &str = "Neutral";

/// What takes the place of [`FLAVOR`] for somebody without a label for it. `name` is the name of the idle from there on.
pub fn default_flavor(name: &str) -> &'static str {
    /// Files without a mood are in the same folder.
    const THIS_FOLDER: &str = ".";
    const NORMAL: &str = "Normal";

    match name.as_bytes().get(FLAVOR.len()) {
        None | Some(b'\\') => THIS_FOLDER,
        Some(_) => NORMAL,
    }
}

/// The files of all idles that are found by their names.
#[derive(Clone, Debug, Default)]
pub struct Idles {
    /// The paths of the files in each folder, in the order in which lists name them.
    folders: HashMap<Name, Vec<Name>>,
}

impl Idles {
    /// Adds the files of a list: a file in `DynamicIdleData`.
    pub fn add(&mut self, data: &[u8]) {
        let lines = data.split(|&byte| byte == b'\n').skip(1); // The first is the version, which makes no difference.
        for path in lines.map(|line| Name::new(trim_end(&text(line)))).filter(|path| !path.is_empty()) {
            let files = self.folders.entry(folder_name(split(&path).0)).or_default();
            if !files.contains(&path) {
                files.push(path);
            }
        }
    }

    /// The idles in a folder, by their paths without an extension.
    pub fn in_folder(&self, folder: &str) -> &[Name] {
        self.folders.get(&folder_name(folder.trim_end_matches(['\\', '/']))).map_or(&[], Vec::as_slice)
    }

    /// The files of idles in a folder whose names are like a pattern with an [`ANY`]. This has to stand for at least one
    /// letter.
    pub fn like(&self, folder: &str, pattern: &str) -> impl Iterator<Item = String> {
        let pattern = pattern.rsplit_once('.').map_or(pattern, |(stem, _)| stem);
        let start = pattern.split_once(ANY).map(|(start, _)| start);
        let found = self.in_folder(folder).iter().filter(move |path| {
            let name = split(path).1;
            let Some(start) = start else { return false };
            name.len() > start.len()
                && name.as_bytes()[..start.len()].eq_ignore_ascii_case(start.as_bytes())
                && (pattern.len() == start.len() + 1 || wildcard::matches(name, pattern))
        });
        found.map(|path| format!("{path}.hkx"))
    }
}

/// The checksum by which somebody remembers an idle that they have just done: that of the path of its file.
///
/// A path without an extension has none, and gives 0. The original chooses among the idles of a folder by such paths, so
/// there it does not notice that somebody does the same thing again. Files that it finds by a pattern have one.
pub fn checksum(path: &str) -> u32 {
    let stem = path.rsplit_once('.').map_or("", |(stem, _)| stem);
    crc32(0, stem.bytes().map(|letter| if letter == b'/' { b'\\' } else { letter.to_ascii_lowercase() }))
}

/// Chooses one of several idles, but if there are enough not one of the last three that somebody has done. `recent` has
/// their [checksums](checksum), or 0.
pub fn choose<S: AsRef<str>>(mut idles: Vec<S>, recent: [u32; 3], random: &mut Random) -> Option<S> {
    // Of three or more, two stay, so that one cannot tell which comes next.
    let fewest = if idles.len() > 2 { 2 } else { 1 };
    for recent in recent {
        let mut left = idles.len();
        idles.retain(|idle| {
            let goes = left > fewest && checksum(idle.as_ref()) == recent;
            left -= usize::from(goes);
            !goes
        });
    }
    let index = random.below(u32::try_from(idles.len()).ok()?) as usize;
    (index < idles.len()).then(|| idles.swap_remove(index))
}

/// The folder and the name of a path.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once(['\\', '/']).unwrap_or(("", path))
}

fn folder_name(folder: &str) -> Name {
    Name::new(&folder.replace('/', r"\"))
}

#[cfg(test)]
mod tests {
    use f4_core::{crc::crc32, name::Name, random::Random};

    use super::{Idles, checksum, choose, default_flavor};

    fn names<const N: usize>(names: [&str; N]) -> Vec<Name> {
        names.map(Name::new).to_vec()
    }

    #[test]
    fn idles_are_found_by_folder_and_pattern() {
        let mut idles = Idles::default();
        idles.add(b"Version 1\r\nA\\Neutral\\Talk1\r\nA\\Neutral\\Talk2\r\nA\\Talk\r\na\\neutral\\talk1\r\n");
        idles.add(b"Version 1\nA\\Neutral\\Talk1\nA\\Neutral\\Talk\nA/Neutral/Wave.Left");
        let all = names([r"A\Neutral\Talk1", r"A\Neutral\Talk2", r"A\Neutral\Talk", "A/Neutral/Wave.Left"]);
        assert_eq!(idles.in_folder("a/Neutral/"), all);
        assert_eq!(idles.in_folder("A"), names([r"A\Talk"]));
        assert!(idles.in_folder("B").is_empty());
        let like = |pattern: &str| idles.like(r"A\Neutral", pattern).collect::<Vec<_>>();
        assert_eq!(like("talk*.hkx"), [r"A\Neutral\Talk1.hkx", r"A\Neutral\Talk2.hkx"], "a * is at least one letter");
        assert_eq!(like("T*2"), [r"A\Neutral\Talk2.hkx"]);
        assert!(like("Talk1").is_empty());
    }

    #[test]
    fn what_was_done_last_waits() {
        let all = [r"A\1.hkx", r"A\2.hkx", r"A\3.hkx", r"A\4.hkx"];
        let [one, two, three, _] = all.map(checksum);
        let mut random = Random::new(1);
        let mut chosen = |count: usize, recent| {
            let mut chosen: Vec<_> =
                (0..100).map(|_| choose(all[..count].to_vec(), recent, &mut random).unwrap()).collect();
            chosen.sort_unstable();
            chosen.dedup();
            chosen
        };
        assert_eq!(chosen(4, [0; 3]), all);
        assert_eq!(chosen(4, [two, one, three]), all[2..], "two stay");
        assert_eq!(chosen(3, [one, two, 0]), all[1..3]);
        assert_eq!(chosen(2, [one, two, 0]), all[1..2], "one stays of two");
        assert_eq!(chosen(1, [one, 0, 0]), all[..1]);
        assert_eq!(choose(Vec::<&str>::new(), [0; 3], &mut random), None);
    }

    #[test]
    fn checksums_are_of_the_path_before_its_extension() {
        assert_eq!(checksum("A/Talk.hkx"), crc32(0, *br"a\talk"));
        assert_eq!(checksum(r"A\Talk"), 0);
    }

    #[test]
    fn a_mood_is_a_folder_or_a_part_of_a_name() {
        assert_eq!(default_flavor(r"(Flavor)\Talk"), ".");
        assert_eq!(default_flavor("(Flavor)Talk"), "Normal");
        assert_eq!(default_flavor("(Flavor)"), ".");
    }
}
