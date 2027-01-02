//! Which files an idle can be.
//!
//! The name of an idle's file can have parts that depend on who does it: the folders of the graph that they have, their
//! archetype and their mood. It can also have a `*`, or end with a folder, and then one of several files is played.

use f4_animation::library::{
    Idles,
    idles::{
        ANY, ARCHETYPE, ARCHETYPE_LABEL, DEFAULT_ARCHETYPE, FLAVOR, FLAVOR_LABEL, GRAPH, REPLACED, checksum, choose,
        default_flavor,
    },
};
use f4_core::random::Random;

/// Who does an idle, as far as its files depend on it.
#[derive(Clone, Copy, Debug)]
pub struct Doer<'a> {
    /// The folders of the graph that plays, as [`Roots::playing`](super::parts::Roots::playing) gives it.
    pub folders: &'a [String],
    /// The name of their label for an archetype, such as `AnimArchetypeNervous`.
    pub archetype: Option<&'a str>,
    /// The name of their label for a mood.
    pub flavor: Option<&'a str>,
}

/// The files that there are.
pub struct Shelf<'a> {
    /// Those of idles, by their folders.
    pub idles: &'a Idles,
    /// Whether an animation is there, by its path.
    pub exists: &'a dyn Fn(&str) -> bool,
}

/// The last three idles that somebody did, so that they do others next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recent([u32; 3]);

/// A name whose parts have been replaced.
struct Filled {
    path: String,
    /// Whether anything was replaced.
    has_parts: bool,
    /// Whether their own archetype was.
    has_archetype: bool,
    /// The next folder of the graph to look in.
    next_folder: usize,
    /// Whether there is one.
    has_more: bool,
}

/// The files that an idle can be for somebody, of which [`Recent::choose`] takes one. `name` is what the record of the idle
/// says. It is the answer itself if nothing better is found, also if there is no such file.
///
/// The folders of the graph are tried one after the other. If none has the file, the usual archetype takes the place of
/// that of the person.
#[must_use]
pub fn files_of(name: &str, doer: &Doer, shelf: &Shelf) -> Vec<String> {
    let mut files = vec![name.to_owned()];
    search(name, doer, shelf, 0, &mut files);
    files
}

/// Looks for the files of an idle from a folder of the graph on. Gives whether any were found. `files` can have changed
/// even if not, as the usual archetype only counts as a way out.
fn search(name: &str, doer: &Doer, shelf: &Shelf, folder: usize, files: &mut Vec<String>) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut filled = fill(name, doer, folder);
    let path = normalized(&filled.path);
    let found = if path.contains(ANY) {
        like(&path, shelf, filled.has_more)
    } else if !path.contains('.') {
        // What follows the last folder does not count.
        let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
        shelf.idles.in_folder(folder).iter().map(|file| format!("{file}.hkx")).collect()
    } else if !filled.has_parts {
        filled.has_archetype = false;
        Vec::new()
    } else if filled.has_more && !(shelf.exists)(&path) {
        Vec::new()
    } else {
        vec![path]
    };
    if !found.is_empty() {
        *files = found;
        return true;
    }
    let is_found = filled.has_more && search(name, doer, shelf, filled.next_folder, files);
    if !is_found && filled.has_archetype {
        search(name, &Doer { archetype: None, ..*doer }, shelf, filled.next_folder, files);
    }
    is_found
}

/// Replaces all parts of a name.
fn fill(name: &str, doer: &Doer, folder: usize) -> Filled {
    let mut filled =
        Filled { path: String::new(), has_parts: false, has_archetype: false, next_folder: folder, has_more: false };
    let mut rest = name;
    while let Some((before, after)) = rest.split_once(REPLACED) {
        filled.path.push_str(before);
        let starts_with = |part: &str| after.get(..part.len()).is_some_and(|start| start.eq_ignore_ascii_case(part));
        let part = if starts_with(GRAPH) {
            let folder = doer.folders.get(filled.next_folder);
            filled.path.push_str(folder.map_or("", String::as_str));
            filled.next_folder += 1;
            filled.has_more |= filled.next_folder < doer.folders.len();
            GRAPH
        } else if starts_with(ARCHETYPE) {
            filled.has_archetype |= doer.archetype.is_some();
            filled.path.push_str(without_start(doer.archetype.unwrap_or(DEFAULT_ARCHETYPE), ARCHETYPE_LABEL));
            ARCHETYPE
        } else if starts_with(FLAVOR) {
            filled.path.push_str(without_start(doer.flavor.unwrap_or(default_flavor(after)), FLAVOR_LABEL));
            FLAVOR
        } else {
            // The original never ends here.
            filled.path.push(REPLACED);
            rest = after;
            continue;
        };
        filled.has_parts = true;
        rest = &after[part.len()..];
    }
    filled.path.push_str(rest);
    filled
}

/// The files that a path with a `*` stands for. If the graph has more folders, files that begin with `alt_` count as well.
fn like(path: &str, shelf: &Shelf, has_more: bool) -> Vec<String> {
    let Some((folder, pattern)) = path.rsplit_once('\\') else { return Vec::new() };
    let mut files: Vec<_> = shelf.idles.like(folder, pattern).collect();
    if has_more && !files.is_empty() {
        files.extend(shelf.idles.like(folder, &format!("alt_{pattern}")));
    }
    files
}

/// What follows the start that names of labels of a kind have, if anything does.
fn without_start<'a>(label: &'a str, start: &str) -> &'a str {
    let places = 0..label.len().saturating_sub(start.len());
    let mut ends =
        places.filter(|&place| label.as_bytes()[place..][..start.len()].eq_ignore_ascii_case(start.as_bytes()));
    ends.next().and_then(|place| label.get(place + start.len()..)).unwrap_or(label)
}

/// A path without `.` and `..` for folders. One that leads out of the first folder is empty.
fn normalized(path: &str) -> String {
    let mut all = String::new();
    let mut rest = path;
    while let Some(letter) = rest.chars().next() {
        let skipped = [r"..\", "../", r".\", "./"].into_iter().find(|start| rest.starts_with(start));
        match skipped {
            Some(up) if up.starts_with("..") => {
                if all.pop().is_none() {
                    return String::new();
                }
                all.truncate(all.rfind('\\').map_or(0, |place| place + 1));
                rest = &rest[up.len()..];
            }
            Some(here) => rest = &rest[here.len()..],
            None => {
                all.push(if letter == '/' { '\\' } else { letter });
                rest = &rest[letter.len_utf8()..];
            }
        }
    }
    all
}

impl Recent {
    /// Chooses one of several files, if it can be not one that was played just now, and remembers it.
    pub fn choose(&mut self, files: Vec<String>, random: &mut Random) -> Option<String> {
        // A single file that somebody does not choose is not remembered either.
        let chosen = choose(files, self.0, random)?;
        let [last, before, _] = self.0;
        self.0 = [checksum(&chosen), last, before];
        Some(chosen)
    }
}

#[cfg(test)]
mod tests {
    use f4_animation::library::Idles;
    use f4_core::random::Random;

    use super::{Doer, Recent, Shelf, files_of, normalized, without_start};

    fn idles() -> Idles {
        let mut idles = Idles::default();
        idles.add(b"V1\nA\\Idle1\nA\\Idle2\nA\\alt_Idle1\nB\\Idle1\nB\\Nervous\\Wave\nB\\Neutral\\Wave\n");
        idles
    }

    fn files(name: &str, folders: &[&str], archetype: Option<&str>) -> Vec<String> {
        let folders: Vec<_> = folders.iter().map(|folder| (*folder).to_owned()).collect();
        let exists = |path: &str| path == r"B\Jump.hkx" || path == r"B\Neutral\Wave.hkx";
        files_of(
            name,
            &Doer { folders: &folders, archetype, flavor: None },
            &Shelf { idles: &idles(), exists: &exists },
        )
    }

    #[test]
    fn folders_of_the_graph_are_tried_in_order() {
        assert_eq!(files(r"$(Subgraph)\Jump.hkx", &["A", "B", "C"], None), [r"B\Jump.hkx"]);
        // The last one counts even if it does not have the file.
        assert_eq!(files(r"$(Subgraph)\Dance.hkx", &["A", "B"], None), [r"B\Dance.hkx"]);
        assert_eq!(
            files(r"$(Subgraph)\Idle*.hkx", &["A", "B"], None),
            [r"A\Idle1.hkx", r"A\Idle2.hkx", r"A\alt_Idle1.hkx"]
        );
        assert_eq!(files(r"$(Subgraph)\Idle*.hkx", &["B"], None), [r"B\Idle1.hkx"]);
        assert_eq!(files(r"$(Subgraph)\", &["None", "B"], None), [r"B\Idle1.hkx"]);
    }

    #[test]
    fn names_without_parts_stay() {
        assert_eq!(files(r"C\Some.hkx", &["A"], None), [r"C\Some.hkx"]);
        assert_eq!(files(r"C\$5.hkx", &["A"], None), [r"C\$5.hkx"]);
        assert_eq!(files("", &["A"], None), [""]);
    }

    #[test]
    fn archetypes_fall_back_to_the_usual_one() {
        assert_eq!(files(r"B\$(Archetype)\", &[], Some("AnimArchetypeNervous")), [r"B\Nervous\Wave.hkx"]);
        assert_eq!(files(r"B\$(Archetype)\", &[], Some("AnimArchetypeBored")), [r"B\Neutral\Wave.hkx"]);
        assert_eq!(files(r"B\$(Archetype)\", &[], None), [r"B\Neutral\Wave.hkx"]);
        assert_eq!(without_start("AnimArchetype", "AnimArchetype"), "AnimArchetype");
        assert_eq!(without_start("myAnimarchetypeX", "AnimArchetype"), "X");
    }

    #[test]
    fn paths_lose_their_detours() {
        assert_eq!(normalized(r"A/B\..\C\.\D.hkx"), r"A\C\D.hkx");
        assert_eq!(normalized(r"..\A"), "");
        assert_eq!(normalized("A...b"), "A...b");
    }

    #[test]
    fn nobody_does_the_same_again_at_once() {
        let (mut recent, mut random) = (Recent::default(), Random::new(1));
        let all = || [r"A\1.hkx", r"A\2.hkx", r"A\3.hkx"].map(str::to_owned).to_vec();
        let mut last = None;
        for _ in 0..50 {
            let chosen = recent.choose(all(), &mut random);
            assert!(chosen.is_some() && chosen != last);
            last = chosen;
        }
    }
}
